use axum::extract::{Extension, Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use possible_core::{validate_payment_total, CoreError};
use possible_shared::{
    ApiError, CreateTransactionRequest, ReceiptDto, ReceiptLineDto, ReceiptPaymentDto,
    TransactionChannel, TransactionDto, TransactionHistoryItemDto, TransactionStatus,
};
use possible_tax::calculate_ppn_default;
use rust_decimal::Decimal;
use serde::Deserialize;
use uuid::Uuid;

use crate::middleware::TenantContext;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_transaction_history).post(create_transaction))
        .route("/:id/receipt", get(get_receipt))
}

fn to_err(code: &str, msg: impl Into<String>) -> Json<ApiError> {
    Json(ApiError {
        code: code.to_string(),
        message: msg.into(),
    })
}

/// POST /api/v1/transactions
/// Endpoint utama kasir untuk submit transaksi (langsung saat online, atau batch
/// sync saat kembali online setelah offline). Idempotent lewat `client_generated_id`.
///
/// Alur lengkap, semua dalam SATU DB transaction (atomic — semua berhasil atau
/// semua di-rollback):
/// 1. Cek idempotency — jika client_generated_id sudah ada, balas data yang ada
/// 2. Untuk tiap item: lock stock row (FOR UPDATE), validasi cukup jika track_stock
/// 3. Hitung pajak per item di SERVER dari possible-tax (tidak percaya client)
/// 4. Insert transaction (induk), lalu transaction_items, transaction_payments
/// 5. Update stock_levels + insert stock_movements untuk tiap item yang track_stock
/// validasi total payments == grand_total (lihat CoreError::PaymentMismatch).
async fn create_transaction(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<CreateTransactionRequest>,
) -> Result<Json<TransactionDto>, Json<ApiError>> {
    // 1. Idempotency check di luar transaction baru (read-only, cepat)
    if let Some(existing) = possible_db::repo::transactions::find_by_client_generated_id(
        &state.pool,
        ctx.company_id,
        req.client_generated_id,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?
    {
        return Ok(Json(TransactionDto {
            id: existing.id,
            invoice_number: existing.invoice_number,
            status: parse_transaction_status(&existing.status),
            subtotal: existing.subtotal,
            discount_total: existing.discount_total,
            tax_total: existing.tax_total,
            grand_total: existing.grand_total,
            created_at_client: existing.created_at_client,
        }));
    }

    if req.items.is_empty() {
        return Err(to_err("validation_error", "Transaksi harus punya minimal 1 item"));
    }

    if req.payments.is_empty() {
        return Err(to_err(
            "validation_error",
            "Transaksi harus punya minimal 1 metode pembayaran",
        ));
    }

    let total_paid: Decimal = req.payments.iter().map(|p| p.amount).sum();

    let mut tx = state
        .pool
        .begin()
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    // Set RLS context di koneksi ini juga, walau INSERT biasanya tidak kena RLS
    // SELECT policy — tetap konsisten dengan pola di seluruh codebase.
    possible_db::set_tenant_context(&mut tx, ctx.company_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    let mut subtotal_total = Decimal::ZERO;
    let mut discount_total = Decimal::ZERO;
    let mut tax_total = Decimal::ZERO;
    let mut line_calcs: Vec<(uuid::Uuid, Option<uuid::Uuid>, String, Decimal, Decimal, Decimal, Decimal, Decimal, bool)> =
        Vec::new();

    // 2 & 3. Validasi stock + hitung pajak, per item — SEBELUM insert apa pun,
    // supaya kalau ada 1 item gagal, belum ada efek samping yang perlu di-rollback manual
    // (meski tx.rollback otomatis menangani ini, lebih cepat gagal lebih awal).
    for item in &req.items {
        let product = possible_db::repo::transactions::find_product_for_sale(&mut tx, item.product_id)
            .await
            .map_err(|e| to_err("db_error", e.to_string()))?
            .ok_or_else(|| to_err("not_found", format!("Produk {} tidak ditemukan", item.product_id)))?;

        if product.track_stock {
            let stock = possible_db::repo::stock::lock_stock_level(
                &mut tx,
                req.outlet_id,
                item.product_id,
                item.variant_id,
            )
            .await
            .map_err(|e| to_err("db_error", e.to_string()))?;

            let available = stock.map(|s| s.quantity).unwrap_or(Decimal::ZERO);
            if available < item.quantity {
                let err = CoreError::InsufficientStock {
                    available,
                    requested: item.quantity,
                };
                return Err(to_err("insufficient_stock", err.to_string()));
            }
        }

        let line_subtotal = (item.unit_price * item.quantity) - item.discount_amount;
        let ppn = calculate_ppn_default(line_subtotal, product.tax_inclusive);
        let line_total = if product.tax_inclusive {
            line_subtotal // pajak sudah termasuk di harga
        } else {
            ppn.total_with_ppn
        };

        subtotal_total += line_subtotal;
        discount_total += item.discount_amount;
        tax_total += ppn.ppn_amount;

        line_calcs.push((
            item.product_id,
            item.variant_id,
            product.name,
            item.quantity,
            item.unit_price,
            item.discount_amount,
            ppn.ppn_amount,
            line_total,
            product.track_stock,
        ));
    }

    let grand_total = subtotal_total + tax_total;

    // Validasi total pembayaran SEBELUM insert apa pun — kalau tidak cocok,
    // transaction akan di-drop di sini dan Postgres otomatis rollback semua
    // lock & perubahan yang sudah terjadi (termasuk row lock stock di atas).
    validate_payment_total(total_paid, grand_total)
        .map_err(|e| to_err("payment_mismatch", e.to_string()))?;

    // Generate invoice_number human-readable dengan sequence atomic per outlet.
    let sequence =
        possible_db::repo::invoice::next_invoice_sequence(&mut tx, req.outlet_id, req.created_at_client)
            .await
            .map_err(|e| to_err("db_error", e.to_string()))?;
    let invoice_number =
        possible_db::repo::invoice::format_invoice_number(req.outlet_id, req.created_at_client, sequence);

    // 4. Insert transaction induk
    let channel_str = match req.channel {
        possible_shared::TransactionChannel::Offline => "offline",
        possible_shared::TransactionChannel::Online => "online",
    };

    let transaction_row = possible_db::repo::transactions::insert_transaction_tx(
        &mut tx,
        req.client_generated_id,
        ctx.company_id,
        req.outlet_id,
        ctx.user_id,
        channel_str,
        &invoice_number,
        subtotal_total,
        discount_total,
        tax_total,
        grand_total,
        req.created_at_client,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    // Insert transaction_items + update stock untuk tiap item
    for (product_id, variant_id, name_snapshot, quantity, unit_price, item_discount, item_tax, line_total, track_stock) in
        line_calcs
    {
        possible_db::repo::transaction_items::insert_transaction_item(
            &mut tx,
            transaction_row.id,
            product_id,
            variant_id,
            &name_snapshot,
            quantity,
            unit_price,
            item_discount,
            item_tax,
            line_total,
        )
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

        if track_stock {
            possible_db::repo::stock::record_sale_out(
                &mut tx,
                ctx.company_id,
                req.outlet_id,
                product_id,
                variant_id,
                quantity,
                transaction_row.id,
                ctx.user_id,
            )
            .await
            .map_err(|e| to_err("db_error", e.to_string()))?;
        }
    }

    // Insert payments
    for payment in &req.payments {
        let method_str = payment_method_to_str(payment.payment_method);
        possible_db::repo::transaction_items::insert_transaction_payment(
            &mut tx,
            transaction_row.id,
            method_str,
            payment.amount,
            payment.reference_number.as_deref(),
        )
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;
    }

    tx.commit()
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    // Jika ada payment QRIS dengan reference_number (= gateway_charge_id dari
    // payment_charges, lihat routes/payments.rs), tautkan charge itu ke
    // transaksi yang baru dibuat. Dilakukan SETELAH commit (bukan di dalam
    // transaction yang sama) karena ini bukan data krusial untuk konsistensi
    // transaksi inti — kegagalan link tidak boleh membatalkan transaksi yang
    // sudah sah, cukup di-log untuk ditinjau manual jika terjadi.
    for payment in &req.payments {
        if payment.payment_method == possible_shared::PaymentMethod::Qris {
            if let Some(charge_id_str) = &payment.reference_number {
                if let Ok(charge_id) = charge_id_str.parse::<uuid::Uuid>() {
                    if let Err(e) = possible_db::repo::payment_charges::link_charge_to_transaction(
                        &state.pool,
                        charge_id,
                        transaction_row.id,
                    )
                    .await
                    {
                        tracing::warn!("Gagal link payment_charge {charge_id} ke transaction {}: {e}", transaction_row.id);
                    }
                }
            }
        }
    }

    Ok(Json(TransactionDto {
        id: transaction_row.id,
        invoice_number: transaction_row.invoice_number,
        status: TransactionStatus::Completed,
        subtotal: transaction_row.subtotal,
        discount_total: transaction_row.discount_total,
        tax_total: transaction_row.tax_total,
        grand_total: transaction_row.grand_total,
        created_at_client: transaction_row.created_at_client,
    }))
}

/// GET /api/v1/transactions/:id/receipt — data lengkap untuk cetak struk.
/// Dipanggil frontend segera setelah checkout berhasil (lihat pages/cart.rs).
async fn get_receipt(
    State(state): State<AppState>,
    Extension(_ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<ReceiptDto>, Json<ApiError>> {
    let data = possible_db::repo::receipt::fetch_receipt_data(&state.pool, id)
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
    Extension(_ctx): Extension<TenantContext>,
    Query(params): Query<TransactionHistoryQuery>,
) -> Result<Json<Vec<TransactionHistoryItemDto>>, Json<ApiError>> {
    let rows = possible_db::repo::transactions::list_transactions_for_outlet(
        &state.pool,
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

fn payment_method_to_str(method: possible_shared::PaymentMethod) -> &'static str {
    use possible_shared::PaymentMethod;
    match method {
        PaymentMethod::Cash => "cash",
        PaymentMethod::Qris => "qris",
        PaymentMethod::Debit => "debit",
        PaymentMethod::Credit => "credit",
        PaymentMethod::EwalletGopay => "ewallet_gopay",
        PaymentMethod::EwalletOvo => "ewallet_ovo",
        PaymentMethod::EwalletDana => "ewallet_dana",
        PaymentMethod::EwalletShopeepay => "ewallet_shopeepay",
        PaymentMethod::Transfer => "transfer",
    }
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
