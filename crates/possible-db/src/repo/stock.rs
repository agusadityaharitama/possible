//! Operasi stock di dalam DB transaction — WAJIB dipanggil dengan row lock
//! (`FOR UPDATE`) saat cek/kurangi stock, supaya dua transaksi konkuren yang
//! menjual produk yang sama di outlet yang sama tidak overselling.

use rust_decimal::Decimal;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

#[derive(Debug, Clone, Copy)]
pub struct StockLevelRow {
    pub quantity: Decimal,
}

/// Ambil stock level dengan row lock (`FOR UPDATE`) — HARUS dipanggil di dalam
/// DB transaction yang sama dengan operasi kurangi stock berikutnya, supaya
/// request konkuren untuk produk+outlet yang sama diserialisasi oleh Postgres,
/// bukan race condition di level aplikasi.
pub async fn lock_stock_level(
    conn: &mut PgConnection,
    outlet_id: Uuid,
    product_id: Uuid,
    variant_id: Option<Uuid>,
) -> Result<Option<StockLevelRow>, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT quantity FROM stock_levels
        WHERE outlet_id = $1 AND product_id = $2
          AND variant_id IS NOT DISTINCT FROM $3
        FOR UPDATE
        "#,
    )
    .bind(outlet_id)
    .bind(product_id)
    .bind(variant_id)
    .fetch_optional(&mut *conn)
    .await?;

    Ok(row.map(|r| StockLevelRow {
        quantity: r.get("quantity"),
    }))
}

/// Kurangi stock_levels dan catat stock_movements (movement_type = 'sale_out')
/// dalam satu operasi. Dipanggil SETELAH lock_stock_level() mengonfirmasi stock cukup.
#[allow(clippy::too_many_arguments)]
pub async fn record_sale_out(
    conn: &mut PgConnection,
    company_id: Uuid,
    outlet_id: Uuid,
    product_id: Uuid,
    variant_id: Option<Uuid>,
    quantity: Decimal,
    transaction_id: Uuid,
    created_by: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE stock_levels
        SET quantity = quantity - $1, updated_at = now()
        WHERE outlet_id = $2 AND product_id = $3 AND variant_id IS NOT DISTINCT FROM $4
        "#,
    )
    .bind(quantity)
    .bind(outlet_id)
    .bind(product_id)
    .bind(variant_id)
    .execute(&mut *conn)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO stock_movements (
            company_id, outlet_id, product_id, variant_id, movement_type,
            quantity, reference_id, reference_type, created_by
        )
        VALUES ($1, $2, $3, $4, 'sale_out', $5, $6, 'transaction', $7)
        "#,
    )
    .bind(company_id)
    .bind(outlet_id)
    .bind(product_id)
    .bind(variant_id)
    .bind(-quantity) // negatif karena stock keluar
    .bind(transaction_id)
    .bind(created_by)
    .execute(&mut *conn)
    .await?;

    Ok(())
}

/// Kembalikan stock ke outlet (movement_type = 'return_in') — dipakai saat
/// void transaksi, kebalikan dari record_sale_out. TIDAK pakai lock_stock_level
/// dulu karena menambah stock tidak pernah "kurang" (beda dari sale_out yang
/// butuh validasi stock cukup) — UPSERT langsung aman dipakai concurrent.
#[allow(clippy::too_many_arguments)]
pub async fn record_return_in(
    conn: &mut PgConnection,
    company_id: Uuid,
    outlet_id: Uuid,
    product_id: Uuid,
    variant_id: Option<Uuid>,
    quantity: Decimal,
    transaction_id: Uuid,
    created_by: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO stock_levels (outlet_id, product_id, variant_id, quantity)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (outlet_id, product_id, variant_id) DO UPDATE SET
            quantity = stock_levels.quantity + $4, updated_at = now()
        "#,
    )
    .bind(outlet_id)
    .bind(product_id)
    .bind(variant_id)
    .bind(quantity)
    .execute(&mut *conn)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO stock_movements (
            company_id, outlet_id, product_id, variant_id, movement_type,
            quantity, reference_id, reference_type, created_by
        )
        VALUES ($1, $2, $3, $4, 'return_in', $5, $6, 'transaction_void', $7)
        "#,
    )
    .bind(company_id)
    .bind(outlet_id)
    .bind(product_id)
    .bind(variant_id)
    .bind(quantity) // positif — stock masuk kembali
    .bind(transaction_id)
    .bind(created_by)
    .execute(&mut *conn)
    .await?;

    Ok(())
}
