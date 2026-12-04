pub mod auth;
pub mod products;
pub mod public;
pub mod transactions;

use axum::Router;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .nest("/api/v1/auth", auth::router())
        .nest("/api/v1/products", products::router())
        .nest("/api/v1/transactions", transactions::router())
        .nest("/api/public/v1", public::router())
        .route("/health", axum::routing::get(health))
}

async fn health() -> &'static str {
    "ok"
}
