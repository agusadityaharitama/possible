pub mod auth;
pub mod audit_logs;
pub mod categories;
pub mod cashier_shifts;
pub mod dashboard;
pub mod onboarding;
pub mod outlets;
pub mod payments;
pub mod products;
pub mod public;
pub mod stock;
pub mod tax_reports;
pub mod transactions;

use axum::middleware;
use axum::Router;

use crate::middleware::{api_key_auth, rate_limit, resolve_tenant};
use crate::state::AppState;

/// Rakit seluruh router aplikasi. Menerima `state` secara eksplisit (bukan lewat
/// `with_state` belakangan) karena middleware butuh `AppState` yang sama saat
/// dipasang dengan `from_fn_with_state` — tidak bisa ditunda.
pub fn router(state: AppState) -> Router {
    let auth_onboarding_routes = Router::new()
        .nest("/api/v1/auth", auth::router())
        .nest("/api/v1/onboarding", onboarding::router())
        .nest("/api/v1/payments/webhooks", payments::webhook_router())
        .route("/health", axum::routing::get(health));

    // Public API — rute PARTNER EKSTERNAL (bukan user Quick), lapis middleware
    // urutan PENTING: api_key_auth dulu (resolve ApiKeyContext dari X-API-Key),
    // BARU rate_limit (butuh ApiKeyContext sudah ada di request extensions
    // untuk tahu api_key_id mana yang mau di-rate-limit). Axum middleware
    // dieksekusi urutan terluar->terdalam saat request masuk, jadi .layer()
    // yang dipasang TERAKHIR di sini yang jalan PERTAMA.
    let public_api_routes = public::router()
        .route_layer(middleware::from_fn_with_state(state.clone(), rate_limit))
        .route_layer(middleware::from_fn_with_state(state.clone(), api_key_auth));

    let protected_routes = Router::new()
        .nest("/api/v1/audit-logs", audit_logs::router())
        .nest("/api/v1/categories", categories::router())
        .nest("/api/v1/cashier-shifts", cashier_shifts::router())
        .nest("/api/v1/dashboard", dashboard::router())
        .nest("/api/v1/payments", payments::router())
        .nest("/api/v1/outlets", outlets::router())
        .nest("/api/v1/products", products::router())
        .nest("/api/v1/stock", stock::router())
        .nest("/api/v1/tax-reports", tax_reports::router())
        .nest("/api/v1/transactions", transactions::router())
        .route_layer(middleware::from_fn_with_state(state.clone(), resolve_tenant));

    Router::new()
        .merge(auth_onboarding_routes)
        .nest("/api/public/v1", public_api_routes)
        .merge(protected_routes)
        .with_state(state)
}

async fn health() -> &'static str {
    "ok"
}
