//! Operasi stock di luar jalur transaksi penjualan: adjustment manual,
//! purchase in langsung (tanpa PO formal), dan baca stock_levels/movements.
//! Operasi `sale_out` sudah ada di `stock.rs` (dipakai oleh create_transaction).

use rust_decimal::Decimal;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct StockLevelWithProduct {
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub product_name: String,
    pub quantity: Decimal,
    pub min_stock_alert: Option<Decimal>,
}

/// List stock_levels untuk satu outlet, join nama produk — dipakai untuk
/// halaman "stock saat ini" di admin dashboard.
pub async fn list_stock_for_outlet(
    pool: &PgPool,
    company_id: Uuid,
    outlet_id: Uuid,
) -> Result<Vec<StockLevelWithProduct>, sqlx::Error> {
    // stock_levels tidak punya company_id sendiri — filter tenant lewat
    // join ke outlets (sama seperti repo/dashboard.rs).
    sqlx::query_as::<_, StockLevelWithProduct>(
        r#"
        SELECT sl.product_id, sl.variant_id, p.name AS product_name,
               sl.quantity, sl.min_stock_alert
        FROM stock_levels sl
        JOIN outlets o ON o.id = sl.outlet_id
        JOIN products p ON p.id = sl.product_id
        WHERE sl.outlet_id = $1 AND o.company_id = $2
        ORDER BY p.name
        "#,
    )
    .bind(outlet_id)
    .bind(company_id)
    .fetch_all(pool)
    .await
}

/// Adjustment manual (misal: stock opname ketemu selisih, barang rusak/hilang).
/// `quantity_delta` BOLEH negatif (mengurangi) atau positif (menambah) — berbeda
/// dari `record_sale_out` yang selalu mengurangi.
///
/// WAJIB dipanggil di dalam DB transaction (terima `&mut PgConnection`) supaya
/// update stock_levels dan insert stock_movements atomic.
#[allow(clippy::too_many_arguments)]
pub async fn record_adjustment(
    conn: &mut PgConnection,
    company_id: Uuid,
    outlet_id: Uuid,
    product_id: Uuid,
    variant_id: Option<Uuid>,
    quantity_delta: Decimal,
    note: Option<&str>,
    created_by: Uuid,
) -> Result<(), sqlx::Error> {
    // UPSERT stock_levels — row mungkin belum ada jika produk baru belum pernah
    // tersentuh stock-nya di outlet ini.
    sqlx::query(
        r#"
        INSERT INTO stock_levels (outlet_id, product_id, variant_id, quantity)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (outlet_id, product_id, variant_id) DO UPDATE SET
            quantity = stock_levels.quantity + $4,
            updated_at = now()
        "#,
    )
    .bind(outlet_id)
    .bind(product_id)
    .bind(variant_id)
    .bind(quantity_delta)
    .execute(&mut *conn)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO stock_movements (
            company_id, outlet_id, product_id, variant_id, movement_type,
            quantity, reference_type, note, created_by
        )
        VALUES ($1, $2, $3, $4, 'adjustment', $5, 'manual', $6, $7)
        "#,
    )
    .bind(company_id)
    .bind(outlet_id)
    .bind(product_id)
    .bind(variant_id)
    .bind(quantity_delta)
    .bind(note)
    .bind(created_by)
    .execute(&mut *conn)
    .await?;

    Ok(())
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct StockMovementRow {
    pub id: Uuid,
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub movement_type: String,
    pub quantity: Decimal,
    pub note: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub async fn list_movements_for_outlet(
    pool: &PgPool,
    company_id: Uuid,
    outlet_id: Uuid,
    limit: i64,
) -> Result<Vec<StockMovementRow>, sqlx::Error> {
    sqlx::query_as::<_, StockMovementRow>(
        r#"
        SELECT id, product_id, variant_id, movement_type, quantity, note, created_at
        FROM stock_movements
        WHERE outlet_id = $1 AND company_id = $3
        ORDER BY created_at DESC
        LIMIT $2
        "#,
    )
    .bind(outlet_id)
    .bind(limit)
    .bind(company_id)
    .fetch_all(pool)
    .await
}
