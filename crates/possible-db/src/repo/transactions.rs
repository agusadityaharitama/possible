use rust_decimal::Decimal;
use sqlx::{PgConnection, PgPool, Row};
use uuid::Uuid;

use crate::models::TransactionRow;

/// Insert transaksi baru DI DALAM sebuah DB transaction (`&mut PgConnection`),
/// supaya atomic dengan insert transaction_items/payments dan update stock yang
/// mengikutinya. Memanfaatkan UNIQUE (company_id, client_generated_id) di DB
/// untuk idempotency.
#[allow(clippy::too_many_arguments)]
pub async fn insert_transaction_tx(
    conn: &mut PgConnection,
    client_generated_id: Uuid,
    company_id: Uuid,
    outlet_id: Uuid,
    cashier_id: Uuid,
    channel: &str,
    invoice_number: &str,
    subtotal: Decimal,
    discount_total: Decimal,
    tax_total: Decimal,
    grand_total: Decimal,
    created_at_client: chrono::DateTime<chrono::Utc>,
) -> Result<TransactionRow, sqlx::Error> {
    sqlx::query_as::<_, TransactionRow>(
        r#"
        INSERT INTO transactions (
            client_generated_id, company_id, outlet_id, cashier_id, channel,
            invoice_number, subtotal, discount_total, tax_total, grand_total,
            created_at_client, synced_at
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, now())
        RETURNING id, client_generated_id, company_id, outlet_id, cashier_id,
                  channel, invoice_number, status, subtotal, discount_total,
                  tax_total, grand_total, created_at_client, synced_at
        "#,
    )
    .bind(client_generated_id)
    .bind(company_id)
    .bind(outlet_id)
    .bind(cashier_id)
    .bind(channel)
    .bind(invoice_number)
    .bind(subtotal)
    .bind(discount_total)
    .bind(tax_total)
    .bind(grand_total)
    .bind(created_at_client)
    .fetch_one(&mut *conn)
    .await
}

/// Varian non-transactional — dipertahankan untuk kasus sederhana yang tidak
/// butuh atomicity dengan insert lain (misal dari Public API batch sync yang
/// mengelola transaction scope-nya sendiri per item).
#[allow(clippy::too_many_arguments)]
pub async fn insert_transaction(
    pool: &PgPool,
    client_generated_id: Uuid,
    company_id: Uuid,
    outlet_id: Uuid,
    cashier_id: Uuid,
    channel: &str,
    invoice_number: &str,
    subtotal: Decimal,
    discount_total: Decimal,
    tax_total: Decimal,
    grand_total: Decimal,
    created_at_client: chrono::DateTime<chrono::Utc>,
) -> Result<TransactionRow, sqlx::Error> {
    let mut conn = pool.acquire().await?;
    insert_transaction_tx(
        &mut conn,
        client_generated_id,
        company_id,
        outlet_id,
        cashier_id,
        channel,
        invoice_number,
        subtotal,
        discount_total,
        tax_total,
        grand_total,
        created_at_client,
    )
    .await
}

pub async fn find_by_client_generated_id(
    pool: &PgPool,
    company_id: Uuid,
    client_generated_id: Uuid,
) -> Result<Option<TransactionRow>, sqlx::Error> {
    sqlx::query_as::<_, TransactionRow>(
        r#"
        SELECT id, client_generated_id, company_id, outlet_id, cashier_id,
               channel, invoice_number, status, subtotal, discount_total,
               tax_total, grand_total, created_at_client, synced_at
        FROM transactions
        WHERE company_id = $1 AND client_generated_id = $2
        "#,
    )
    .bind(company_id)
    .bind(client_generated_id)
    .fetch_optional(pool)
    .await
}

/// Data produk minimal yang dibutuhkan saat memproses item transaksi:
/// nama (untuk snapshot), harga, pengaturan pajak, dan apakah stock di-track.
#[derive(Debug, Clone)]
pub struct ProductForSale {
    pub name: String,
    pub sell_price: Decimal,
    pub tax_inclusive: bool,
    pub track_stock: bool,
}

pub async fn find_product_for_sale(
    conn: &mut PgConnection,
    company_id: Uuid,
    product_id: Uuid,
) -> Result<Option<ProductForSale>, sqlx::Error> {
    let row = sqlx::query(
        r#"SELECT name, sell_price, tax_inclusive, track_stock FROM products WHERE id = $1 AND company_id = $2 AND is_active = true"#,
    )
    .bind(product_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?;

    Ok(row.map(|r| ProductForSale {
        name: r.get("name"),
        sell_price: r.get("sell_price"),
        tax_inclusive: r.get("tax_inclusive"),
        track_stock: r.get("track_stock"),
    }))
}

/// List transaksi untuk satu outlet, terbaru dulu — dipakai halaman riwayat
/// transaksi kasir (cetak ulang struk). Pagination sederhana via limit/offset,
/// bukan cursor-based — cukup untuk riwayat harian yang dibuka kasir, tidak
/// didesain untuk scroll ribuan baris sekaligus.
///
/// Caller (routes/transactions.rs) yang menentukan highlight "baru sync" di
/// level DTO/response, membandingkan `synced_at` dengan waktu saat ini — tidak
/// ada parameter filter khusus di sini, fungsi ini selalu balas semua transaksi.
pub async fn list_transactions_for_outlet(
    pool: &PgPool,
    company_id: Uuid,
    outlet_id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<Vec<TransactionRow>, sqlx::Error> {
    sqlx::query_as::<_, TransactionRow>(
        r#"
        SELECT id, client_generated_id, company_id, outlet_id, cashier_id,
               channel, invoice_number, status, subtotal, discount_total,
               tax_total, grand_total, created_at_client, synced_at
        FROM transactions
        WHERE outlet_id = $1 AND company_id = $4
        ORDER BY created_at_client DESC
        LIMIT $2 OFFSET $3
        "#,
    )
    .bind(outlet_id)
    .bind(limit)
    .bind(offset)
    .bind(company_id)
    .fetch_all(pool)
    .await
}

#[derive(Debug, Clone)]
pub struct TransactionItemForVoid {
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub quantity: Decimal,
}

/// Ambil status transaksi + outlet_id dengan row lock (`FOR UPDATE`) — dipanggil
/// SEBELUM void, untuk mencegah dua request void bersamaan pada transaksi yang
/// sama memproses dua kali (misal admin double-klik tombol void).
/// Filter company_id di sini adalah GERBANG tenant untuk seluruh alur void:
/// list_items_for_void & mark_transaction_voided hanya dipanggil setelah ini
/// mengembalikan Some, di DB transaction yang sama.
pub async fn lock_transaction_for_void(
    conn: &mut PgConnection,
    company_id: Uuid,
    transaction_id: Uuid,
) -> Result<Option<(String, Uuid)>, sqlx::Error> {
    let row = sqlx::query(
        r#"SELECT status, outlet_id FROM transactions WHERE id = $1 AND company_id = $2 FOR UPDATE"#,
    )
    .bind(transaction_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?;

    Ok(row.map(|r| (r.get("status"), r.get("outlet_id"))))
}

pub async fn list_items_for_void(
    conn: &mut PgConnection,
    transaction_id: Uuid,
) -> Result<Vec<TransactionItemForVoid>, sqlx::Error> {
    let rows = sqlx::query(
        r#"SELECT product_id, variant_id, quantity FROM transaction_items WHERE transaction_id = $1"#,
    )
    .bind(transaction_id)
    .fetch_all(&mut *conn)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| TransactionItemForVoid {
            product_id: r.get("product_id"),
            variant_id: r.get("variant_id"),
            quantity: r.get("quantity"),
        })
        .collect())
}

/// Tandai transaksi sebagai void — HANYA dipanggil setelah lock + validasi
/// status masih 'completed' (tidak bisa void transaksi yang sudah void/refunded).
pub async fn mark_transaction_voided(
    conn: &mut PgConnection,
    transaction_id: Uuid,
    voided_by: Uuid,
    void_reason: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE transactions
        SET status = 'void', voided_by = $1, voided_at = now(), void_reason = $2
        WHERE id = $3
        "#,
    )
    .bind(voided_by)
    .bind(void_reason)
    .bind(transaction_id)
    .execute(&mut *conn)
    .await?;

    Ok(())
}
