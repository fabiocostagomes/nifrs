use std::collections::HashMap;
use std::fs;
use std::net::SocketAddr;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{StatusCode, header};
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
use nifrs_core::query::{Database, RankingFilter, RankingSource, SearchFilter, SearchSourceFilter};
use nifrs_core::report::{ReportFormat, render_entity_report};
use nifrs_core::vies::{ViesCheckResult, ViesStatus, check_pt_vat};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::Semaphore;
use tower_http::cors::CorsLayer;

const VIES_CACHE_TTL_DEFINITIVE: Duration = Duration::from_secs(3600);
const VIES_CACHE_TTL_UNAVAILABLE: Duration = Duration::from_secs(60);
const VIES_CACHE_MAX_ENTRIES: usize = 512;
const DB_POOL_MAX_IDLE: usize = 8;
const RESPONSE_CACHE_TTL: Duration = Duration::from_secs(300);
const RESPONSE_CACHE_MAX_ENTRIES: usize = 128;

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
    Status,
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

struct ResponseCacheInner {
    fingerprint: Option<DbFingerprint>,
    entries: HashMap<CacheKey, (Instant, Arc<str>)>,
}

/// Cache em memória para respostas JSON agregadas (`status`, `sectors`, `regions`, `rankings`),
/// invalidada automaticamente quando o ficheiro SQLite muda ou expira o TTL.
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
            }),
        }
    }

    fn get(&self, key: &CacheKey, fp: Option<DbFingerprint>) -> Option<Arc<str>> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.fingerprint != fp {
            guard.entries.clear();
            guard.fingerprint = fp;
            return None;
        }
        if let Some((ts, body)) = guard.entries.get(key) {
            if ts.elapsed() < self.ttl {
                return Some(Arc::clone(body));
            }
            guard.entries.remove(key);
        }
        None
    }

    fn insert(
        &self,
        key: CacheKey,
        computed_fp: Option<DbFingerprint>,
        current_fp: Option<DbFingerprint>,
        body: Arc<str>,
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
}

#[derive(Debug, Deserialize)]
struct LookupQuery {
    limit: Option<usize>,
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

pub fn build_router(db_path: PathBuf) -> Router {
    let state = AppState {
        db_pool: Arc::new(DbPool::new(db_path, DB_POOL_MAX_IDLE)),
        resp_cache: Arc::new(ResponseCache::new(
            RESPONSE_CACHE_TTL,
            RESPONSE_CACHE_MAX_ENTRIES,
        )),
        vies_cache: Arc::new(Mutex::new(HashMap::new())),
        external_sem: Arc::new(Semaphore::new(3)),
    };

    Router::new()
        .route("/", get(index))
        .route("/ui", get(web_ui))
        .route("/demo-data.js", get(web_demo_js))
        .route("/favicon.svg", get(web_favicon))
        .route("/dm-sans-latin.woff2", get(web_font_latin))
        .route("/dm-sans-latin-ext.woff2", get(web_font_latin_ext))
        .route("/health", get(health))
        .route("/api/v1/status", get(status))
        .route("/api/v1/entities/{nif}", get(lookup_entity))
        .route("/api/v1/entities/{nif}/analytics", get(entity_analytics))
        .route("/api/v1/entities/{nif}/report", get(entity_report))
        .route("/api/v1/entities/{nif}/vies", get(entity_vies))
        .route("/api/v1/entities/{nif}/ine-cae", get(entity_ine_cae))
        .route("/api/v1/sectors/{cae}/ine/{revisao}", get(ine_conversion))
        .route("/api/v1/sectors", get(list_sectors))
        .route("/api/v1/sectors/{cae}", get(sector_summary))
        .route("/api/v1/regions", get(list_regions))
        .route("/api/v1/regions/{sede}", get(region_summary))
        .route("/api/v1/search", get(search_entities))
        .route("/api/v1/rankings", get(rankings))
        .route("/api/v1/compare", get(compare_entities))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

/// Arranca o servidor HTTP local / self-hosted (`axum`) sobre a base de dados SQLite.
pub fn run_serve(db_path: &Path, host: &str, port: u16) -> nifrs_core::error::Result<()> {
    // Valida imediatamente que a base de dados existe e abre corretamente antes de escutar
    let status = Database::open_readonly(db_path)?.sources_status()?;

    let addr: SocketAddr = format!("{host}:{port}")
        .parse()
        .map_err(|e| NifrsError::Other(format!("Endereço inválido '{host}:{port}': {e}")))?;

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    let router = build_router(db_path.to_path_buf());

    rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(addr).await?;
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
    ([(header::CACHE_CONTROL, "no-cache")], Html(WEB_UI_HTML))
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
            "/api/v1/status",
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
            "/api/v1/search?q={termo}&limit=20",
            "/api/v1/rankings?fonte=bf&ano=2025&limit=20",
            "/api/v1/compare?nifs={nif1},{nif2}"
        ]
    }))
}

async fn health() -> impl IntoResponse {
    Json(json!({
        "status": "ok",
        "version": nifrs_core::VERSION
    }))
}

fn json_raw_response(body: Arc<str>) -> Response {
    (
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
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
    let fp = state.db_pool.current_fingerprint();
    if let Some(hit) = state.resp_cache.get(&cache_key, fp) {
        return Ok(json_raw_response(hit));
    }

    let pool = Arc::clone(&state.db_pool);
    let (conn_fp, computed) = tokio::task::spawn_blocking(move || {
        let db = pool.checkout()?;
        let conn_fp = db.fingerprint;
        let val = compute(&db)?;
        let json_str = serde_json::to_string(&val)?;
        Ok::<(Option<DbFingerprint>, String), NifrsError>((conn_fp, json_str))
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| match e {
        NifrsError::Other(msg) if bad_request_on_other => {
            ApiError::new(StatusCode::BAD_REQUEST, msg)
        }
        other => ApiError::from(other),
    })?;

    let arc_body: Arc<str> = Arc::from(computed);
    let fp_now = state.db_pool.current_fingerprint();
    state
        .resp_cache
        .insert(cache_key, conn_fp, fp_now, Arc::clone(&arc_body));
    Ok(json_raw_response(arc_body))
}

async fn status(State(state): State<AppState>) -> Result<Response, ApiError> {
    cached_json_query(&state, CacheKey::Status, false, |db| db.sources_status()).await
}

async fn lookup_entity(
    State(state): State<AppState>,
    AxumPath(nif): AxumPath<String>,
    Query(q): Query<LookupQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let limit = q.limit.unwrap_or(15).clamp(1, 200);
    let pool = Arc::clone(&state.db_pool);
    let nif_clone = nif.clone();

    let found = tokio::task::spawn_blocking(move || pool.checkout()?.lookup_nif(&nif_clone, limit))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;

    match found {
        Some(profile) => Ok(Json(profile)),
        None => Err(ApiError::new(
            StatusCode::NOT_FOUND,
            format!("Nenhum registo encontrado para o NIF {nif}"),
        )),
    }
}

async fn entity_analytics(
    State(state): State<AppState>,
    AxumPath(nif): AxumPath<String>,
    Query(q): Query<AnalyticsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let top = q.top.unwrap_or(10).clamp(1, 50);
    let pool = Arc::clone(&state.db_pool);
    let nif_clone = nif.clone();

    let found =
        tokio::task::spawn_blocking(move || pool.checkout()?.entity_analytics(&nif_clone, top))
            .await
            .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;

    match found {
        Some(report) => Ok(Json(report)),
        None => Err(ApiError::new(
            StatusCode::NOT_FOUND,
            format!("Nenhum registo encontrado para o NIF {nif}"),
        )),
    }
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

    let found = tokio::task::spawn_blocking(move || pool.checkout()?.lookup_nif(&nif_clone, limit))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;

    let Some(profile) = found else {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            format!("Nenhum registo encontrado para o NIF {nif}"),
        ));
    };

    let filename = format!("nifrs-{}.{}", profile.nif, fmt.extension());
    let body = render_entity_report(&profile, fmt);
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
        cache.insert(CacheKey::Status, fp1, fp1, Arc::from("{\"ok\":1}"));
        assert_eq!(
            cache.get(&CacheKey::Status, fp1).as_deref(),
            Some("{\"ok\":1}")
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
        cache.insert(CacheKey::Status, fp1, fp2, Arc::from("{\"stale\":true}"));
        assert_eq!(cache.get(&CacheKey::Status, fp2), None);
        {
            let db = pool.checkout().unwrap();
            assert_eq!(db.sources_status().unwrap().total_entities, 2);
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
