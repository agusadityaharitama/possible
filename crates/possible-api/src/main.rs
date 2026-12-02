mod auth;
mod middleware;
mod routes;
mod state;

use std::net::SocketAddr;
use std::sync::Arc;

use possible_payment::xendit::XenditGateway;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://localhost/possible_db".to_string());

    let pool = possible_db::create_pool(&database_url).await?;

    let xendit_api_key =
        std::env::var("XENDIT_API_KEY").unwrap_or_else(|_| "dev-xendit-key-change-me".to_string());
    let xendit_webhook_token = std::env::var("XENDIT_WEBHOOK_TOKEN")
        .unwrap_or_else(|_| "dev-webhook-token-change-me".to_string());
    let payment_gateway = Arc::new(XenditGateway::new(xendit_api_key, xendit_webhook_token));

    let state = AppState::new(pool, payment_gateway);

    let app = routes::router(state)
        .layer(CorsLayer::permissive()) // TODO: ganti dengan whitelist origin di production
        .layer(TraceLayer::new_for_http());

    let addr: SocketAddr = std::env::var("BIND_ADDR")
        .unwrap_or_else(|_| "0.0.0.0:3000".to_string())
        .parse()?;

    tracing::info!("POSsible API listening on {addr}");

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
