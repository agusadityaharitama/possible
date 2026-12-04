//! Transfer stock antar outlet dalam perusahaan yang sama. Alur: pending ->
//! in_transit -> completed. Stock dikurangi dari outlet asal SAAT status jadi
//! 'in_transit' (barang sudah fisik meninggalkan outlet asal), dan baru
//! ditambahkan ke outlet tujuan SAAT 'completed' (barang sudah fisik diterima).
//!
//! Pemisahan dua tahap ini penting: antara in_transit dan completed, barang
//! secara fisik "di jalan" — tidak tercatat sebagai stock di outlet mana pun,
//! merefleksikan kondisi nyata (tidak bisa dijual oleh outlet asal maupun tujuan
//! selama masih di perjalanan).

use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct StockTransferRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub from_outlet_id: Uuid,
    pub to_outlet_id: Uuid,
    pub status: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct StockTransferWithOutletNames {
    pub id: Uuid,
    pub from_outlet_id: Uuid,
    pub from_outlet_name: String,
    pub to_outlet_id: Uuid,
    pub to_outlet_name: String,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct StockTransferItemWithProductName {
    pub product_id: Uuid,
    pub product_name: String,
    pub variant_id: Option<Uuid>,
    pub quantity: Decimal,
}

pub struct StockTransferItemInput {
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub quantity: Decimal,
}

/// Buat transfer baru dalam status 'pending' — belum mempengaruhi stock sama sekali.
/// Validasi outlet asal != outlet tujuan dilakukan di layer API (butuh ApiError,
/// bukan sqlx::Error, supaya pesan ke user lebih jelas).
pub async fn create_stock_transfer(
    pool: &PgPool,
    company_id: Uuid,
    from_outlet_id: Uuid,
    to_outlet_id: Uuid,
    created_by: Uuid,
    items: &[StockTransferItemInput],
) -> Result<StockTransferRow, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let row = sqlx::query(
        r#"
        INSERT INTO stock_transfers (company_id, from_outlet_id, to_outlet_id, created_by)
        VALUES ($1, $2, $3, $4)
        RETURNING id, company_id, from_outlet_id, to_outlet_id, status
        "#,
    )
    .bind(company_id)
    .bind(from_outlet_id)
    .bind(to_outlet_id)
    .bind(created_by)
    .fetch_one(&mut *tx)
    .await?;

    let transfer_id: Uuid = row.get("id");

    for item in items {
        sqlx::query(
            r#"
            INSERT INTO stock_transfer_items (stock_transfer_id, product_id, variant_id, quantity)
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(transfer_id)
        .bind(item.product_id)
        .bind(item.variant_id)
        .bind(item.quantity)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(StockTransferRow {
        id: transfer_id,
        company_id,
        from_outlet_id,
        to_outlet_id,
        status: "pending".to_string(),
    })
}

/// Transisi 'pending' -> 'in_transit': KURANGI stock di outlet asal sekarang
/// (barang secara fisik berangkat). Validasi stock cukup dengan row lock,
/// sama seperti saat jual (mencegah oversell/overcommit saat ada transaksi
/// penjualan bersamaan di outlet asal untuk produk yang sama).
pub async fn dispatch_stock_transfer(
    pool: &PgPool,
    company_id: Uuid,
    transfer_id: Uuid,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;

    let transfer = sqlx::query(
        r#"SELECT from_outlet_id, status FROM stock_transfers WHERE id = $1 AND company_id = $2 FOR UPDATE"#,
    )
    .bind(transfer_id)
    .bind(company_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(sqlx::Error::RowNotFound)?;

    let status: String = transfer.get("status");
    if status != "pending" {
        tx.rollback().await?;
        return Err(sqlx::Error::Protocol(format!(
            "Transfer dalam status '{status}', hanya bisa dikirim dari status 'pending'"
        )));
    }

    let from_outlet_id: Uuid = transfer.get("from_outlet_id");

    let items = sqlx::query(
        r#"SELECT product_id, variant_id, quantity FROM stock_transfer_items WHERE stock_transfer_id = $1"#,
    )
    .bind(transfer_id)
    .fetch_all(&mut *tx)
    .await?;

    for item in &items {
        let product_id: Uuid = item.get("product_id");
        let variant_id: Option<Uuid> = item.get("variant_id");
        let quantity: Decimal = item.get("quantity");

        let stock_row = sqlx::query(
            r#"
            SELECT quantity FROM stock_levels
            WHERE outlet_id = $1 AND product_id = $2 AND variant_id IS NOT DISTINCT FROM $3
            FOR UPDATE
            "#,
        )
        .bind(from_outlet_id)
        .bind(product_id)
        .bind(variant_id)
        .fetch_optional(&mut *tx)
        .await?;

        let available: Decimal = stock_row.map(|r| r.get("quantity")).unwrap_or(Decimal::ZERO);
        if available < quantity {
            tx.rollback().await?;
            return Err(sqlx::Error::Protocol(format!(
                "Stock tidak cukup di outlet asal untuk produk {product_id}: tersedia {available}, dibutuhkan {quantity}"
            )));
        }

        sqlx::query(
            r#"
            UPDATE stock_levels SET quantity = quantity - $1, updated_at = now()
            WHERE outlet_id = $2 AND product_id = $3 AND variant_id IS NOT DISTINCT FROM $4
            "#,
        )
        .bind(quantity)
        .bind(from_outlet_id)
        .bind(product_id)
        .bind(variant_id)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO stock_movements (
                company_id, outlet_id, product_id, variant_id, movement_type,
                quantity, reference_id, reference_type
            )
            VALUES ($1, $2, $3, $4, 'transfer_out', $5, $6, 'stock_transfer')
            "#,
        )
        .bind(company_id)
        .bind(from_outlet_id)
        .bind(product_id)
        .bind(variant_id)
        .bind(-quantity) // negatif — stock keluar dari outlet asal
        .bind(transfer_id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(r#"UPDATE stock_transfers SET status = 'in_transit' WHERE id = $1"#)
        .bind(transfer_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(())
}

/// Transisi 'in_transit' -> 'completed': TAMBAH stock di outlet tujuan
/// (barang secara fisik diterima). Tidak ada validasi stock di sini karena
/// menambah stock tidak pernah bisa "kurang".
pub async fn complete_stock_transfer(
    pool: &PgPool,
    company_id: Uuid,
    transfer_id: Uuid,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;

    let transfer = sqlx::query(
        r#"SELECT to_outlet_id, status FROM stock_transfers WHERE id = $1 AND company_id = $2 FOR UPDATE"#,
    )
    .bind(transfer_id)
    .bind(company_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(sqlx::Error::RowNotFound)?;

    let status: String = transfer.get("status");
    if status != "in_transit" {
        tx.rollback().await?;
        return Err(sqlx::Error::Protocol(format!(
            "Transfer dalam status '{status}', hanya bisa diselesaikan dari status 'in_transit'"
        )));
    }

    let to_outlet_id: Uuid = transfer.get("to_outlet_id");

    let items = sqlx::query(
        r#"SELECT product_id, variant_id, quantity FROM stock_transfer_items WHERE stock_transfer_id = $1"#,
    )
    .bind(transfer_id)
    .fetch_all(&mut *tx)
    .await?;

    for item in &items {
        let product_id: Uuid = item.get("product_id");
        let variant_id: Option<Uuid> = item.get("variant_id");
        let quantity: Decimal = item.get("quantity");

        sqlx::query(
            r#"
            INSERT INTO stock_levels (outlet_id, product_id, variant_id, quantity)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (outlet_id, product_id, variant_id) DO UPDATE SET
                quantity = stock_levels.quantity + $4, updated_at = now()
            "#,
        )
        .bind(to_outlet_id)
        .bind(product_id)
        .bind(variant_id)
        .bind(quantity)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO stock_movements (
                company_id, outlet_id, product_id, variant_id, movement_type,
                quantity, reference_id, reference_type
            )
            VALUES ($1, $2, $3, $4, 'transfer_in', $5, $6, 'stock_transfer')
            "#,
        )
        .bind(company_id)
        .bind(to_outlet_id)
        .bind(product_id)
        .bind(variant_id)
        .bind(quantity) // positif — stock masuk ke outlet tujuan
        .bind(transfer_id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(r#"UPDATE stock_transfers SET status = 'completed', completed_at = now() WHERE id = $1"#)
        .bind(transfer_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(())
}

/// Batalkan transfer — HANYA boleh dari status 'pending' (belum ada stock yang
/// berpindah sama sekali). Kalau sudah 'in_transit', harus di-complete dulu baru
/// bisa dipikirkan retur terpisah — TIDAK ada "cancel di tengah jalan" supaya
/// tidak ada state ambigu soal barang fisik ada di mana.
pub async fn cancel_stock_transfer(
    pool: &PgPool,
    company_id: Uuid,
    transfer_id: Uuid,
) -> Result<(), sqlx::Error> {
    let result = sqlx::query(
        r#"UPDATE stock_transfers SET status = 'cancelled' WHERE id = $1 AND company_id = $2 AND status = 'pending'"#,
    )
    .bind(transfer_id)
    .bind(company_id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(sqlx::Error::Protocol(
            "Transfer hanya bisa dibatalkan dari status 'pending'".to_string(),
        ));
    }

    Ok(())
}

/// List semua transfer milik company, join nama outlet supaya UI tidak perlu
/// request terpisah untuk resolve outlet_id -> nama. Diurutkan terbaru dulu.
pub async fn list_stock_transfers(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<StockTransferWithOutletNames>, sqlx::Error> {
    sqlx::query_as::<_, StockTransferWithOutletNames>(
        r#"
        SELECT
            st.id, st.from_outlet_id, fo.name AS from_outlet_name,
            st.to_outlet_id, to_.name AS to_outlet_name,
            st.status, st.created_at
        FROM stock_transfers st
        JOIN outlets fo ON fo.id = st.from_outlet_id
        JOIN outlets to_ ON to_.id = st.to_outlet_id
        WHERE st.company_id = $1
        ORDER BY st.created_at DESC
        "#,
    )
    .bind(company_id)
    .fetch_all(pool)
    .await
}

pub async fn list_stock_transfer_items(
    pool: &PgPool,
    company_id: Uuid,
    stock_transfer_id: Uuid,
) -> Result<Vec<StockTransferItemWithProductName>, sqlx::Error> {
    // stock_transfer_items tidak punya company_id — filter tenant lewat
    // header stock_transfers.
    sqlx::query_as::<_, StockTransferItemWithProductName>(
        r#"
        SELECT sti.product_id, p.name AS product_name, sti.variant_id, sti.quantity
        FROM stock_transfer_items sti
        JOIN stock_transfers st ON st.id = sti.stock_transfer_id
        JOIN products p ON p.id = sti.product_id
        WHERE sti.stock_transfer_id = $1 AND st.company_id = $2
        "#,
    )
    .bind(stock_transfer_id)
    .bind(company_id)
    .fetch_all(pool)
    .await
}
