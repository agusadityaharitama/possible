//! Public API (fitur #5) — khusus untuk integrasi pihak ketiga.
//! Autentikasi via API key (header `X-API-Key`), BUKAN JWT user session.
//! Semua endpoint di sini WAJIB lewat middleware `api_key_auth` (lihat
//! `crate::middleware::api_key_auth`) yang resolve company_id + scopes dari key.
//! Middleware `api_key_auth` + `rate_limit` dipasang di routes/mod.rs sebagai
//! route_layer di sekitar public::router() — TIDAK di sini, supaya file ini
//! fokus ke definisi endpoint saja.

use crate::error::AppError;
use axum::extract::{Extension, Json, Path, Query, State};
use axum::routing::{delete, get, post};
use axum::Router;
use chrono::{DateTime, Utc};
use possible_shared::{
    ApiError, StockMovementDto, StockSyncResponse, SyncItemStatus, SyncTransactionResult,
    SyncTransactionsRequest, SyncTransactionsResponse, WebhookDto, WebhookRegistrationRequest,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::middleware::{require_scope, rate_limiter::MAX_SYNC_BATCH_SIZE, ApiKeyContext};
use crate::state::AppState;
use crate::transaction_service::{process_single_transaction, ProcessTransactionError};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/transactions/sync", post(sync_transactions))
        .route("/stock", get(get_stock_sync))
        .route("/webhooks", get(list_webhooks).post(register_webhook))
        .route("/webhooks/:id", delete(delete_webhook))
}

fn to_err(code: &str, msg: impl Into<String>) -> AppError {
    AppError(ApiError {
        code: code.to_string(),
        message: msg.into(),
    })
}

/// POST /api/public/v1/transactions/sync
/// Scope dibutuhkan: `transactions:write`. Batch, maks 500 transaksi per request.
/// Per-item result (bukan all-or-nothing) — partner butuh tahu transaksi mana yang
/// gagal tanpa retry seluruh batch. Setiap item idempotent lewat `client_generated_id`,
/// dan diproses lewat `process_single_transaction` yang SAMA dipakai endpoint
/// internal — jadi validasi stock, kalkulasi pajak server-side, dan atomicity
/// per-item semuanya identik perilakunya dengan transaksi dari kasir langsung.
///
/// cashier_id: Public API tidak punya identitas user biasa (hanya API key atas
/// nama perusahaan) — dipakai user OWNER perusahaan sebagai representatif
/// (lihat catatan keterbatasan di repo::users::find_owner_by_company).
async fn sync_transactions(
    State(state): State<AppState>,
    Extension(ctx): Extension<ApiKeyContext>,
    Json(req): Json<SyncTransactionsRequest>,
) -> Result<Json<SyncTransactionsResponse>, AppError> {
    require_scope(&ctx, "transactions:write").map_err(|status| {
        AppError(ApiError {
            code: "forbidden".into(),
            message: format!("API key tidak punya scope transactions:write (status {status})"),
        })
    })?;

    if req.transactions.len() > MAX_SYNC_BATCH_SIZE {
        return Err(to_err(
            "validation_error",
            format!("Maksimal {MAX_SYNC_BATCH_SIZE} transaksi per request, diterima {}", req.transactions.len()),
        ));
    }

    let owner = possible_db::repo::users::find_owner_by_company(&state.pool, ctx.company_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .ok_or_else(|| to_err("config_error", "Perusahaan ini belum punya user owner aktif untuk mewakili sync"))?;

    let mut results = Vec::with_capacity(req.transactions.len());

    // Loop sekuensial (BUKAN paralel) dengan sengaja — tiap item punya DB
    // transaction sendiri (dibuka di dalam process_single_transaction), jadi
    // satu item gagal TIDAK mempengaruhi item lain yang sudah berhasil commit
    // sebelumnya. Paralel akan lebih cepat tapi menambah risiko row-lock
    // contention antar item batch yang sama (misal 2 item sama-sama kurangi
    // stock produk yang sama) — sekuensial lebih aman untuk batch ini.
    for transaction_req in &req.transactions {
        let client_generated_id = transaction_req.client_generated_id;

        match process_single_transaction(&state.pool, ctx.company_id, owner.id, transaction_req).await {
            Ok(dto) => results.push(SyncTransactionResult {
                client_generated_id,
                status: SyncItemStatus::Created,
                transaction_id: Some(dto.id),
                error: None,
            }),
            Err(ProcessTransactionError::DbError(msg)) if is_unique_violation(&msg) => {
                // Idempotency check di process_single_transaction seharusnya
                // sudah menangkap ini lebih awal (lewat find_by_client_generated_id),
                // tapi constraint DB tetap jadi pengaman kedua untuk race condition
                // (dua request sync bersamaan dengan client_generated_id yang sama).
                results.push(SyncTransactionResult {
                    client_generated_id,
                    status: SyncItemStatus::Duplicate,
                    transaction_id: None,
                    error: None,
                });
            }
            Err(e) => results.push(SyncTransactionResult {
                client_generated_id,
                status: SyncItemStatus::Error,
                transaction_id: None,
                error: Some(e.to_string()),
            }),
        }
    }

    Ok(Json(SyncTransactionsResponse { results }))
}

/// Deteksi sederhana untuk unique constraint violation Postgres (SQLSTATE 23505)
/// dari pesan error string — bukan parsing yang robust, tapi cukup untuk kasus
/// (company_id, client_generated_id) yang satu-satunya unique constraint
/// relevan di jalur ini.
fn is_unique_violation(error_message: &str) -> bool {
    error_message.contains("23505") || error_message.to_lowercase().contains("duplicate key")
}

#[derive(Debug, Deserialize)]
pub struct StockSyncQuery {
    pub outlet_id: Option<Uuid>,
    pub updated_since: Option<DateTime<Utc>>,
}

/// GET /api/public/v1/stock?outlet_id=...&updated_since=...
/// Scope dibutuhkan: `stock:read`. Delta-based (stock_movements sejak timestamp),
/// bukan full dump — partner polling berkala untuk sync stock terkini.
/// `next_cursor` = timestamp movement terakhir yang dibalas — partner simpan ini
/// dan kirim sebagai `updated_since` di polling berikutnya, supaya tidak pernah
/// ambil data yang sama dua kali (kecuali ada movement baru persis di detik yang sama).
async fn get_stock_sync(
    State(state): State<AppState>,
    Extension(ctx): Extension<ApiKeyContext>,
    Query(params): Query<StockSyncQuery>,
) -> Result<Json<StockSyncResponse>, AppError> {
    require_scope(&ctx, "stock:read").map_err(|status| {
        AppError(ApiError {
            code: "forbidden".into(),
            message: format!("API key tidak punya scope stock:read (status {status})"),
        })
    })?;

    // Default updated_since = awal epoch jika tidak diberikan, supaya partner
    // yang baru pertama kali sync (belum punya cursor) tetap dapat semua movement.
    let updated_since = params.updated_since.unwrap_or_else(|| DateTime::<Utc>::MIN_UTC);

    let movements = possible_db::repo::stock_sync::list_movements_since(
        &state.pool,
        ctx.company_id,
        params.outlet_id,
        updated_since,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    // next_cursor = created_at movement TERAKHIR dalam hasil ini, atau tetap
    // updated_since kalau tidak ada movement baru sama sekali (partner polling
    // kosong berkali-kali tidak perlu cursor-nya "mundur").
    let next_cursor = movements.last().map(|m| m.created_at).unwrap_or(updated_since);

    Ok(Json(StockSyncResponse {
        movements: movements
            .into_iter()
            .map(|m| StockMovementDto {
                product_id: m.product_id,
                outlet_id: m.outlet_id,
                movement_type: m.movement_type,
                quantity: m.quantity,
                created_at: m.created_at,
            })
            .collect(),
        next_cursor,
    }))
}

/// GET /api/public/v1/webhooks — scope: webhooks:manage
async fn list_webhooks(State(_state): State<AppState>) -> Json<Vec<WebhookDto>> {
    Json(vec![])
}

/// POST /api/public/v1/webhooks — scope: webhooks:manage
/// TODO: validasi URL (harus https di production), simpan event_types,
/// generate+kembalikan signing secret SEKALI saja (tidak bisa dilihat lagi setelah ini).
/// Belum diimplementasikan di sesi ini — fokus sync_transactions & get_stock_sync.
async fn register_webhook(
    State(_state): State<AppState>,
    Json(_req): Json<WebhookRegistrationRequest>,
) -> Result<Json<WebhookDto>, AppError> {
    Err(AppError(ApiError {
        code: "not_implemented".into(),
        message: "Registrasi webhook belum diimplementasi".into(),
    }))
}

/// DELETE /api/public/v1/webhooks/:id — scope: webhooks:manage
async fn delete_webhook(
    State(_state): State<AppState>,
    Path(_id): Path<Uuid>,
) -> Result<Json<()>, AppError> {
    Err(AppError(ApiError {
        code: "not_implemented".into(),
        message: "Hapus webhook belum diimplementasi".into(),
    }))
}
