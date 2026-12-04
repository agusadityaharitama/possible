use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use possible_shared::{ApiError, CreateTransactionRequest, TransactionDto};

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/", post(create_transaction))
}

/// POST /api/v1/transactions
/// Endpoint utama kasir untuk submit transaksi (bisa langsung saat online,
/// atau batch sync saat kembali online setelah offline).
///
/// Idempotent berdasarkan `client_generated_id` — retry yang sama tidak akan duplikat.
/// TODO Fase 2:
/// 1. Validasi stock cukup (jika track_stock = true)
/// 2. Hitung ulang pajak di server (jangan percaya kalkulasi client)
/// 3. Insert transaction + transaction_items + transaction_payments dalam 1 DB transaction
/// 4. Insert stock_movements (movement_type = 'sale_out') dan update stock_levels
/// 5. Jika channel = online dan ada payment gateway, trigger webhook/callback flow
async fn create_transaction(
    State(_state): State<AppState>,
    Json(_req): Json<CreateTransactionRequest>,
) -> Result<Json<TransactionDto>, Json<ApiError>> {
    Err(Json(ApiError {
        code: "not_implemented".into(),
        message: "Create transaction belum diimplementasi — lihat TODO Fase 2".into(),
    }))
}
