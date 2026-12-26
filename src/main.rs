use clear_share::ai::Ai;
use clear_share::server::{AppState, router};
use clear_share::store::Store;
use std::process::Command;

const DEFAULT_MODEL: &str = "anthropic/claude-haiku-5.5";

#[tokio::main]
async fn main() {
    let data_dir = std::env::var("DATA_DIR").unwrap_or_else(|_| "data/desks".into());
    let store = Store::new(&data_dir).expect("initialize DATA_DIR");

    let model = std::env::var("AI_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.into());
    let effort = std::env::var("AI_EFFORT").ok();
    let ai = Ai::new(&model, effort);

    let commit = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "dev".into());

    let web_dir = std::env::var("WEB_DIR").unwrap_or_else(|_| "web/dist".into());
    let state = AppState::new(store, ai, commit, web_dir);
    let app = router(state);

    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".into());
    let addr = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("bind HTTP listener");
    println!("clear-share listening on http://{addr}");
    axum::serve(listener, app).await.expect("serve HTTP");
}
