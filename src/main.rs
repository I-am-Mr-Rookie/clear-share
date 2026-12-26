use clear_share::ai::Ai;
use clear_share::server::{App, MODEL, router};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let var = |name: &str, default: &str| std::env::var(name).unwrap_or_else(|_| default.into());
    let ai = Ai::new(&var("MODEL", MODEL), None);
    let app = App::open(var("DATA_DIR", "data/desks").into(), var("WEB_DIR", "web/dist").into(), ai)?;
    let address = format!("0.0.0.0:{}", var("PORT", "8080"));
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Clear Share on http://{address}");
    axum::serve(listener, router(app)).await
}
