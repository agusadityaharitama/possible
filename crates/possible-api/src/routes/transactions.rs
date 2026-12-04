use axum::extract::{Extension, Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use possible_shared::{
    ApiError, CreateTransactionRequest, ReceiptDto, ReceiptLineDto, ReceiptPaymentDto,
    TransactionChannel, TransactionDto, TransactionHistoryItemDto, TransactionStatus, VoidTransactionRequest,
};
use rust_decimal::Decimal;
use serde::Deserialize;
use uuid::Uuid;

use crate::middleware::TenantContext;
use crate::state::AppState;
use crate::transaction_service::{process_single_transaction, ProcessTransactionError};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_transaction_history).post(create_transaction))
        .route("/:id/receipt", get(get_receipt))
        .route("/:id/void", post(void_transaction))
}

fn to_err(code: &str, msg: impl Into<String>) -> Json<ApiError> {
    Json(ApiError {
        code: code.to_string(),
        message: msg.into(),
    })
}

fn process_err_to_api_err(e: ProcessTransactionError) -> Json<ApiError> {
    to_err(e.code(), e.to_string())
}

/// POST /api/v1/transactions
/// Endpoint utama kasir untuk submit transaksi (langsung saat online, atau batch
/// sync saat kembali online setelah offline). Idempotent lewat `client_generated_id`.
///
/// Logic inti (idempotency, validasi stock, kalkulasi pajak, insert atomic)
/// diekstrak ke `transaction_service::process_single_transaction` — dipakai
/// ULANG juga oleh Public API sync_transactions (routes/public.rs), supaya
/// kedua jalur (internal JWT & partner API key) punya perilaku identik,
/// tidak ada logic bisnis yang berduplikasi dan berisiko out-of-sync.
async fn create_transaction(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<CreateTransactionRequest>,
) -> Result<Json<TransactionDto>, Json<ApiError>> {
    let dto = process_single_transaction(&state.pool, ctx.company_id, ctx.user_id, &req)
        .await
        .map_err(process_err_to_api_err)?;

    Ok(Json(dto))
}

/// GET /api/v1/transactions/:id/receipt — data lengkap untuk cetak struk.
/// Dipanggil frontend segera setelah checkout berhasil (lihat pages/cart.rs).
async fn get_receipt(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<ReceiptDto>, Json<ApiError>> {
    let data = possible_db::repo::receipt::fetch_receipt_data(&state.pool, ctx.company_id, id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .ok_or_else(|| to_err("not_found", "Transaksi tidak ditemukan"))?;

    // Kembalian hanya bermakna untuk pembayaran tunai — kalau total payments
    // (biasanya cash yang dibayar customer, bisa lebih dari grand_total untuk
    // uang pas) lebih besar dari grand_total, selisihnya adalah kembalian.
    let total_paid: Decimal = data.payments.iter().map(|p| p.amount).sum();
    let change_amount = if total_paid > data.grand_total {
        Some(total_paid - data.grand_total)
    } else {
        None
    };

    Ok(Json(ReceiptDto {
        invoice_number: data.invoice_number,
        company_name: data.company_name,
        outlet_name: data.outlet_name,
        outlet_address: data.outlet_address,
        cashier_name: data.cashier_name,
        transaction_id: data.transaction_id,
        created_at: data.created_at,
        lines: data
            .lines
            .into_iter()
            .map(|l| ReceiptLineDto {
                product_name: l.product_name,
                quantity: l.quantity,
                unit_price: l.unit_price,
                discount_amount: l.discount_amount,
                line_total: l.line_total,
            })
            .collect(),
        subtotal: data.subtotal,
        discount_total: data.discount_total,
        tax_total: data.tax_total,
        grand_total: data.grand_total,
        payments: data
            .payments
            .into_iter()
            .map(|p| ReceiptPaymentDto {
                method_label: payment_method_label(&p.payment_method),
                amount: p.amount,
            })
            .collect(),
        change_amount,
        footer_note: Some("Terima kasih atas kunjungan Anda".to_string()),
    }))
}

#[derive(Debug, Deserialize)]
pub struct TransactionHistoryQuery {
    pub outlet_id: Uuid,
    #[serde(default = "default_history_limit")]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}

fn default_history_limit() -> i64 {
    50
}

/// GET /api/v1/transactions?outlet_id=...&limit=...&offset=... — riwayat
/// transaksi outlet, terbaru dulu. Dipakai halaman riwayat kasir untuk
/// cari transaksi yang perlu cetak ulang struk (terutama yang baru sync
/// dari offline queue — lihat flag `recently_synced`).
async fn list_transaction_history(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Query(params): Query<TransactionHistoryQuery>,
) -> Result<Json<Vec<TransactionHistoryItemDto>>, Json<ApiError>> {
    let rows = possible_db::repo::transactions::list_transactions_for_outlet(
        &state.pool,
        ctx.company_id,
        params.outlet_id,
        params.limit,
        params.offset,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    let now = chrono::Utc::now();
    Ok(Json(rows.into_iter().map(|r| {
        let recently_synced = r.synced_at.map(|s| now - s < chrono::Duration::hours(24)).unwrap_or(false);
        TransactionHistoryItemDto {
            id: r.id,
            invoice_number: r.invoice_number,
            status: parse_transaction_status(&r.status),
            grand_total: r.grand_total,
            channel: parse_transaction_channel(&r.channel),
            created_at_client: r.created_at_client,
            recently_synced,
        }
    }).collect()))
}

/// POST /api/v1/transactions/:id/void — HANYA owner/admin/supervisor.
/// Void adalah mutasi PALING sensitif di sistem ini: membatalkan pendapatan
/// yang sudah tercatat DAN mengembalikan stock yang sudah berkurang. Alasan
/// WAJIB diisi (bukan opsional) karena ini sering jadi titik investigasi
/// kecurangan — "siapa yang void transaksi ini dan kenapa" harus selalu
/// terjawab dari audit_logs, tidak boleh ada void tanpa alasan tercatat.
///
/// Semua dalam SATU DB transaction: lock status (cegah double-void), validasi
/// status masih 'completed', kembalikan stock per item (movement_type
/// 'return_in'), update status jadi 'void', catat audit log.
async fn void_transaction(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
    Json(req): Json<VoidTransactionRequest>,
) -> Result<Json<()>, Json<ApiError>> {
    if !ctx.can_manage_master_data() {
        return Err(to_err("forbidden", "Hanya owner/admin/supervisor yang boleh void transaksi"));
    }

    if req.reason.trim().is_empty() {
        return Err(to_err("validation_error", "Alasan void wajib diisi"));
    }

    let mut tx = state.pool.begin().await.map_err(|e| to_err("db_error", e.to_string()))?;

    let (status, outlet_id) = possible_db::repo::transactions::lock_transaction_for_void(&mut tx, ctx.company_id, id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .ok_or_else(|| to_err("not_found", "Transaksi tidak ditemukan"))?;

    if status != "completed" {
        return Err(to_err(
            "invalid_state",
            format!("Transaksi dalam status '{status}', hanya transaksi 'completed' yang bisa di-void"),
        ));
    }

    let items = possible_db::repo::transactions::list_items_for_void(&mut tx, id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    for item in &items {
        possible_db::repo::stock::record_return_in(
            &mut tx, ctx.company_id, outlet_id, item.product_id, item.variant_id, item.quantity, id, ctx.user_id,
        )
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;
    }

    possible_db::repo::transactions::mark_transaction_voided(&mut tx, id, ctx.user_id, &req.reason)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    // Audit log WAJIB berhasil (sama seperti stock_adjustment) — void adalah
    // mutasi paling sensitif, tidak boleh ada void yang "diam-diam" tanpa jejak.
    possible_db::repo::audit_logs::record_audit_log_tx(
        &mut tx,
        ctx.company_id,
        Some(ctx.user_id),
        "void_transaction",
        "transaction",
        Some(id),
        Some(serde_json::json!({ "status": "completed" })),
        Some(serde_json::json!({ "status": "void", "reason": req.reason })),
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    tx.commit().await.map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(()))
}

fn payment_method_label(method: &str) -> String {
    match method {
        "cash" => "Tunai",
        "qris" => "QRIS",
        "debit" => "Debit",
        "credit" => "Kredit",
        "ewallet_gopay" => "GoPay",
        "ewallet_ovo" => "OVO",
        "ewallet_dana" => "DANA",
        "ewallet_shopeepay" => "ShopeePay",
        "transfer" => "Transfer Bank",
        other => other,
    }
    .to_string()
}

fn parse_transaction_status(status: &str) -> TransactionStatus {
    match status {
        "void" => TransactionStatus::Void,
        "refunded" => TransactionStatus::Refunded,
        "pending" => TransactionStatus::Pending,
        _ => TransactionStatus::Completed,
    }
}

fn parse_transaction_channel(channel: &str) -> TransactionChannel {
    match channel {
        "online" => TransactionChannel::Online,
        _ => TransactionChannel::Offline,
    }
}
