//! Query stock_movements untuk Public API delta sync — dipisah dari repo/stock.rs
//! (yang fokus operasi mutasi stock) karena ini murni READ, dengan kebutuhan
//! filter (updated_since, outlet_id opsional) yang spesifik untuk sync partner.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct StockMovementSyncRow {
    pub product_id: Uuid,
    pub outlet_id: Uuid,
    pub movement_type: String,
    pub quantity: Decimal,
    pub created_at: DateTime<Utc>,
}

/// List stock_movements milik company sejak `updated_since` (exclusive — pakai
/// `>`, bukan `>=`, supaya movement yang SAMA tidak dikembalikan dua kali kalau
/// partner kirim next_cursor dari response sebelumnya sebagai updated_since
/// berikutnya). Urutan ASC by created_at — penting untuk next_cursor yang benar
/// (cursor = movement TERAKHIR dalam urutan, bukan pertama).
///
/// KETERBATASAN DISADARI: LIMIT 1000 per request — kalau ada LEBIH DARI 1000
/// movement baru sejak updated_since terakhir (misal partner jarang polling
/// di toko dengan volume transaksi sangat tinggi), caller (routes/public.rs)
/// akan balas next_cursor dari movement ke-1000, BUKAN movement terakhir yang
/// sebenarnya ada — partner tetap akan mendapat sisanya di polling BERIKUTNYA
/// (karena next_cursor < timestamp movement yang terlewat), TIDAK ada data
/// yang hilang permanen, hanya butuh beberapa kali polling tambahan untuk catch up.
pub async fn list_movements_since(
    pool: &PgPool,
    company_id: Uuid,
    outlet_id: Option<Uuid>,
    updated_since: DateTime<Utc>,
) -> Result<Vec<StockMovementSyncRow>, sqlx::Error> {
    let rows = match outlet_id {
        Some(oid) => {
            sqlx::query(
                r#"
                SELECT product_id, outlet_id, movement_type, quantity, created_at
                FROM stock_movements
                WHERE company_id = $1 AND outlet_id = $2 AND created_at > $3
                ORDER BY created_at ASC
                LIMIT 1000
                "#,
            )
            .bind(company_id)
            .bind(oid)
            .bind(updated_since)
            .fetch_all(pool)
            .await?
        }
        None => {
            sqlx::query(
                r#"
                SELECT product_id, outlet_id, movement_type, quantity, created_at
                FROM stock_movements
                WHERE company_id = $1 AND created_at > $2
                ORDER BY created_at ASC
                LIMIT 1000
                "#,
            )
            .bind(company_id)
            .bind(updated_since)
            .fetch_all(pool)
            .await?
        }
    };

    Ok(rows
        .into_iter()
        .map(|r| StockMovementSyncRow {
            product_id: r.get("product_id"),
            outlet_id: r.get("outlet_id"),
            movement_type: r.get("movement_type"),
            quantity: r.get("quantity"),
            created_at: r.get("created_at"),
        })
        .collect())
}
