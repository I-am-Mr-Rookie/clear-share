//! Axum HTTP server router and shared application state.

pub mod desk;
pub mod later;
pub mod reading;
pub mod upload;

#[cfg(test)]
mod tests;

use crate::ai::Ai;
use crate::store::{Store, sanitize_rel_path};
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

pub type ApiError = (StatusCode, Json<Value>);

pub fn api_err(status: StatusCode, msg: impl Into<String>) -> ApiError {
    (status, Json(json!({"error": msg.into()})))
}

#[derive(Clone)]
pub struct AppState {
    pub store: Store,
    pub ai: Ai,
    pub commit: String,
    pub web_dir: PathBuf,
    locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
}

impl AppState {
    pub fn new(store: Store, ai: Ai, commit: String, web_dir: impl Into<PathBuf>) -> Self {
        Self {
            store,
            ai,
            commit,
            web_dir: web_dir.into(),
            locks: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn desk_lock(&self, id: &str) -> Arc<Mutex<()>> {
        let mut map = self.locks.lock().await;
        map.entry(id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/proof", get(get_proof))
        .route("/api/desks", post(desk::create_desk))
        .route("/api/desks/{id}", get(desk::get_desk))
        .route("/api/desks/{id}/reset", post(desk::reset_desk))
        .route("/api/desks/{id}/day", post(desk::set_day))
        .route("/api/desks/{id}/checks/{check_id}", post(desk::set_check_status))
        .route("/api/desks/{id}/papers", post(desk::add_paper))
        .route("/api/desks/{id}/papers/{doc_id}/retry", post(desk::retry_paper))
        .route("/api/desks/{id}/facts/{fact_id}", patch(desk::patch_fact))
        .route("/api/desks/{id}/fail-next", post(desk::fail_next))
        .route("/api/desks/{id}/decisions.json", get(desk::decisions_json))
        // R4 / R5 stub routes
        .route("/api/desks/{id}/circulars", post(later::preview_circular))
        .route(
            "/api/desks/{id}/circulars/{circular_id}/accept",
            post(later::accept_circular),
        )
        .route("/api/desks/{id}/calls", post(later::start_call))
        .route("/api/calls/{call_id}", get(later::get_call))
        .route("/api/calls/{call_id}/reply", post(later::reply_call))
        // Desk photos and static frontend
        .route("/photos/{id}/{*path}", get(serve_photo))
        .route("/", get(serve_index))
        .fallback(get(serve_static))
        .layer(DefaultBodyLimit::max(32 * 1024 * 1024))
        .with_state(state)
}

async fn health(State(state): State<AppState>) -> Json<Value> {
    Json(json!({"ok": true, "commit": state.commit}))
}

async fn get_proof() -> Json<Value> {
    if let Ok(bytes) = tokio::fs::read("data/proof.json").await {
        if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
            return Json(val);
        }
    }
    Json(json!({"ready": false, "cases": [], "note": "Proof benchmark has not been run yet"}))
}

async fn serve_photo(
    State(state): State<AppState>,
    Path((id, path)): Path<(String, String)>,
) -> Response {
    let Ok(clean) = sanitize_rel_path(&path) else {
        return api_err(StatusCode::BAD_REQUEST, "Invalid photo path").into_response();
    };
    let full = state.store.desk_dir(&id).join(&clean);
    serve_file(&full).await
}

async fn serve_index(State(state): State<AppState>) -> Response {
    serve_file(&state.web_dir.join("index.html")).await
}

async fn serve_static(State(state): State<AppState>, uri: axum::http::Uri) -> Response {
    let rel = uri.path().trim_start_matches('/');
    if rel.is_empty() {
        return serve_file(&state.web_dir.join("index.html")).await;
    }
    let Ok(clean) = sanitize_rel_path(rel) else {
        return api_err(StatusCode::BAD_REQUEST, "Invalid path").into_response();
    };
    let candidate = state.web_dir.join(&clean);
    if candidate.is_file() {
        serve_file(&candidate).await
    } else {
        serve_file(&state.web_dir.join("index.html")).await
    }
}

async fn serve_file(path: &std::path::Path) -> Response {
    match tokio::fs::read(path).await {
        Ok(bytes) => {
            let mime = match path.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
                Some("html") => "text/html; charset=utf-8",
                Some("js") => "application/javascript; charset=utf-8",
                Some("css") => "text/css; charset=utf-8",
                Some("json") => "application/json",
                Some("svg") => "image/svg+xml",
                Some("png") => "image/png",
                Some("webp") => "image/webp",
                Some("jpg") | Some("jpeg") => "image/jpeg",
                _ => "application/octet-stream",
            };
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime)
                .body(Body::from(bytes))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Err(_) => api_err(StatusCode::NOT_FOUND, "File not found").into_response(),
    }
}
