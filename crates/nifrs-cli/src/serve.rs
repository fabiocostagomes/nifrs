use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};

const WEB_UI_HTML: &str = include_str!(concat!(env!("OUT_DIR"), "/site/index.html"));
const WEB_DEMO_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/site/demo-data.js"));
const WEB_FAVICON_SVG: &str = include_str!(concat!(env!("OUT_DIR"), "/site/favicon.svg"));
use nifrs_core::error::NifrsError;
use nifrs_core::nif::{NifParseOutcome, parse_collective_nif};
use nifrs_core::query::{Database, RankingFilter, RankingSource, SearchFilter, SearchSourceFilter};
use nifrs_core::report::{ReportFormat, render_entity_report};
use nifrs_core::vies::{ViesCheckResult, ViesStatus, check_pt_vat};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::Semaphore;
use tower_http::cors::CorsLayer;

const VIES_CACHE_TTL_DEFINITIVE: Duration = Duration::from_secs(3600);
const VIES_CACHE_TTL_UNAVAILABLE: Duration = Duration::from_secs(60);
const VIES_CACHE_MAX_ENTRIES: usize = 512;

#[derive(Clone)]
struct AppState {
    db_path: Arc<PathBuf>,
    vies_cache: Arc<Mutex<HashMap<String, (Instant, ViesCheckResult)>>>,
    vies_sem: Arc<Semaphore>,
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
        db_path: Arc::new(db_path),
        vies_cache: Arc::new(Mutex::new(HashMap::new())),
        vies_sem: Arc::new(Semaphore::new(3)),
    };

    Router::new()
        .route("/", get(index))
        .route("/ui", get(web_ui))
        .route("/demo-data.js", get(web_demo_js))
        .route("/favicon.svg", get(web_favicon))
        .route("/health", get(health))
        .route("/api/v1/status", get(status))
        .route("/api/v1/entities/{nif}", get(lookup_entity))
        .route("/api/v1/entities/{nif}/analytics", get(entity_analytics))
        .route("/api/v1/entities/{nif}/report", get(entity_report))
        .route("/api/v1/entities/{nif}/vies", get(entity_vies))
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
    Html(WEB_UI_HTML)
}

async fn web_demo_js() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        WEB_DEMO_JS,
    )
}

async fn web_favicon() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "image/svg+xml")], WEB_FAVICON_SVG)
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

async fn status(State(state): State<AppState>) -> Result<impl IntoResponse, ApiError> {
    let db_path = state.db_path.clone();
    let res =
        tokio::task::spawn_blocking(move || Database::open_readonly(&db_path)?.sources_status())
            .await
            .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;

    Ok(Json(res))
}

async fn lookup_entity(
    State(state): State<AppState>,
    AxumPath(nif): AxumPath<String>,
    Query(q): Query<LookupQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let limit = q.limit.unwrap_or(15).clamp(1, 200);
    let db_path = state.db_path.clone();
    let nif_clone = nif.clone();

    let found = tokio::task::spawn_blocking(move || {
        Database::open_readonly(&db_path)?.lookup_nif(&nif_clone, limit)
    })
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
    let db_path = state.db_path.clone();
    let nif_clone = nif.clone();

    let found = tokio::task::spawn_blocking(move || {
        Database::open_readonly(&db_path)?.entity_analytics(&nif_clone, top)
    })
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
    let db_path = state.db_path.clone();
    let nif_clone = nif.clone();

    let found = tokio::task::spawn_blocking(move || {
        Database::open_readonly(&db_path)?.lookup_nif(&nif_clone, limit)
    })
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
                "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src 'none'",
            ),
        );
    }
    Ok(resp)
}

async fn list_sectors(
    State(state): State<AppState>,
    Query(q): Query<TopListQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let limit = q.limit.or(q.top).unwrap_or(20).clamp(1, 200);
    let db_path = state.db_path.clone();
    let res =
        tokio::task::spawn_blocking(move || Database::open_readonly(&db_path)?.list_sectors(limit))
            .await
            .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(res))
}

async fn sector_summary(
    State(state): State<AppState>,
    AxumPath(cae): AxumPath<String>,
    Query(q): Query<TopListQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let top = q.top.or(q.limit).unwrap_or(15).clamp(1, 50);
    let db_path = state.db_path.clone();
    let res = tokio::task::spawn_blocking(move || {
        Database::open_readonly(&db_path)?.sector_summary(&cae, top)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| match e {
        NifrsError::Other(msg) => ApiError::new(StatusCode::BAD_REQUEST, msg),
        other => ApiError::from(other),
    })?;
    Ok(Json(res))
}

async fn list_regions(
    State(state): State<AppState>,
    Query(q): Query<TopListQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let limit = q.limit.or(q.top).unwrap_or(20).clamp(1, 200);
    let db_path = state.db_path.clone();
    let res =
        tokio::task::spawn_blocking(move || Database::open_readonly(&db_path)?.list_regions(limit))
            .await
            .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(res))
}

async fn region_summary(
    State(state): State<AppState>,
    AxumPath(sede): AxumPath<String>,
    Query(q): Query<TopListQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let top = q.top.or(q.limit).unwrap_or(15).clamp(1, 50);
    let db_path = state.db_path.clone();
    let res = tokio::task::spawn_blocking(move || {
        Database::open_readonly(&db_path)?.region_summary(&sede, top)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| match e {
        NifrsError::Other(msg) => ApiError::new(StatusCode::BAD_REQUEST, msg),
        other => ApiError::from(other),
    })?;
    Ok(Json(res))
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
        .vies_sem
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
                    "Fonte inválida '{raw}'. Valores válidos: prr, pt2030, pt2020, eu-fts, base, base-mod, base-anuncios, igf, bf, startup, consignacao, gleif, municipios"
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
        || q.pme.is_some()
        || q.startup.unwrap_or(false)
        || fonte.is_some();

    if !has_q && !has_filter {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Indica o parâmetro 'q' ou pelo menos um filtro (sede, cae, pme, startup, fonte).",
        ));
    }
    let filter = SearchFilter {
        query: q.q,
        sede: q.sede,
        cae: q.cae,
        pme: q.pme,
        only_startup: q.startup.unwrap_or(false),
        fonte,
        limit: q.limit.unwrap_or(20).clamp(1, 200),
    };
    let db_path = state.db_path.clone();

    let hits = tokio::task::spawn_blocking(move || {
        Database::open_readonly(&db_path)?.search_entities_filtered(&filter)
    })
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
    let db_path = state.db_path.clone();
    let res = tokio::task::spawn_blocking(move || {
        Database::open_readonly(&db_path)?.compare_nifs(&unique_nifs)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;

    Ok(Json(res))
}

async fn rankings(
    State(state): State<AppState>,
    Query(q): Query<RankingsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let fonte_raw = q.fonte.as_deref().unwrap_or("bf");
    let source = RankingSource::parse(fonte_raw).ok_or_else(|| {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            format!(
                "Fonte inválida '{fonte_raw}'. Valores válidos: bf, base, base-mod, base-anuncios, prr, pt2030, pt2020, eu-fts, igf"
            ),
        )
    })?;
    let filter = RankingFilter {
        source,
        ano: q.ano,
        imposto: q.imposto,
        papel: q.papel,
        sede: q.sede,
        cae: q.cae,
        pme: q.pme,
        only_startup: q.startup.unwrap_or(false),
        limit: q.limit.unwrap_or(20).clamp(1, 200),
    };
    let db_path = state.db_path.clone();
    let res = tokio::task::spawn_blocking(move || {
        Database::open_readonly(&db_path)?.top_entities(&filter)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;

    Ok(Json(res))
}
