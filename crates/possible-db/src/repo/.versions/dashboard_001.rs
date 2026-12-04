//! Repository untuk ringkasan dashboard admin — agregasi real-time (bukan
//! dari tabel tax_periods yang perlu di-generate manual), supaya kartu
//! metrik dashboard selalu menunjukkan angka terkini tanpa user harus
//! generate laporan pajak dulu.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct DashboardSummary {
    pub today_revenue: Decimal,
    pub today_transaction_count: i64,
    pub low_stock_count: i64,
    pub ppn_collected_this_month: Decimal,
}

/// `today_start`/`today_end` dan `month_start`/`month_end` dihitung di
/// pemanggil (routes layer) dari waktu lokal perusahaan — repo ini murni
/// terima rentang waktu UTC, TIDAK menduga-duga timezone sendiri. Konsisten
/// dengan keterbatasan yang sudah dicatat di tempat lain (invoice counter
/// juga masih asumsi WIB/UTC seragam, belum per-timezone outlet).
pub async fn get_dashboard_summary(
    pool: &PgPool,
    company_id: Uuid,
    today_start: DateTime<Utc>,
    today_end: DateTime<Utc>,
    month_start: DateTime<Utc>,
    month_end: DateTime<Utc>,
) -> Result<DashboardSummary, sqlx::Error> {
    // Omzet & jumlah transaksi HARI INI — hanya status 'completed' (transaksi
    // void TIDAK dihitung sebagai omzet nyata, konsisten dengan logika
    // calculate_cash_sales_since di cashier_shifts.rs).
    let today_row = sqlx::query(
        r#"
        SELECT COALESCE(SUM(grand_total), 0) AS revenue, COUNT(*) AS cnt
        FROM transactions
        WHERE company_id = $1 AND created_at_client >= $2 AND created_at_client < $3
          AND status != 'void'
        "#,
    )
    .bind(company_id)
    .bind(today_start)
    .bind(today_end)
    .fetch_one(pool)
    .await?;

    // Stock menipis: quantity <= min_stock_alert, lintas SEMUA outlet milik
    // perusahaan ini (stock_levels tidak punya company_id langsung, jadi
    // join ke outlets untuk filter tenant).
    let low_stock_row = sqlx::query(
        r#"
        SELECT COUNT(*) AS cnt
        FROM stock_levels sl
        JOIN outlets o ON o.id = sl.outlet_id
        WHERE o.company_id = $1 AND sl.quantity <= sl.min_stock_alert
        "#,
    )
    .bind(company_id)
    .fetch_one(pool)
    .await?;

    // PPN terkumpul bulan ini — SUM(tax_total) transaksi non-void dalam
    // rentang bulan. CATATAN PENTING: tax_total mencampur PPN dan PPh Final
    // tergantung tax_type perusahaan (lihat possible-tax) — untuk perusahaan
    // skema umum (PT pasca PP 20/2026), angka ini TIDAK murni PPN, ini
    // estimasi kasar untuk visibilitas dashboard, bukan angka SPT siap lapor
    // (sama seperti disclaimer di tax_reports.rs).
    let ppn_row = sqlx::query(
        r#"
        SELECT COALESCE(SUM(tax_total), 0) AS total
        FROM transactions
        WHERE company_id = $1 AND created_at_client >= $2 AND created_at_client < $3
          AND status != 'void'
        "#,
    )
    .bind(company_id)
    .bind(month_start)
    .bind(month_end)
    .fetch_one(pool)
    .await?;

    Ok(DashboardSummary {
        today_revenue: today_row.get("revenue"),
        today_transaction_count: today_row.get("cnt"),
        low_stock_count: low_stock_row.get("cnt"),
        ppn_collected_this_month: ppn_row.get("total"),
    })
}
