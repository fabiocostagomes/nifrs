mod dashboard;

use std::collections::HashMap;
use std::fs;
use std::net::SocketAddr;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use axum::body::Bytes;
use axum::extract::{FromRequestParts, State};
use axum::http::{StatusCode, header, request::Parts};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};

const WEB_UI_HTML: &str = include_str!(concat!(env!("OUT_DIR"), "/site/index.html"));
const WEB_DEMO_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/site/demo-data.js"));
const WEB_FAVICON_SVG: &str = include_str!(concat!(env!("OUT_DIR"), "/site/favicon.svg"));
const WEB_FONT_LATIN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/site/dm-sans-latin.woff2"));
const WEB_FONT_LATIN_EXT: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/site/dm-sans-latin-ext.woff2"));
use nifrs_core::error::NifrsError;
use nifrs_core::nif::{NifParseOutcome, parse_collective_nif};
use nifrs_core::query::{
    Database, RankingFilter, RankingSource, SearchFilter, SearchSourceFilter, normalizar_aviso,
    normalizar_cpv,
};
use nifrs_core::report::{ReportFormat, render_database_report};
use nifrs_core::vies::{ViesCheckResult, ViesStatus, check_pt_vat};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::{Semaphore, watch};
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;

const VIES_CACHE_TTL_DEFINITIVE: Duration = Duration::from_secs(3600);
const VIES_CACHE_TTL_UNAVAILABLE: Duration = Duration::from_secs(60);
const VIES_CACHE_MAX_ENTRIES: usize = 512;
const DB_POOL_MAX_IDLE: usize = 8;
const RESPONSE_CACHE_TTL: Duration = Duration::from_secs(300);
const RESPONSE_CACHE_MAX_ENTRIES: usize = 256;

/// Impressão digital leve do ficheiro SQLite para invalidar automaticamente ligações e cache
/// quando `nifrs update` ou `nifrs build` substitui a base de dados em disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DbFingerprint {
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    ino: u64,
}

impl DbFingerprint {
    fn from_path(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        #[cfg(unix)]
        let ino = {
            use std::os::unix::fs::MetadataExt;
            meta.ino()
        };
        Some(Self {
            len: meta.len(),
            modified: meta.modified().ok(),
            #[cfg(unix)]
            ino,
        })
    }
}

struct PoolInner {
    fingerprint: Option<DbFingerprint>,
    idle: Vec<Database>,
}

/// Pool minimalista de ligações SQLite read-only persistentes (mantém page cache + mmap quentes
/// entre pedidos HTTP, sem novas crates externas e com invalidação automática se o ficheiro mudar).
struct DbPool {
    db_path: PathBuf,
    max_idle: usize,
    inner: Mutex<PoolInner>,
}

impl DbPool {
    fn new(db_path: PathBuf, max_idle: usize) -> Self {
        let fingerprint = DbFingerprint::from_path(&db_path);
        Self {
            db_path,
            max_idle,
            inner: Mutex::new(PoolInner {
                fingerprint,
                idle: Vec::with_capacity(max_idle),
            }),
        }
    }

    fn current_fingerprint(&self) -> Option<DbFingerprint> {
        DbFingerprint::from_path(&self.db_path)
    }

    fn checkout(self: &Arc<Self>) -> Result<PooledDb, NifrsError> {
        let fp = self.current_fingerprint();
        {
            let mut guard = self
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if guard.fingerprint != fp {
                guard.idle.clear();
                guard.fingerprint = fp;
            }
            if let Some(db) = guard.idle.pop() {
                return Ok(PooledDb {
                    pool: Arc::clone(self),
                    db: Some(db),
                    fingerprint: fp,
                });
            }
        }
        let db = Database::open_readonly(&self.db_path)?;
        Ok(PooledDb {
            pool: Arc::clone(self),
            db: Some(db),
            fingerprint: fp,
        })
    }
}

struct PooledDb {
    pool: Arc<DbPool>,
    db: Option<Database>,
    fingerprint: Option<DbFingerprint>,
}

impl Deref for PooledDb {
    type Target = Database;

    fn deref(&self) -> &Self::Target {
        self.db
            .as_ref()
            .expect("PooledDb só liberta a ligação no Drop")
    }
}

impl Drop for PooledDb {
    fn drop(&mut self) {
        if let Some(db) = self.db.take() {
            let mut guard = self
                .pool
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if guard.fingerprint == self.fingerprint && guard.idle.len() < self.pool.max_idle {
                guard.idle.push(db);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum CacheKey {
    Indicators(String),
    Market {
        nif: String,
        cpv: Option<String>,
    },
    Status,
    Entity {
        nif: String,
        limit: usize,
    },
    EntityAnalytics {
        nif: String,
        top: usize,
    },
    SectorsList {
        limit: usize,
    },
    SectorSummary {
        cae: String,
        top: usize,
    },
    RegionsList {
        limit: usize,
    },
    RegionSummary {
        sede: String,
        top: usize,
    },
    FundingCalls {
        text: Option<String>,
        limit: usize,
    },
    FundingCall {
        code: String,
        limit: usize,
    },
    Rankings {
        source: &'static str,
        ano: Option<i64>,
        imposto: String,
        papel: String,
        sede: String,
        cae: String,
        pme: Option<bool>,
        startup: bool,
        limit: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum InflightOutcome {
    Ok(Bytes),
    NotFound,
    Err(StatusCode, String),
}

struct ResponseCacheInner {
    fingerprint: Option<DbFingerprint>,
    entries: HashMap<CacheKey, (Instant, Bytes)>,
    next_inflight_id: u64,
    inflight: HashMap<CacheKey, (u64, watch::Receiver<Option<InflightOutcome>>)>,
}

enum CacheProbe {
    Hit(Bytes),
    Wait(watch::Receiver<Option<InflightOutcome>>),
    Leader {
        id: u64,
        tx: watch::Sender<Option<InflightOutcome>>,
        rx: watch::Receiver<Option<InflightOutcome>>,
    },
}

struct InflightCleanup {
    cache: Arc<ResponseCache>,
    key: CacheKey,
    id: u64,
}

impl Drop for InflightCleanup {
    fn drop(&mut self) {
        self.cache.clear_inflight(&self.key, self.id);
    }
}

/// Cache em memória para respostas JSON agregadas e perfis (`status`, `entities`, `analytics`,
/// `sectors`, `regions`, `funding-calls`, `rankings`), com *singleflight* sem perda de notificações (`watch`),
/// partilha de resultado/erro para pedidos concorrentes idênticos e invalidação automática quando
/// o ficheiro SQLite muda ou expira o TTL.
struct ResponseCache {
    ttl: Duration,
    max_entries: usize,
    inner: Mutex<ResponseCacheInner>,
}

impl ResponseCache {
    fn new(ttl: Duration, max_entries: usize) -> Self {
        Self {
            ttl,
            max_entries,
            inner: Mutex::new(ResponseCacheInner {
                fingerprint: None,
                entries: HashMap::new(),
                next_inflight_id: 0,
                inflight: HashMap::new(),
            }),
        }
    }

    #[cfg(test)]
    fn get(&self, key: &CacheKey, fp: Option<DbFingerprint>) -> Option<Bytes> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.fingerprint != fp {
            guard.entries.clear();
            guard.inflight.clear();
            guard.fingerprint = fp;
            return None;
        }
        if let Some((ts, body)) = guard.entries.get(key) {
            if ts.elapsed() < self.ttl {
                return Some(body.clone());
            }
            guard.entries.remove(key);
        }
        None
    }

    fn probe_or_claim(&self, key: &CacheKey, fp: Option<DbFingerprint>) -> CacheProbe {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.fingerprint != fp {
            guard.entries.clear();
            guard.inflight.clear();
            guard.fingerprint = fp;
        }
        if let Some((ts, body)) = guard.entries.get(key) {
            if ts.elapsed() < self.ttl {
                return CacheProbe::Hit(body.clone());
            }
            guard.entries.remove(key);
        }
        if let Some((_, rx)) = guard.inflight.get(key) {
            return CacheProbe::Wait(rx.clone());
        }
        guard.next_inflight_id = guard.next_inflight_id.wrapping_add(1);
        let id = guard.next_inflight_id;
        let (tx, rx) = watch::channel(None);
        guard.inflight.insert(key.clone(), (id, rx.clone()));
        CacheProbe::Leader { id, tx, rx }
    }

    /// Retira um cálculo por que já ninguém espera. A cache fica bloqueada durante
    /// a verificação, para que um pedido novo inicie o seu próprio cálculo.
    fn drop_if_abandoned(
        &self,
        key: &CacheKey,
        id: u64,
        tx: &watch::Sender<Option<InflightOutcome>>,
    ) -> bool {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let registered = guard.inflight.get(key).is_some_and(|(i, _)| *i == id);
        // O próprio registo guarda uma cópia do recetor.
        let abandoned = tx.receiver_count() == usize::from(registered);
        if abandoned && registered {
            guard.inflight.remove(key);
        }
        abandoned
    }

    fn clear_inflight(&self, key: &CacheKey, id: u64) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard
            .inflight
            .get(key)
            .is_some_and(|(cur_id, _)| *cur_id == id)
        {
            guard.inflight.remove(key);
        }
    }

    fn insert(
        &self,
        key: CacheKey,
        computed_fp: Option<DbFingerprint>,
        current_fp: Option<DbFingerprint>,
        body: Bytes,
    ) {
        // Nunca publicar numa geração mais recente uma resposta calculada sobre um snapshot anterior
        if computed_fp != current_fp {
            return;
        }
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.fingerprint != computed_fp {
            guard.entries.clear();
            guard.inflight.clear();
            guard.fingerprint = computed_fp;
        }
        if guard.entries.len() >= self.max_entries {
            let ttl = self.ttl;
            guard.entries.retain(|_, (ts, _)| ts.elapsed() < ttl);
            if guard.entries.len() >= self.max_entries {
                guard.entries.clear();
            }
        }
        guard.entries.insert(key, (Instant::now(), body));
    }
}

#[derive(Clone)]
struct AppState {
    db_pool: Arc<DbPool>,
    resp_cache: Arc<ResponseCache>,
    vies_cache: Arc<Mutex<HashMap<String, (Instant, ViesCheckResult)>>>,
    external_sem: Arc<Semaphore>,
    /// Cada consulta de avisos lê as tabelas inteiras. As que excedem este
    /// limite esperam, sem atrasar as fichas e as outras rotas.
    calls_sem: Arc<Semaphore>,
}

#[derive(Debug, Deserialize)]
struct LookupQuery {
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct MarketQuery {
    cpv: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AnalyticsQuery {
    top: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct ReportQuery {
    format: Option<String>,
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct TopListQuery {
    limit: Option<usize>,
    top: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct SearchQuery {
    cpv: Option<String>,
    q: Option<String>,
    sede: Option<String>,
    cae: Option<String>,
    pme: Option<bool>,
    startup: Option<bool>,
    fonte: Option<String>,
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct FundingCallsQuery {
    q: Option<String>,
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct CompareQuery {
    nifs: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RankingsQuery {
    fonte: Option<String>,
    ano: Option<i64>,
    imposto: Option<String>,
    papel: Option<String>,
    sede: Option<String>,
    cae: Option<String>,
    pme: Option<bool>,
    startup: Option<bool>,
    limit: Option<usize>,
}

struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
}

impl From<NifrsError> for ApiError {
    fn from(err: NifrsError) -> Self {
        match err {
            NifrsError::InvalidOrFilteredNif(_) => {
                Self::new(StatusCode::BAD_REQUEST, err.to_string())
            }
            NifrsError::EntityNotFound => Self::new(StatusCode::NOT_FOUND, err.to_string()),
            NifrsError::DatabaseNotFound(_) => {
                Self::new(StatusCode::SERVICE_UNAVAILABLE, err.to_string())
            }
            other => Self::new(StatusCode::INTERNAL_SERVER_ERROR, other.to_string()),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

/// Extratores do axum com os erros no mesmo formato JSON que o resto da API.
struct Query<T>(T);
struct AxumPath<T>(T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequestParts<S> for Query<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        axum::extract::Query::from_request_parts(parts, state)
            .await
            .map(|axum::extract::Query(value)| Self(value))
            .map_err(|e| invalid_parameter(e.status(), &e.body_text()))
    }
}

impl<T: DeserializeOwned + Send, S: Send + Sync> FromRequestParts<S> for AxumPath<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        axum::extract::Path::from_request_parts(parts, state)
            .await
            .map(|axum::extract::Path(value)| Self(value))
            .map_err(|e| invalid_parameter(e.status(), &e.body_text()))
    }
}

fn invalid_parameter(status: StatusCode, detail: &str) -> ApiError {
    let detail = detail
        .strip_prefix("Failed to deserialize query string: ")
        .or_else(|| detail.strip_prefix("Invalid URL: "))
        .unwrap_or(detail);
    ApiError::new(status, format!("Parâmetro inválido ({detail})"))
}

async fn unknown_route() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "Rota inexistente. Consulta /api/v1/openapi.json.",
    )
}

async fn unsupported_method() -> ApiError {
    ApiError::new(
        StatusCode::METHOD_NOT_ALLOWED,
        "Método não suportado. Usa GET.",
    )
}

pub fn build_router(db_path: PathBuf) -> Router {
    let state = AppState {
        db_pool: Arc::new(DbPool::new(db_path, DB_POOL_MAX_IDLE)),
        resp_cache: Arc::new(ResponseCache::new(
            RESPONSE_CACHE_TTL,
            RESPONSE_CACHE_MAX_ENTRIES,
        )),
        vies_cache: Arc::new(Mutex::new(HashMap::new())),
        external_sem: Arc::new(Semaphore::new(3)),
        calls_sem: Arc::new(Semaphore::new(2)),
    };

    Router::new()
        .route("/", get(index))
        .route("/ui", get(web_ui))
        .route("/demo-data.js", get(web_demo_js))
        .route("/favicon.svg", get(web_favicon))
        .route("/dm-sans-latin.woff2", get(web_font_latin))
        .route("/dm-sans-latin-ext.woff2", get(web_font_latin_ext))
        .route("/health", get(health))
        .route("/api/v1/openapi.json", get(openapi))
        .route("/api/v1/status", get(status))
        .route("/api/v1/entities/{nif}", get(lookup_entity))
        .route("/api/v1/entities/{nif}/indicators", get(indicators))
        .route("/api/v1/entities/{nif}/market", get(market))
        .route("/api/v1/entities/{nif}/analytics", get(entity_analytics))
        .route("/api/v1/entities/{nif}/report", get(entity_report))
        .route("/api/v1/entities/{nif}/vies", get(entity_vies))
        .route("/api/v1/entities/{nif}/ine-cae", get(entity_ine_cae))
        .route("/api/v1/sectors/{cae}/ine/{revisao}", get(ine_conversion))
        .route("/api/v1/sectors", get(list_sectors))
        .route("/api/v1/sectors/{cae}", get(sector_summary))
        .route("/api/v1/regions", get(list_regions))
        .route("/api/v1/regions/{sede}", get(region_summary))
        .route("/api/v1/funding-calls", get(funding_calls))
        .route("/api/v1/funding-calls/{codigo}", get(funding_call))
        .route("/api/v1/search", get(search_entities))
        .route("/api/v1/rankings", get(rankings))
        .route("/api/v1/compare", get(compare_entities))
        .fallback(unknown_route)
        .method_not_allowed_fallback(unsupported_method)
        .layer(CompressionLayer::new())
        .layer(CorsLayer::permissive())
        .with_state(state)
}

/// Arranca o servidor HTTP local / self-hosted (`axum`) sobre a base de dados SQLite.
pub fn run_serve(
    db_path: &Path,
    host: &str,
    port: u16,
    with_watch: bool,
    watch_edit: bool,
) -> nifrs_core::error::Result<()> {
    // Valida imediatamente que a base de dados existe e abre corretamente antes de escutar
    let status = Database::open_readonly(db_path)?.sources_status()?;

    let addr: SocketAddr = format!("{host}:{port}")
        .parse()
        .map_err(|e| NifrsError::Other(format!("Endereço inválido '{host}:{port}': {e}")))?;

    let with_watch = with_watch || watch_edit;
    if with_watch && !addr.ip().is_loopback() {
        return Err(NifrsError::Other(
            "O painel privado requer um endereço de loopback".into(),
        ));
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    let router = build_router(db_path.to_path_buf());

    rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(addr).await?;
        let addr = listener.local_addr()?;
        // Rota separada, sem a política CORS permissiva nem a cache da API pública.
        let router = if with_watch {
            router.merge(dashboard::router(db_path, addr, watch_edit)?)
        } else {
            router
        };
        eprintln!(
            "nifrs v{} API a escutar em http://{} ({} entidades, {} fontes)",
            nifrs_core::VERSION,
            addr,
            status.total_entities,
            status.sources.len()
        );
        eprintln!("Endpoints:");
        eprintln!("  GET http://{addr}/ui  (interface web offline)");
        eprintln!("  GET http://{addr}/health");
        eprintln!("  GET http://{addr}/api/v1/openapi.json");
        eprintln!("  GET http://{addr}/api/v1/entities/{{nif}}/indicators");
        eprintln!("  GET http://{addr}/api/v1/entities/{{nif}}/market?cpv=336");
        eprintln!("  GET http://{addr}/api/v1/status");
        eprintln!("  GET http://{addr}/api/v1/entities/{{nif}}?limit=15");
        eprintln!("  GET http://{addr}/api/v1/entities/{{nif}}/analytics?top=10");
        eprintln!("  GET http://{addr}/api/v1/entities/{{nif}}/report?format=html|md&limit=15");
        eprintln!(
            "  GET http://{addr}/api/v1/entities/{{nif}}/vies  (validação IVA UE em tempo real)"
        );
        eprintln!("  GET http://{addr}/api/v1/sectors?limit=20  e  /api/v1/sectors/{{cae}}?top=15");
        eprintln!(
            "  GET http://{addr}/api/v1/regions?limit=20  e  /api/v1/regions/{{sede}}?top=15"
        );
        eprintln!("  GET http://{addr}/api/v1/search?q={{termo}}&limit=20");
        eprintln!("  GET http://{addr}/api/v1/rankings?fonte=bf&ano=2025&limit=20");
        eprintln!("  GET http://{addr}/api/v1/compare?nifs=500391670,504615947");

        axum::serve(listener, router)
            .with_graceful_shutdown(shutdown_signal())
            .await?;
        Ok::<(), std::io::Error>(())
    })?;

    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    eprintln!("\nA encerrar servidor nifrs...");
}

async fn web_ui() -> impl IntoResponse {
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::X_FRAME_OPTIONS, "DENY"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        Html(WEB_UI_HTML),
    )
}

async fn web_demo_js() -> impl IntoResponse {
    (
        [
            (
                header::CONTENT_TYPE,
                "application/javascript; charset=utf-8",
            ),
            (header::CACHE_CONTROL, "public, max-age=300"),
        ],
        WEB_DEMO_JS,
    )
}

async fn web_favicon() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "image/svg+xml"),
            (header::CACHE_CONTROL, "public, max-age=300"),
        ],
        WEB_FAVICON_SVG,
    )
}

async fn web_font_latin() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "font/woff2"),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        WEB_FONT_LATIN,
    )
}

async fn web_font_latin_ext() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "font/woff2"),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        WEB_FONT_LATIN_EXT,
    )
}

async fn index() -> impl IntoResponse {
    Json(json!({
        "name": "nifrs",
        "version": nifrs_core::VERSION,
        "description": "API local de dados abertos oficiais de Portugal (dados.gov.pt e Autoridade Tributária) para pessoas coletivas e entidades públicas",
        "endpoints": [
            "/ui",
            "/health",
            "/api/v1/openapi.json",
            "/api/v1/status",
            "/api/v1/entities/{nif}/indicators",
            "/api/v1/entities/{nif}/market?cpv=336",
            "/api/v1/entities/{nif}?limit=15",
            "/api/v1/entities/{nif}/analytics?top=10",
            "/api/v1/entities/{nif}/report?format=html|md&limit=15",
            "/api/v1/entities/{nif}/vies",
            "/api/v1/entities/{nif}/ine-cae",
            "/api/v1/sectors/{cae}/ine/{revisao}",
            "/api/v1/sectors?limit=20",
            "/api/v1/sectors/{cae}?top=15",
            "/api/v1/regions?limit=20",
            "/api/v1/regions/{sede}?top=15",
            "/api/v1/funding-calls?q={termo}&limit=10",
            "/api/v1/funding-calls/{codigo}?limit=10",
            "/api/v1/search?q={termo}&limit=20",
            "/api/v1/rankings?fonte=bf&ano=2025&limit=20",
            "/api/v1/compare?nifs={nif1},{nif2}"
        ]
    }))
}

async fn openapi() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        include_str!("openapi.json"),
    )
}

async fn health() -> impl IntoResponse {
    Json(json!({
        "status": "ok",
        "version": nifrs_core::VERSION
    }))
}

fn json_raw_response(body: Bytes) -> Response {
    (
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body,
    )
        .into_response()
}

async fn singleflight_optional_json<F>(
    state: &AppState,
    cache_key: CacheKey,
    compute_bytes: F,
) -> Result<Option<Response>, ApiError>
where
    F: FnOnce(&Database) -> Result<Option<Bytes>, ApiError> + Send + 'static,
{
    let mut compute_opt = Some(compute_bytes);
    for _attempt in 0..2 {
        let fp = state.db_pool.current_fingerprint();
        let mut rx = match state.resp_cache.probe_or_claim(&cache_key, fp) {
            CacheProbe::Hit(hit) => return Ok(Some(json_raw_response(hit))),
            CacheProbe::Wait(rx) => rx,
            CacheProbe::Leader { id, tx, rx } => {
                let Some(compute_fn) = compute_opt.take() else {
                    state.resp_cache.clear_inflight(&cache_key, id);
                    return Err(ApiError::new(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Falha interna ao calcular resposta em cache.".to_string(),
                    ));
                };
                let pool = Arc::clone(&state.db_pool);
                let cache = Arc::clone(&state.resp_cache);
                let key_owned = cache_key.clone();
                let calls_sem = matches!(
                    cache_key,
                    CacheKey::FundingCalls { .. } | CacheKey::FundingCall { .. }
                )
                .then(|| Arc::clone(&state.calls_sem));
                // Tarefa destacada: mesmo que o cliente líder cancele o pedido HTTP a meio,
                // o `spawn_blocking` em curso conclui, atualiza a cache e responde aos restantes waiters.
                tokio::spawn(async move {
                    let _cleanup = InflightCleanup {
                        cache: Arc::clone(&cache),
                        key: key_owned.clone(),
                        id,
                    };
                    let _permit = match calls_sem {
                        Some(sem) => {
                            let permit = sem.acquire_owned().await.ok();
                            // Quem fecha a página ou muda a pesquisa liberta o lugar na fila.
                            if cache.drop_if_abandoned(&key_owned, id, &tx) {
                                return;
                            }
                            permit
                        }
                        None => None,
                    };
                    let pool_for_block = Arc::clone(&pool);
                    let join_res = tokio::task::spawn_blocking(move || {
                        let db = pool_for_block.checkout().map_err(ApiError::from)?;
                        let conn_fp = db.fingerprint;
                        let body = compute_fn(&db)?;
                        Ok::<(Option<DbFingerprint>, Option<Bytes>), ApiError>((conn_fp, body))
                    })
                    .await;

                    let outcome = match join_res {
                        Ok(Ok((conn_fp, Some(body)))) => {
                            let fp_now = pool.current_fingerprint();
                            cache.insert(key_owned.clone(), conn_fp, fp_now, body.clone());
                            InflightOutcome::Ok(body)
                        }
                        Ok(Ok((_, None))) => InflightOutcome::NotFound,
                        Ok(Err(api_err)) => InflightOutcome::Err(api_err.status, api_err.message),
                        Err(join_err) => InflightOutcome::Err(
                            StatusCode::INTERNAL_SERVER_ERROR,
                            join_err.to_string(),
                        ),
                    };
                    cache.clear_inflight(&key_owned, id);
                    let _ = tx.send(Some(outcome));
                });
                rx
            }
        };

        if let Ok(val) = rx.wait_for(|v| v.is_some()).await {
            return match val.as_ref().expect("watch aguardou Some") {
                InflightOutcome::Ok(body) => Ok(Some(json_raw_response(body.clone()))),
                InflightOutcome::NotFound => Ok(None),
                InflightOutcome::Err(status, msg) => Err(ApiError::new(*status, msg.clone())),
            };
        }
        // Só ocorre se o worker líder sofrer panic inesperado e largar `tx` sem enviar resultado:
        // tenta mais uma vez com segurança.
    }
    Err(ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "A consulta concorrente foi interrompida antes de concluir.".to_string(),
    ))
}

async fn cached_optional_json_query<T, F>(
    state: &AppState,
    cache_key: CacheKey,
    not_found_msg: String,
    compute: F,
) -> Result<Response, ApiError>
where
    T: Serialize + Send + 'static,
    F: FnOnce(&Database) -> nifrs_core::error::Result<Option<T>> + Send + 'static,
{
    match singleflight_optional_json(state, cache_key, move |db| {
        let val_opt = compute(db).map_err(ApiError::from)?;
        match val_opt {
            Some(val) => {
                let bytes = Bytes::from(serde_json::to_vec(&val).map_err(NifrsError::from)?);
                Ok(Some(bytes))
            }
            None => Ok(None),
        }
    })
    .await?
    {
        Some(resp) => Ok(resp),
        None => Err(ApiError::new(StatusCode::NOT_FOUND, not_found_msg)),
    }
}

async fn cached_json_query<T, F>(
    state: &AppState,
    cache_key: CacheKey,
    bad_request_on_other: bool,
    compute: F,
) -> Result<Response, ApiError>
where
    T: Serialize + Send + 'static,
    F: FnOnce(&Database) -> nifrs_core::error::Result<T> + Send + 'static,
{
    match singleflight_optional_json(state, cache_key, move |db| {
        let val = compute(db).map_err(|e| match e {
            NifrsError::Other(msg) if bad_request_on_other => {
                ApiError::new(StatusCode::BAD_REQUEST, msg)
            }
            other => ApiError::from(other),
        })?;
        let bytes = Bytes::from(serde_json::to_vec(&val).map_err(NifrsError::from)?);
        Ok(Some(bytes))
    })
    .await?
    {
        Some(resp) => Ok(resp),
        None => Err(ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Resposta ausente inesperada para consulta obrigatória.".to_string(),
        )),
    }
}

async fn status(State(state): State<AppState>) -> Result<Response, ApiError> {
    cached_json_query(&state, CacheKey::Status, false, |db| db.status_report()).await
}

async fn lookup_entity(
    State(state): State<AppState>,
    AxumPath(raw_nif): AxumPath<String>,
    Query(q): Query<LookupQuery>,
) -> Result<Response, ApiError> {
    let nif = match parse_collective_nif(&raw_nif) {
        NifParseOutcome::Accepted { nif, .. } => nif,
        NifParseOutcome::FilteredPersonal | NifParseOutcome::InvalidOrNonPt => {
            return Err(ApiError::from(NifrsError::InvalidOrFilteredNif(raw_nif)));
        }
    };
    let limit = q.limit.unwrap_or(15).clamp(1, 200);
    let cache_key = CacheKey::Entity {
        nif: nif.clone(),
        limit,
    };
    let not_found = format!("Nenhum registo encontrado para o NIF {raw_nif}");
    cached_optional_json_query(&state, cache_key, not_found, move |db| {
        db.lookup_nif(&nif, limit)
    })
    .await
}

async fn indicators(
    State(state): State<AppState>,
    AxumPath(raw): AxumPath<String>,
) -> Result<Response, ApiError> {
    let NifParseOutcome::Accepted { nif, .. } = parse_collective_nif(&raw) else {
        return Err(ApiError::from(NifrsError::InvalidOrFilteredNif(raw)));
    };
    cached_json_query(&state, CacheKey::Indicators(nif.clone()), true, move |db| {
        db.indicators(&nif)
    })
    .await
}

async fn market(
    State(state): State<AppState>,
    AxumPath(raw): AxumPath<String>,
    Query(q): Query<MarketQuery>,
) -> Result<Response, ApiError> {
    let NifParseOutcome::Accepted { nif, .. } = parse_collective_nif(&raw) else {
        return Err(ApiError::from(NifrsError::InvalidOrFilteredNif(raw)));
    };
    // A forma normalizada evita repetir a consulta para códigos equivalentes.
    let cpv = match q.cpv.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        Some(code) => Some(
            normalizar_cpv(code)
                .map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, e.to_string()))?,
        ),
        None => None,
    };
    let key = CacheKey::Market {
        nif: nif.clone(),
        cpv: cpv.clone(),
    };
    cached_json_query(&state, key, true, move |db| db.market(&nif, cpv.as_deref())).await
}

async fn entity_analytics(
    State(state): State<AppState>,
    AxumPath(raw_nif): AxumPath<String>,
    Query(q): Query<AnalyticsQuery>,
) -> Result<Response, ApiError> {
    let nif = match parse_collective_nif(&raw_nif) {
        NifParseOutcome::Accepted { nif, .. } => nif,
        NifParseOutcome::FilteredPersonal | NifParseOutcome::InvalidOrNonPt => {
            return Err(ApiError::from(NifrsError::InvalidOrFilteredNif(raw_nif)));
        }
    };
    let top = q.top.unwrap_or(10).clamp(1, 50);
    let cache_key = CacheKey::EntityAnalytics {
        nif: nif.clone(),
        top,
    };
    let not_found = format!("Nenhum registo encontrado para o NIF {raw_nif}");
    cached_optional_json_query(&state, cache_key, not_found, move |db| {
        db.entity_analytics(&nif, top)
    })
    .await
}

async fn entity_report(
    State(state): State<AppState>,
    AxumPath(nif): AxumPath<String>,
    Query(q): Query<ReportQuery>,
) -> Result<Response, ApiError> {
    let fmt_raw = q.format.as_deref().unwrap_or("md");
    let fmt = ReportFormat::parse(fmt_raw)
        .map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, e.to_string()))?;
    let limit = q.limit.unwrap_or(15).clamp(1, 200);
    let pool = Arc::clone(&state.db_pool);
    let nif_clone = nif.clone();

    let rendered = tokio::task::spawn_blocking(move || {
        let db = pool.checkout()?;
        let found = db.lookup_nif(&nif_clone, limit)?;
        Ok::<Option<(String, String)>, NifrsError>(found.map(|profile| {
            let body = render_database_report(&db, &profile, fmt);
            (profile.nif, body)
        }))
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;

    let Some((resolved_nif, body)) = rendered else {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            format!("Nenhum registo encontrado para o NIF {nif}"),
        ));
    };

    let filename = format!("nifrs-{resolved_nif}.{}", fmt.extension());
    let disposition = format!("inline; filename=\"{filename}\"");
    let mut resp = (
        [
            (header::CONTENT_TYPE, fmt.content_type().to_string()),
            (header::CONTENT_DISPOSITION, disposition),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
        ],
        body,
    )
        .into_response();
    if fmt == ReportFormat::Html {
        resp.headers_mut().insert(
            header::CONTENT_SECURITY_POLICY,
            header::HeaderValue::from_static(
                "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; font-src data:; img-src 'none'",
            ),
        );
    }
    Ok(resp)
}

async fn list_sectors(
    State(state): State<AppState>,
    Query(q): Query<TopListQuery>,
) -> Result<Response, ApiError> {
    let limit = q.limit.or(q.top).unwrap_or(20).clamp(1, 200);
    cached_json_query(&state, CacheKey::SectorsList { limit }, false, move |db| {
        db.list_sectors(limit)
    })
    .await
}

async fn sector_summary(
    State(state): State<AppState>,
    AxumPath(cae): AxumPath<String>,
    Query(q): Query<TopListQuery>,
) -> Result<Response, ApiError> {
    let top = q.top.or(q.limit).unwrap_or(15).clamp(1, 50);
    let cache_key = CacheKey::SectorSummary {
        cae: cae.trim().to_ascii_lowercase(),
        top,
    };
    cached_json_query(&state, cache_key, true, move |db| {
        db.sector_summary(&cae, top)
    })
    .await
}

async fn list_regions(
    State(state): State<AppState>,
    Query(q): Query<TopListQuery>,
) -> Result<Response, ApiError> {
    let limit = q.limit.or(q.top).unwrap_or(20).clamp(1, 200);
    cached_json_query(&state, CacheKey::RegionsList { limit }, false, move |db| {
        db.list_regions(limit)
    })
    .await
}

async fn region_summary(
    State(state): State<AppState>,
    AxumPath(sede): AxumPath<String>,
    Query(q): Query<TopListQuery>,
) -> Result<Response, ApiError> {
    let top = q.top.or(q.limit).unwrap_or(15).clamp(1, 50);
    // Preserva a grafia aparada de `sede` porque `RegionSummary.sede_pesquisada` devolve esse texto
    let cache_key = CacheKey::RegionSummary {
        sede: sede.trim().to_string(),
        top,
    };
    cached_json_query(&state, cache_key, true, move |db| {
        db.region_summary(&sede, top)
    })
    .await
}

async fn entity_ine_cae(
    State(state): State<AppState>,
    AxumPath(nif): AxumPath<String>,
) -> Result<impl IntoResponse, ApiError> {
    ine_request(&state, move || nifrs_core::ine_cae::consultar(&nif)).await
}

async fn ine_conversion(
    State(state): State<AppState>,
    AxumPath((code, rev)): AxumPath<(String, u8)>,
) -> Result<impl IntoResponse, ApiError> {
    if !matches!(rev, 3 | 4)
        || code.len() != 5
        || !code.bytes().all(|b| b.is_ascii_digit())
        || code == "00000"
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Indica um CAE de cinco dígitos e a revisão de origem (3 ou 4).",
        ));
    }
    ine_request(&state, move || nifrs_core::ine_cae::converter(&code, rev)).await
}

async fn ine_request<T: serde::Serialize + Send + 'static>(
    state: &AppState,
    request: impl FnOnce() -> nifrs_core::error::Result<T> + Send + 'static,
) -> Result<([(&'static str, &'static str); 1], Json<T>), ApiError> {
    let permit = Arc::clone(&state.external_sem)
        .acquire_owned()
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        request()
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| match e {
        NifrsError::InvalidOrFilteredNif(_) => ApiError::from(e),
        _ => ApiError::new(StatusCode::BAD_GATEWAY, e.to_string()),
    })?;
    Ok(([("cache-control", "no-store")], Json(result)))
}

async fn entity_vies(
    State(state): State<AppState>,
    AxumPath(raw_nif): AxumPath<String>,
) -> Result<impl IntoResponse, ApiError> {
    let nif = match parse_collective_nif(&raw_nif) {
        NifParseOutcome::Accepted { nif, .. } => nif,
        NifParseOutcome::FilteredPersonal | NifParseOutcome::InvalidOrNonPt => {
            return Err(ApiError::from(NifrsError::InvalidOrFilteredNif(raw_nif)));
        }
    };

    if let Ok(guard) = state.vies_cache.lock()
        && let Some((ts, cached)) = guard.get(&nif)
    {
        let ttl = if cached.status == ViesStatus::Unavailable {
            VIES_CACHE_TTL_UNAVAILABLE
        } else {
            VIES_CACHE_TTL_DEFINITIVE
        };
        if ts.elapsed() < ttl {
            return Ok(Json(cached.clone()));
        }
    }

    let _permit = state
        .external_sem
        .acquire()
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let nif_for_req = nif.clone();
    let res = tokio::task::spawn_blocking(move || check_pt_vat(&nif_for_req))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;

    if let Ok(mut guard) = state.vies_cache.lock() {
        if guard.len() >= VIES_CACHE_MAX_ENTRIES {
            guard.retain(|_, (ts, v)| {
                let ttl = if v.status == ViesStatus::Unavailable {
                    VIES_CACHE_TTL_UNAVAILABLE
                } else {
                    VIES_CACHE_TTL_DEFINITIVE
                };
                ts.elapsed() < ttl
            });
            if guard.len() >= VIES_CACHE_MAX_ENTRIES {
                guard.clear();
            }
        }
        guard.insert(nif, (Instant::now(), res.clone()));
    }

    Ok(Json(res))
}

async fn funding_calls(
    State(state): State<AppState>,
    Query(q): Query<FundingCallsQuery>,
) -> Result<Response, ApiError> {
    let text = q.q.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
    if let Some(text) = &text
        && !text.contains(char::is_alphanumeric)
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Indica em 'q' o código de um aviso ou parte da designação.",
        ));
    }
    let limit = q.limit.unwrap_or(10).clamp(1, 200);
    let key = CacheKey::FundingCalls {
        text: text.clone(),
        limit,
    };
    cached_json_query(&state, key, false, move |db| {
        db.pesquisar_avisos(text.as_deref(), limit)
    })
    .await
}

/// As barras dos códigos do PRR chegam codificadas como `%2F`.
async fn funding_call(
    State(state): State<AppState>,
    AxumPath(raw): AxumPath<String>,
    Query(q): Query<LookupQuery>,
) -> Result<Response, ApiError> {
    let Some(code) = normalizar_aviso(&raw) else {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            format!(
                "Código de aviso inválido '{raw}'. Exemplos: MPr-2024-2 ou 01%2FC05-i14.01%2F2025"
            ),
        ));
    };
    let limit = q.limit.unwrap_or(10).clamp(1, 200);
    let key = CacheKey::FundingCall {
        code: code.clone(),
        limit,
    };
    let missing = format!("Sem operações aprovadas no aviso {}", raw.trim());
    cached_optional_json_query(&state, key, missing, move |db| db.aviso(&code, limit)).await
}

async fn search_entities(
    State(state): State<AppState>,
    Query(q): Query<SearchQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let fonte = match q.fonte.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(SearchSourceFilter::parse(raw).ok_or_else(|| {
            ApiError::new(
                StatusCode::BAD_REQUEST,
                format!(
                    "Fonte inválida '{raw}'. Valores válidos: prr, pt2030, pt2020, eu-fts, base, base-mod, base-anuncios, igf, bf, startup, consignacao, gleif, municipios, freguesias, base-convites"
                ),
            )
        })?),
        None => None,
    };
    let has_q = q.q.as_deref().map(str::trim).is_some_and(|s| !s.is_empty());
    let has_filter = q
        .sede
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty())
        || q.cae
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty())
        || q.cpv.as_deref().is_some_and(|s| !s.trim().is_empty())
        || q.pme.is_some()
        || q.startup.unwrap_or(false)
        || fonte.is_some();

    if !has_q && !has_filter {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Indica o parâmetro 'q' ou pelo menos um filtro (sede, cae, cpv, pme, startup, fonte).",
        ));
    }
    let filter = SearchFilter {
        cpv: q.cpv,
        query: q.q,
        sede: q.sede,
        cae: q.cae,
        pme: q.pme,
        only_startup: q.startup.unwrap_or(false),
        fonte,
        limit: q.limit.unwrap_or(20).clamp(1, 200),
    };
    let pool = Arc::clone(&state.db_pool);

    let hits =
        tokio::task::spawn_blocking(move || pool.checkout()?.search_entities_filtered(&filter))
            .await
            .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;

    Ok(Json(hits))
}

async fn compare_entities(
    State(state): State<AppState>,
    Query(q): Query<CompareQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let raw = q.nifs.unwrap_or_default();
    let mut unique_nifs: Vec<String> = Vec::new();
    for part in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        match parse_collective_nif(part) {
            NifParseOutcome::Accepted { nif, .. } => {
                if !unique_nifs.contains(&nif) {
                    unique_nifs.push(nif);
                }
            }
            NifParseOutcome::FilteredPersonal | NifParseOutcome::InvalidOrNonPt => {
                return Err(ApiError::from(NifrsError::InvalidOrFilteredNif(
                    part.to_string(),
                )));
            }
        }
    }
    if unique_nifs.len() < 2 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Indica pelo menos 2 NIFs coletivos distintos separados por vírgula em 'nifs' (ex.: ?nifs=500391670,504615947).",
        ));
    }
    if unique_nifs.len() > 10 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "A comparação aceita no máximo 10 NIFs distintos de cada vez.",
        ));
    }
    let pool = Arc::clone(&state.db_pool);
    let res = tokio::task::spawn_blocking(move || pool.checkout()?.compare_nifs(&unique_nifs))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;

    Ok(Json(res))
}

async fn rankings(
    State(state): State<AppState>,
    Query(q): Query<RankingsQuery>,
) -> Result<Response, ApiError> {
    let fonte_raw = q.fonte.as_deref().unwrap_or("bf");
    let source = RankingSource::parse(fonte_raw).ok_or_else(|| {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            format!(
                "Fonte inválida '{fonte_raw}'. Valores válidos: bf, base, base-mod, base-anuncios, prr, pt2030, pt2020, eu-fts, igf"
            ),
        )
    })?;
    let limit = q.limit.unwrap_or(20).clamp(1, 200);
    let papel_key = match source {
        // `prr_entidades.papel_entidade` é comparado preservando maiúsculas/minúsculas
        RankingSource::Prr => q.papel.as_deref().unwrap_or("").trim().to_string(),
        _ => q.papel.as_deref().unwrap_or("").trim().to_lowercase(),
    };
    let cache_key = CacheKey::Rankings {
        source: source.as_str(),
        ano: q.ano,
        imposto: q.imposto.as_deref().unwrap_or("").trim().to_uppercase(),
        papel: papel_key,
        sede: q.sede.as_deref().unwrap_or("").trim().to_lowercase(),
        cae: q.cae.as_deref().unwrap_or("").trim().to_string(),
        pme: q.pme,
        startup: q.startup.unwrap_or(false),
        limit,
    };
    let filter = RankingFilter {
        source,
        ano: q.ano,
        imposto: q.imposto,
        papel: q.papel,
        sede: q.sede,
        cae: q.cae,
        pme: q.pme,
        only_startup: q.startup.unwrap_or(false),
        limit,
    };
    cached_json_query(&state, cache_key, false, move |db| db.top_entities(&filter)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_pool_reuses_connections_and_invalidates_cache_on_fingerprint_change() {
        let dir =
            std::env::temp_dir().join(format!("nifrs-serve-pool-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let db_path = dir.join("test.sqlite");
        let _ = fs::remove_file(&db_path);

        // Cria base SQLite mínima
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            nifrs_core::schema::init_schema(&conn).unwrap();
            conn.execute(
                "INSERT INTO entidades (nif, kind, nome_principal) VALUES ('500391670', 'pessoa_coletiva', 'TESTE SA')",
                [],
            )
            .unwrap();
        }

        let pool = Arc::new(DbPool::new(db_path.clone(), 4));
        {
            let db = pool.checkout().unwrap();
            assert_eq!(db.sources_status().unwrap().total_entities, 1);
        }
        // Ligação foi devolvida ao pool
        assert_eq!(pool.inner.lock().unwrap().idle.len(), 1);
        {
            let db = pool.checkout().unwrap();
            assert_eq!(pool.inner.lock().unwrap().idle.len(), 0);
            assert!(db.lookup_nif("500391670", 5).unwrap().is_some());
        }
        assert_eq!(pool.inner.lock().unwrap().idle.len(), 1);

        let cache = ResponseCache::new(Duration::from_secs(60), 16);
        let fp1 = pool.current_fingerprint();
        cache.insert(
            CacheKey::Status,
            fp1,
            fp1,
            Bytes::from_static(b"{\"ok\":1}"),
        );
        assert_eq!(
            cache.get(&CacheKey::Status, fp1).as_deref(),
            Some(b"{\"ok\":1}".as_slice())
        );

        // Chaves estruturadas não colidem com ':' nem confundem grafias distintas de sede ou papel PRR
        let k_papel_colon = CacheKey::Rankings {
            source: "bf",
            ano: None,
            imposto: String::new(),
            papel: ":".into(),
            sede: String::new(),
            cae: String::new(),
            pme: None,
            startup: false,
            limit: 20,
        };
        let k_sede_colon = CacheKey::Rankings {
            source: "bf",
            ano: None,
            imposto: String::new(),
            papel: String::new(),
            sede: ":".into(),
            cae: String::new(),
            pme: None,
            startup: false,
            limit: 20,
        };
        assert_ne!(k_papel_colon, k_sede_colon);
        assert_ne!(
            CacheKey::RegionSummary {
                sede: "Lisboa".into(),
                top: 15
            },
            CacheKey::RegionSummary {
                sede: "LISBOA".into(),
                top: 15
            }
        );

        // Substitui ficheiro SQLite atomicamente (simula `nifrs update`) -> novo fingerprint
        let db_path_new = dir.join("test.sqlite.new");
        {
            let conn = rusqlite::Connection::open(&db_path_new).unwrap();
            nifrs_core::schema::init_schema(&conn).unwrap();
            conn.execute(
                "INSERT INTO entidades (nif, kind, nome_principal) VALUES ('500391670', 'pessoa_coletiva', 'TESTE SA'), ('504615947', 'pessoa_coletiva', 'TESTE 2 SA')",
                [],
            )
            .unwrap();
        }
        fs::rename(&db_path_new, &db_path).unwrap();

        let fp2 = pool.current_fingerprint();
        assert_ne!(fp1, fp2);
        assert_eq!(cache.get(&CacheKey::Status, fp2), None);
        // Resposta calculada sobre fp1 não pode ser publicada quando a geração atual já é fp2
        cache.insert(
            CacheKey::Status,
            fp1,
            fp2,
            Bytes::from_static(b"{\"stale\":true}"),
        );
        assert_eq!(cache.get(&CacheKey::Status, fp2), None);
        {
            let db = pool.checkout().unwrap();
            assert_eq!(db.sources_status().unwrap().total_entities, 2);
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn singleflight_never_loses_wakeup_and_shares_errors_across_concurrent_waiters() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();

        rt.block_on(async {
            // 1. Teste determinístico de lost-wakeup: o líder conclui e larga `tx` ANTES do waiter fazer `.await`
            let cache = ResponseCache::new(Duration::from_secs(60), 16);
            let fp = Some(DbFingerprint {
                len: 100,
                modified: None,
                #[cfg(unix)]
                ino: 1,
            });
            let (id, tx) = match cache.probe_or_claim(&CacheKey::Status, fp) {
                CacheProbe::Leader { id, tx, .. } => (id, tx),
                _ => panic!("esperava Leader"),
            };
            let mut waiter_rx = match cache.probe_or_claim(&CacheKey::Status, fp) {
                CacheProbe::Wait(rx) => rx,
                _ => panic!("esperava Wait"),
            };
            // Líder publica e conclui ANTES de qualquer `.await` no waiter
            cache.insert(CacheKey::Status, fp, fp, Bytes::from_static(b"{\"ok\":1}"));
            cache.clear_inflight(&CacheKey::Status, id);
            let _ = tx.send(Some(InflightOutcome::Ok(Bytes::from_static(b"{\"ok\":1}"))));
            drop(tx);

            let got = tokio::time::timeout(
                Duration::from_millis(200),
                waiter_rx.wait_for(|v| v.is_some()),
            )
            .await
            .expect("waiter não pode bloquear após conclusão do líder")
            .expect("watch deve entregar resultado já publicado");
            assert_eq!(
                *got,
                Some(InflightOutcome::Ok(Bytes::from_static(b"{\"ok\":1}")))
            );

            // 2. Pedidos concorrentes que dão 404 executam a consulta uma única vez, não poluem a cache
            //    e preservam a mensagem 404 com o parâmetro original de cada pedido (ex.: `500391670` vs `PT500391670`)
            let dir = std::env::temp_dir().join(format!(
                "nifrs-serve-sf-test-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir_all(&dir).unwrap();
            let db_path = dir.join("sf.sqlite");
            {
                let conn = rusqlite::Connection::open(&db_path).unwrap();
                nifrs_core::schema::init_schema(&conn).unwrap();
            }
            let state = AppState {
                db_pool: Arc::new(DbPool::new(db_path.clone(), 4)),
                resp_cache: Arc::new(ResponseCache::new(Duration::from_secs(60), 16)),
                vies_cache: Arc::new(Mutex::new(HashMap::new())),
                external_sem: Arc::new(Semaphore::new(2)),
                calls_sem: Arc::new(Semaphore::new(2)),
            };
            let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let raw_inputs = [
                "500391670",
                "PT500391670",
                "500 391 670",
                "PT 500391670",
                "500391670",
                "PT500391670",
            ];
            let mut handles = Vec::new();
            for raw in raw_inputs {
                let st = state.clone();
                let c = Arc::clone(&calls);
                let expected_msg = format!("Nenhum registo encontrado para o NIF {raw}");
                let msg_clone = expected_msg.clone();
                handles.push(tokio::spawn(async move {
                    let res = cached_optional_json_query::<serde_json::Value, _>(
                        &st,
                        CacheKey::Entity {
                            nif: "500391670".into(),
                            limit: 15,
                        },
                        msg_clone,
                        move |_db| {
                            c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            std::thread::sleep(Duration::from_millis(40));
                            Ok(None)
                        },
                    )
                    .await;
                    (expected_msg, res)
                }));
            }
            for h in handles {
                let (expected_msg, res) = h.await.unwrap();
                let err = res.unwrap_err();
                assert_eq!(err.status, StatusCode::NOT_FOUND);
                assert_eq!(err.message, expected_msg);
            }
            assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
            assert_eq!(
                state.resp_cache.get(
                    &CacheKey::Entity {
                        nif: "500391670".into(),
                        limit: 15,
                    },
                    state.db_pool.current_fingerprint()
                ),
                None
            );

            // 3. As consultas de avisos nunca ocupam mais do que o seu limite.
            let active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let peak = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let mut handles = Vec::new();
            for limit in 1..=6 {
                let (st, active, peak) = (state.clone(), Arc::clone(&active), Arc::clone(&peak));
                handles.push(tokio::spawn(async move {
                    let key = CacheKey::FundingCalls { text: None, limit };
                    cached_json_query(&st, key, false, move |_db| {
                        use std::sync::atomic::Ordering::SeqCst;
                        peak.fetch_max(active.fetch_add(1, SeqCst) + 1, SeqCst);
                        std::thread::sleep(Duration::from_millis(20));
                        active.fetch_sub(1, SeqCst);
                        Ok(limit)
                    })
                    .await
                }));
            }
            for h in handles {
                assert!(h.await.unwrap().is_ok());
            }
            assert_eq!(peak.load(std::sync::atomic::Ordering::SeqCst), 2);

            // 4. Um pedido abandonado na fila não chega a ser calculado. Os restantes sim.
            let runs = Arc::new(Mutex::new(Vec::new()));
            let request = |limit: usize| {
                let (st, runs) = (state.clone(), Arc::clone(&runs));
                tokio::spawn(async move {
                    let key = CacheKey::FundingCalls { text: None, limit };
                    cached_json_query(&st, key, false, move |_db| {
                        runs.lock().unwrap().push(limit);
                        Ok(limit)
                    })
                    .await
                })
            };
            let full = state.calls_sem.acquire_many(2).await.unwrap();
            let (gone, shared, kept) = (request(101), request(102), request(102));
            while state.resp_cache.inner.lock().unwrap().inflight.len() < 2 {
                tokio::task::yield_now().await;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
            for abandoned in [gone, shared] {
                abandoned.abort();
                assert!(abandoned.await.is_err_and(|e| e.is_cancelled()));
            }
            drop(full);
            assert!(kept.await.unwrap().is_ok());
            while !state.resp_cache.inner.lock().unwrap().inflight.is_empty() {
                tokio::task::yield_now().await;
            }
            assert_eq!(*runs.lock().unwrap(), [102]);
            assert!(request(101).await.unwrap().is_ok());
            assert_eq!(*runs.lock().unwrap(), [102, 101]);
            let _ = fs::remove_dir_all(&dir);
        });
    }
}
