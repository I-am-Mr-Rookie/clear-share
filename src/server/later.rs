//! Stub handlers for endpoints owned by R4 (calls) and R5 (circulars) until R7 integration.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

fn not_implemented(feature: &str) -> Response {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(json!({"error": format!("{feature} is not enabled on this server yet")})),
    )
        .into_response()
}

pub async fn preview_circular() -> Response {
    not_implemented("Circular preview")
}

pub async fn accept_circular() -> Response {
    not_implemented("Circular acceptance")
}

pub async fn start_call() -> Response {
    not_implemented("Phone calls")
}

pub async fn get_call() -> Response {
    not_implemented("Phone calls")
}

pub async fn reply_call() -> Response {
    not_implemented("Phone calls")
}
