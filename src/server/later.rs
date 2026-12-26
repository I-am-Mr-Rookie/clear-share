//! What other modules will provide. Each has its own small place so it can be connected alone.

use super::Fail;
use crate::model::Policy;
use crate::store::Record;
use axum::http::StatusCode;
use serde_json::{Value, json};

/// The week plan: empty until the planner is connected.
pub fn week_plan(_record: &Record) -> Value {
    json!({"checks": [], "calls": [], "not_worth_it": []})
}

/// The bank's rules with the accepted circulars applied: the printed rules until circulars are
/// connected. Accepting one must raise the record's version and read the desk again.
pub fn policy(_record: &Record) -> Policy {
    Policy::default()
}

fn not_yet(what: &str) -> Fail {
    Fail(StatusCode::NOT_IMPLEMENTED, format!("{what} is not ready in this version of the app."))
}

pub async fn preview_circular() -> Fail {
    not_yet("Reading a circular")
}

pub async fn accept_circular() -> Fail {
    not_yet("Applying a circular")
}

pub async fn start_call() -> Fail {
    not_yet("Calling a person")
}

pub async fn get_call() -> Fail {
    not_yet("Showing a call")
}

pub async fn reply_call() -> Fail {
    not_yet("Answering a call")
}
