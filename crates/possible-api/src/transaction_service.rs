//! Logic inti pemrosesan SATU transaksi — diekstrak dari routes/transactions.rs
//! supaya bisa dipakai ULANG oleh dua caller berbeda:
//! - routes/transactions.rs::create_transaction (internal, JWT user session)
//! - routes/public.rs::sync_transactions (Public API, API key partner eksternal)
//!
//! Menerima `company_id` + `cashier_id` secara generik (BUKAN TenantContext
//! langsung) karena ApiKeyContext (Public API) tidak punya field `user_id` user
//! biasa — partner eksternal sync transaksi ATAS NAMA perusahaan, bukan atas
//! nama satu kasir tertentu. Caller yang menentukan identitas mana yang dipakai.

use possible_core::pricing::validate_payment_total;
use possible_core::CoreError;
use possible_shared::{CreateTransactionRequest, TransactionDto, TransactionStatus};
use possible_tax::calculate_ppn_default;
use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug)]
pub enum ProcessTransactionError {
    Validation(String),
    InsufficientStock(String),
    PaymentMismatch(String),
    NotFound(String),
    DbError(String),
}

impl std::fmt::Display for ProcessTransactionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Validation(m) | Self::InsufficientStock(m) | Self::PaymentMismatch(m) | Self::NotFound(m) | Self::DbError(m) => {
                write!(f, "{m}")
            }
        }
    }
}

impl ProcessTransactionError {
    /// Kode error singkat — dipakai caller untuk map ke ApiError.code atau
    /// SyncItemStatus tanpa perlu string matching di dua tempat berbeda.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Validation(_) => "validation_error",
            Self::InsufficientStock(_) => "insufficient_stock",
            Self::PaymentMismatch(_) => "payment_mismatch",
            Self::NotFound(_) => "not_found",
            Self::DbError(_) => "db_error",
        }
    }
}

/// Proses SATU transaksi end-to-end: idempotency check, validasi stock,
/// hitung pajak server-side, insert transaction+items+payments, update stock.
/// SEMUA dalam satu DB transaction internal (dibuka & di-commit di sini),
/// supaya caller TIDAK perlu mengelola transaction boundary sendiri — penting
/// untuk sync_transactions yang memproses banyak transaksi berurutan dan
/// butuh SETIAP item independen (satu item gagal tidak boleh me-rollback
/// item lain yang sudah committed).
pub async fn process_single_transaction(
    pool: &PgPool,
    company_id: Uuid,
    cashier_id: Uuid,
    req: &CreateTransactionRequest,
) -> Result<TransactionDto, ProcessTransactionError> {
    // Idempotency check di luar transaction baru (read-only, cepat).
    if let Some(existing) = possible_db::repo::transactions::find_by_client_generated_id(
        pool,
        company_id,
        req.client_generated_id,
    )
    .await
    .map_err(|e| ProcessTransactionError::DbError(e.to_string()))?
    {
        return Ok(TransactionDto {
            id: existing.id,
            invoice_number: existing.invoice_number,
            status: parse_status(&existing.status),
            subtotal: existing.subtotal,
            discount_total: existing.discount_total,
            tax_total: existing.tax_total,
            grand_total: existing.grand_total,
            created_at_client: existing.created_at_client,
        });
    }

    if req.items.is_empty() {
        return Err(ProcessTransactionError::Validation("Transaksi harus punya minimal 1 item".into()));
    }
    if req.payments.is_empty() {
        return Err(ProcessTransactionError::Validation("Transaksi harus punya minimal 1 metode pembayaran".into()));
    }

    let total_paid: Decimal = req.payments.iter().map(|p| p.amount).sum();

    let mut tx = pool.begin().await.map_err(|e| ProcessTransactionError::DbError(e.to_string()))?;

    possible_db::set_tenant_context(&mut tx, company_id)
        .await
        .map_err(|e| ProcessTransactionError::DbError(e.to_string()))?;

    let mut subtotal_total = Decimal::ZERO;
    let mut discount_total = Decimal::ZERO;
    let mut tax_total = Decimal::ZERO;
    let mut line_calcs: Vec<(Uuid, Option<Uuid>, String, Decimal, Decimal, Decimal, Decimal, Decimal, bool)> = Vec::new();

    // Outlet dari request WAJIB milik company ini — kalau tidak, transaksi bisa
    // mengurangi stock & menaikkan counter invoice outlet milik company lain.
    let outlet_owned = possible_db::repo::tenant::outlet_belongs_to_company(&mut *tx, company_id, req.outlet_id)
        .await
        .map_err(|e| ProcessTransactionError::DbError(e.to_string()))?;
    if !outlet_owned {
        return Err(ProcessTransactionError::NotFound(format!("Outlet {} tidak ditemukan", req.outlet_id)));
    }

    // Produk dicek per item di find_product_for_sale (filter company_id);
    // varian dicek di sini sekaligus karena find_product_for_sale tidak
    // menyentuh product_variants.
    let variant_ids: Vec<Uuid> = req.items.iter().filter_map(|i| i.variant_id).collect();
    let variants_owned = possible_db::repo::tenant::products_belong_to_company(&mut tx, company_id, &[], &variant_ids)
        .await
        .map_err(|e| ProcessTransactionError::DbError(e.to_string()))?;
    if !variants_owned {
        return Err(ProcessTransactionError::NotFound("Satu atau lebih varian produk tidak ditemukan".into()));
    }

    for item in &req.items {
        let product = possible_db::repo::transactions::find_product_for_sale(&mut tx, company_id, item.product_id)
            .await
            .map_err(|e| ProcessTransactionError::DbError(e.to_string()))?
            .ok_or_else(|| ProcessTransactionError::NotFound(format!("Produk {} tidak ditemukan", item.product_id)))?;

        if product.track_stock {
            let stock = possible_db::repo::stock::lock_stock_level(&mut tx, req.outlet_id, item.product_id, item.variant_id)
                .await
                .map_err(|e| ProcessTransactionError::DbError(e.to_string()))?;

            let available = stock.map(|s| s.quantity).unwrap_or(Decimal::ZERO);
            if available < item.quantity {
                let err = CoreError::InsufficientStock { available, requested: item.quantity };
                return Err(ProcessTransactionError::InsufficientStock(err.to_string()));
            }
        }

        let line_subtotal = (item.unit_price * item.quantity) - item.discount_amount;
        let ppn = calculate_ppn_default(line_subtotal, product.tax_inclusive);
        let line_total = if product.tax_inclusive { line_subtotal } else { ppn.total_with_ppn };

        subtotal_total += line_subtotal;
        discount_total += item.discount_amount;
        tax_total += ppn.ppn_amount;

        line_calcs.push((
            item.product_id, item.variant_id, product.name, item.quantity,
            item.unit_price, item.discount_amount, ppn.ppn_amount, line_total, product.track_stock,
        ));
    }

    let grand_total = subtotal_total + tax_total;

    validate_payment_total(total_paid, grand_total)
        .map_err(|e| ProcessTransactionError::PaymentMismatch(e.to_string()))?;

    let sequence = possible_db::repo::invoice::next_invoice_sequence(&mut tx, req.outlet_id, req.created_at_client)
        .await
        .map_err(|e| ProcessTransactionError::DbError(e.to_string()))?;
    let invoice_number = possible_db::repo::invoice::format_invoice_number(req.outlet_id, req.created_at_client, sequence);

    let channel_str = match req.channel {
        possible_shared::TransactionChannel::Offline => "offline",
        possible_shared::TransactionChannel::Online => "online",
    };

    let transaction_row = possible_db::repo::transactions::insert_transaction_tx(
        &mut tx, req.client_generated_id, company_id, req.outlet_id, cashier_id,
        channel_str, &invoice_number, subtotal_total, discount_total, tax_total, grand_total, req.created_at_client,
    )
    .await
    .map_err(|e| ProcessTransactionError::DbError(e.to_string()))?;

    for (product_id, variant_id, name_snapshot, quantity, unit_price, item_discount, item_tax, line_total, track_stock) in line_calcs {
        possible_db::repo::transaction_items::insert_transaction_item(
            &mut tx, transaction_row.id, product_id, variant_id, &name_snapshot,
            quantity, unit_price, item_discount, item_tax, line_total,
        )
        .await
        .map_err(|e| ProcessTransactionError::DbError(e.to_string()))?;

        if track_stock {
            possible_db::repo::stock::record_sale_out(
                &mut tx, company_id, req.outlet_id, product_id, variant_id, quantity, transaction_row.id, cashier_id,
            )
            .await
            .map_err(|e| ProcessTransactionError::DbError(e.to_string()))?;
        }
    }

    for payment in &req.payments {
        let method_str = payment_method_to_str(payment.payment_method);
        possible_db::repo::transaction_items::insert_transaction_payment(
            &mut tx, transaction_row.id, method_str, payment.amount, payment.reference_number.as_deref(),
        )
        .await
        .map_err(|e| ProcessTransactionError::DbError(e.to_string()))?;
    }

    tx.commit().await.map_err(|e| ProcessTransactionError::DbError(e.to_string()))?;

    // Link payment_charges QRIS SETELAH commit — sama seperti alasan di
    // create_transaction asli: kegagalan link tidak boleh membatalkan
    // transaksi yang sudah sah, cukup di-log untuk ditinjau manual.
    for payment in &req.payments {
        if payment.payment_method == possible_shared::PaymentMethod::Qris {
            if let Some(charge_id_str) = &payment.reference_number {
                if let Ok(charge_id) = charge_id_str.parse::<Uuid>() {
                    if let Err(e) = possible_db::repo::payment_charges::link_charge_to_transaction(pool, company_id, charge_id, transaction_row.id).await {
                        tracing::warn!("Gagal link payment_charge {charge_id} ke transaction {}: {e}", transaction_row.id);
                    }
                }
            }
        }
    }

    Ok(TransactionDto {
        id: transaction_row.id,
        invoice_number: transaction_row.invoice_number,
        status: TransactionStatus::Completed,
        subtotal: transaction_row.subtotal,
        discount_total: transaction_row.discount_total,
        tax_total: transaction_row.tax_total,
        grand_total: transaction_row.grand_total,
        created_at_client: transaction_row.created_at_client,
    })
}

fn parse_status(status: &str) -> TransactionStatus {
    match status {
        "void" => TransactionStatus::Void,
        "refunded" => TransactionStatus::Refunded,
        "pending" => TransactionStatus::Pending,
        _ => TransactionStatus::Completed,
    }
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
