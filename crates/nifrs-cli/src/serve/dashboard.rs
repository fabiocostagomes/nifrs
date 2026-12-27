//! Painel em loopback, fora da API pública, da cache e do CORS permissivo.
use axum::extract::{DefaultBodyLimit, Query, Request, State};
use axum::http::{Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use nifrs_core::error::{NifrsError, Result};
use nifrs_core::query::{Database, MAX_WATCH_CENTS, WatchFilter, WatchList, watch_path};
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

#[derive(Clone)]
struct Session {
    authorization: String,
    authority: String,
    db: PathBuf,
    editable: bool,
}

pub(super) fn router(db: &Path, addr: SocketAddr, editable: bool) -> std::io::Result<Router> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
    let token = hex::encode(bytes);
    let session = Session {
        authorization: format!("Bearer {token}"),
        authority: addr.to_string(),
        db: db.into(),
        editable,
    };
    let mut route = get(history);
    if editable {
        route = route.post(edit);
    }
    let mode = if editable { "edição" } else { "leitura" };
    eprintln!(
        "Painel privado de {mode} · não partilhes esta ligação · http://{addr}/ui#watch={token}"
    );
    Ok(Router::new()
        .route("/local/watch", route)
        .layer(DefaultBodyLimit::max(2048))
        .layer(middleware::from_fn_with_state(session.clone(), authorize))
        .with_state(session))
}

async fn authorize(State(session): State<Session>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    let origin = format!("http://{}", session.authority);
    let allowed = headers
        .get(header::AUTHORIZATION)
        .is_some_and(|v| v == session.authorization.as_str())
        && headers
            .get(header::HOST)
            .is_some_and(|v| v == session.authority.as_str())
        && headers
            .get(header::ORIGIN)
            .map_or(request.method() != Method::POST, |v| v == origin.as_str())
        && headers
            .get("sec-fetch-site")
            .is_none_or(|v| v == "same-origin");
    let mut response = if allowed {
        next.run(request).await
    } else {
        StatusCode::NOT_FOUND.into_response()
    };
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response.headers_mut().insert(
        "cross-origin-resource-policy",
        header::HeaderValue::from_static("same-origin"),
    );
    response
}

async fn run(work: impl FnOnce() -> Result<Value> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err(NifrsError::InvalidOrFilteredNif(_))) => StatusCode::BAD_REQUEST.into_response(),
        Ok(Err(NifrsError::EntityNotFound)) => StatusCode::NOT_FOUND.into_response(),
        _ => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn history(State(session): State<Session>, Query(filter): Query<WatchFilter>) -> Response {
    if !(1..=36500).contains(&filter.days.unwrap_or(7))
        || filter.min_cents.unwrap_or_default() > MAX_WATCH_CENTS
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    run(move || {
        let path = watch_path(&session.db);
        let list = if path.try_exists()? {
            WatchList::open_readonly(&path)?
        } else {
            WatchList::open(Path::new(":memory:"))?
        };
        let mut data = list.dashboard(&filter, 200)?;
        data["editable"] = json!(session.editable);
        Ok(data)
    })
    .await
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    Add { nif: String },
    Remove { nif: String, since: String },
    Threshold { nif: String, cents: u64 },
    Notifications { mode: String },
    Sync,
}

async fn edit(State(session): State<Session>, Json(action): Json<Edit>) -> Response {
    match &action {
        Edit::Notifications { mode } if !matches!(mode.as_str(), "on" | "off" | "weekly") => {
            return StatusCode::BAD_REQUEST.into_response();
        }
        Edit::Threshold { cents, .. } if *cents > MAX_WATCH_CENTS => {
            return StatusCode::BAD_REQUEST.into_response();
        }
        _ => {}
    }
    run(move || {
        let path = watch_path(&session.db);
        let mut list = if !path.try_exists()?
            && !matches!(action, Edit::Add { .. } | Edit::Notifications { .. })
        {
            WatchList::open(Path::new(":memory:"))?
        } else {
            WatchList::open(&path)?
        };
        let result = match action {
            Edit::Add { nif } => {
                json!({"added":list.add(&Database::open_readonly(&session.db)?,&nif)?})
            }
            Edit::Remove { nif, since } => {
                json!({"removed":list.remove_if_unchanged(&nif,&since)?})
            }
            Edit::Threshold { nif, cents } => json!({"saved":list.set_threshold(&nif,cents)?}),
            Edit::Notifications { mode } => {
                crate::watch::configure(&mut list, &session.db, &mode)?;
                json!({"mode":mode})
            }
            Edit::Sync => json!({"changes":crate::watch::sync(&mut list,&session.db)?}),
        };
        Ok(result)
    })
    .await
}
