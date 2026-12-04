//! Public API (fitur #5) — khusus untuk integrasi pihak ketiga.
//! Autentikasi via API key (header `X-API-Key`), BUKAN JWT user session.
//! TODO Fase 4: middleware khusus untuk validasi API key + rate limiting per tenant.

use axum::routing::{get, post};
use axum::Router;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/sync/transactions", post(sync_transactions))
        .route("/sync/stock", get(sync_stock))
}

/// POST /api/public/v1/sync/transactions
/// Sync batch transaksi dari sistem eksternal (atau mobile app custom pelanggan).
async fn sync_transactions() -> &'static str {
    "not_implemented"
}

/// GET /api/public/v1/sync/stock
/// Ambil snapshot/delta stock terkini untuk sinkronisasi ke sistem eksternal.
async fn sync_stock() -> &'static str {
    "not_implemented"
}
