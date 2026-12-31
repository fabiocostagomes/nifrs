mod cache;
mod dashboard;

use cache::{CacheKey, DbPool, ResponseCache, cached_json_query, cached_optional_json_query};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
    Database, RankingFilter, RankingSource, SearchFilter, SearchSourceFilter, codigo_operacao,
    normalizar_aviso, normalizar_cpv,
};
use nifrs_core::report::{ReportFormat, render_database_report};
use nifrs_core::vies::{ViesCheckResult, ViesStatus, check_pt_vat};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use tokio::sync::Semaphore;
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;

const VIES_CACHE_TTL_DEFINITIVE: Duration = Duration::from_secs(3600);
const VIES_CACHE_TTL_UNAVAILABLE: Duration = Duration::from_secs(60);
const VIES_CACHE_MAX_ENTRIES: usize = 512;
const DB_POOL_MAX_IDLE: usize = 8;
const RESPONSE_CACHE_TTL: Duration = Duration::from_secs(300);
const RESPONSE_CACHE_MAX_ENTRIES: usize = 256;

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
struct PlannedCallsQuery {
    q: Option<String>,
    desde: Option<String>,
    beneficiario: Option<String>,
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct CompareQuery {
    nifs: Option<String>,
    cobertura: Option<bool>,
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
            NifrsError::DatabaseNotFound(_) | NifrsError::PlanoIndisponivel => {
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
        .route(
            "/api/v1/funding-operations/{codigo}",
            get(funding_operation),
        )
        .route("/api/v1/funding-calls", get(funding_calls))
        .route("/api/v1/funding-calls/planned", get(planned_funding_calls))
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
            "/api/v1/funding-calls/planned?q={termo}&desde={AAAA-MM-DD}&beneficiario={NIF}&limit=10",
            "/api/v1/funding-calls/{codigo}?limit=10",
            "/api/v1/funding-operations/{codigo}",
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

async fn planned_funding_calls(
    State(state): State<AppState>,
    Query(q): Query<PlannedCallsQuery>,
) -> Result<Response, ApiError> {
    let text = q.q.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
    let limit = q.limit.unwrap_or(10).clamp(1, 200);
    let key = CacheKey::PlannedFundingCalls {
        text: text.clone(),
        desde: q.desde.clone(),
        beneficiario: q.beneficiario.clone(),
        limit,
    };
    cached_json_query(&state, key, true, move |db| {
        db.avisos_previstos_com_beneficiarios(
            text.as_deref(),
            q.desde.as_deref(),
            limit,
            q.beneficiario.as_deref().into(),
        )
    })
    .await
}

async fn funding_operation(
    State(state): State<AppState>,
    AxumPath(raw): AxumPath<String>,
) -> Result<Response, ApiError> {
    let code = codigo_operacao(&raw)
        .ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, "Código de operação inválido."))?
        .to_owned();
    let key = CacheKey::FundingOperation(code.clone());
    let missing = format!("Sem operação com o código {code} nesta edição.");
    cached_optional_json_query(&state, key, missing, move |db| db.operacao(&code)).await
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
    let res = tokio::task::spawn_blocking(move || {
        pool.checkout()?
            .compare_with_coverage(&unique_nifs, q.cobertura.unwrap_or(false))
    })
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
