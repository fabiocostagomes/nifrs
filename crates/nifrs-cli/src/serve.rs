use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};

const WEB_UI_HTML: &str = include_str!("../site/index.html");
const WEB_DEMO_JS: &str = include_str!("../site/demo-data.js");
const WEB_FAVICON_SVG: &str = include_str!("../site/favicon.svg");
use nifrs_core::error::NifrsError;
use nifrs_core::query::{Database, RankingFilter, RankingSource};
use serde::Deserialize;
use serde_json::json;
use tower_http::cors::CorsLayer;

#[derive(Clone)]
struct AppState {
    db_path: Arc<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct LookupQuery {
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct SearchQuery {
    q: Option<String>,
    limit: Option<usize>,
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
    };

    Router::new()
        .route("/", get(index))
        .route("/ui", get(web_ui))
        .route("/demo-data.js", get(web_demo_js))
        .route("/favicon.svg", get(web_favicon))
        .route("/health", get(health))
        .route("/api/v1/status", get(status))
        .route("/api/v1/entities/{nif}", get(lookup_entity))
        .route("/api/v1/search", get(search_entities))
        .route("/api/v1/rankings", get(rankings))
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
        eprintln!("  GET http://{addr}/api/v1/search?q={{termo}}&limit=20");
        eprintln!("  GET http://{addr}/api/v1/rankings?fonte=bf&ano=2025&limit=20");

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
            "/api/v1/search?q={termo}&limit=20",
            "/api/v1/rankings?fonte=bf&ano=2025&limit=20"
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

async fn search_entities(
    State(state): State<AppState>,
    Query(q): Query<SearchQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let query = q.q.unwrap_or_default();
    if query.trim().is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Parâmetro obrigatório em falta ou vazio: 'q'",
        ));
    }
    let limit = q.limit.unwrap_or(20).clamp(1, 100);
    let db_path = state.db_path.clone();

    let hits = tokio::task::spawn_blocking(move || {
        Database::open_readonly(&db_path)?.search_entities(&query, limit)
    })
    .await
    .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;

    Ok(Json(hits))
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
                "Fonte inválida '{fonte_raw}'. Valores válidos: bf, base, base-mod, prr, pt2030, pt2020, igf"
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
