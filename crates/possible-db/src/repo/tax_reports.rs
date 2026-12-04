//! Agregasi data transaksi menjadi rekap pajak per periode (harian/bulanan).
//! Dasar untuk lapor SPT — lihat tabel tax_periods (migration 0005).

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TaxPeriodRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub period_type: String,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub gross_revenue: Decimal,
    pub ppn_collected: Decimal,
    pub pph_final_amount: Decimal,
    pub status: String,
    pub gross_profit: Option<Decimal>,
    pub corporate_tax_amount: Option<Decimal>,
    pub article_31e_applied: Option<bool>,
}

#[derive(Debug, Clone, Copy)]
pub struct GrossProfitFigures {
    pub gross_revenue: Decimal,
    /// Laba kotor AKUNTANSI (revenue - cost_price tercatat), BUKAN laba kena
    /// pajak fiskal — lihat catatan lengkap di calculate_corporate_tax_for_period.
    pub gross_profit: Decimal,
}

#[derive(Debug, Clone, Copy)]
pub struct AggregatedTaxFigures {
    pub gross_revenue: Decimal,
    pub ppn_collected: Decimal,
}

/// Agregasi langsung dari transactions (status != 'void') dalam rentang
/// [period_start, period_end] — SUM(grand_total) sebagai omzet, SUM(tax_total)
/// sebagai PPN terkumpul. Transaksi void DIKECUALIKAN karena uang itu tidak
/// pernah benar-benar jadi pendapatan (dibatalkan).
pub async fn aggregate_transactions_for_period(
    pool: &PgPool,
    company_id: Uuid,
    period_start: DateTime<Utc>,
    period_end: DateTime<Utc>,
) -> Result<AggregatedTaxFigures, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT
            COALESCE(SUM(grand_total), 0) AS gross_revenue,
            COALESCE(SUM(tax_total), 0) AS ppn_collected
        FROM transactions
        WHERE company_id = $1
          AND created_at_client >= $2
          AND created_at_client < $3
          AND status != 'void'
        "#,
    )
    .bind(company_id)
    .bind(period_start)
    .bind(period_end)
    .fetch_one(pool)
    .await?;

    Ok(AggregatedTaxFigures {
        gross_revenue: row.get("gross_revenue"),
        ppn_collected: row.get("ppn_collected"),
    })
}

/// Agregasi laba kotor dari transaction_items JOIN products, untuk periode
/// tertentu. Dipakai sebagai basis estimasi PPh Badan skema umum (company
/// yang tidak/tidak lagi eligible PPh Final UMKM — lihat PP 20/2026).
///
/// cost_price diambil dari SNAPSHOT HARGA SAAT INI di tabel products, BUKAN
/// harga modal saat transaksi terjadi (tidak ada snapshot cost_price historis
/// di transaction_items, berbeda dari unit_price yang di-snapshot). Ini
/// simplifikasi yang bisa membuat laba periode lampau sedikit tidak akurat
/// jika cost_price produk berubah setelah transaksi — dicatat sebagai
/// keterbatasan yang disengaja, bukan diabaikan.
pub async fn aggregate_gross_profit_for_period(
    pool: &PgPool,
    company_id: Uuid,
    period_start: DateTime<Utc>,
    period_end: DateTime<Utc>,
) -> Result<GrossProfitFigures, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT
            COALESCE(SUM(t.grand_total), 0) AS gross_revenue_sum,
            COALESCE(SUM(ti.line_total - (p.cost_price * ti.quantity)), 0) AS gross_profit_sum
        FROM transactions t
        JOIN transaction_items ti ON ti.transaction_id = t.id
        JOIN products p ON p.id = ti.product_id
        WHERE t.company_id = $1
          AND t.created_at_client >= $2
          AND t.created_at_client < $3
          AND t.status != 'void'
        "#,
    )
    .bind(company_id)
    .bind(period_start)
    .bind(period_end)
    .fetch_one(pool)
    .await?;

    Ok(GrossProfitFigures {
        gross_revenue: row.get("gross_revenue_sum"),
        gross_profit: row.get("gross_profit_sum"),
    })
}

/// Hitung omzet tahunan (Jan 1 - Des 31 tahun yang sama dengan period_start)
/// — dibutuhkan untuk cek eligibility fasilitas Pasal 31E yang berbasis omzet
/// SETAHUN PENUH, bukan cuma periode laporan yang sedang dibuat (bisa harian/
/// bulanan).
pub async fn aggregate_annual_revenue(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
) -> Result<Decimal, sqlx::Error> {
    let year_start = NaiveDate::from_ymd_opt(year, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc();
    let year_end = NaiveDate::from_ymd_opt(year + 1, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc();

    let row = sqlx::query(
        r#"
        SELECT COALESCE(SUM(grand_total), 0) AS total
        FROM transactions
        WHERE company_id = $1 AND created_at_client >= $2 AND created_at_client < $3 AND status != 'void'
        "#,
    )
    .bind(company_id)
    .bind(year_start)
    .bind(year_end)
    .fetch_one(pool)
    .await?;

    Ok(row.get("total"))
}

/// Generate atau refresh satu tax_period: agregasi ulang dari transactions,
/// lalu UPSERT ke tabel tax_periods. DITOLAK jika periode sudah 'locked' —
/// data pajak yang terkunci tidak boleh berubah lagi tanpa proses eksplisit
/// (unlock manual oleh owner, belum diimplementasi di sini karena butuh
/// audit trail tersendiri — lihat TODO di routes/tax_reports.rs).
pub async fn generate_or_refresh_tax_period(
    pool: &PgPool,
    company_id: Uuid,
    period_type: &str, // "daily" | "monthly"
    period_start: NaiveDate,
    period_end: NaiveDate,
    pph_final_amount: Decimal,
    corporate_figures: Option<(Decimal, Decimal, bool)>, // (gross_profit, corporate_tax_amount, article_31e_applied)
) -> Result<TaxPeriodRow, sqlx::Error> {
    // Cek status existing dulu — kalau locked, tolak sebelum agregasi ulang
    // (menghindari kerja sia-sia menghitung sesuatu yang tidak akan disimpan).
    let existing_status: Option<String> = sqlx::query(
        r#"SELECT status FROM tax_periods WHERE company_id = $1 AND period_type = $2 AND period_start = $3"#,
    )
    .bind(company_id)
    .bind(period_type)
    .bind(period_start)
    .fetch_optional(pool)
    .await?
    .map(|r| r.get("status"));

    if existing_status.as_deref() == Some("locked") {
        return Err(sqlx::Error::Protocol(
            "Periode pajak ini sudah terkunci (locked) — tidak bisa diperbarui lagi".to_string(),
        ));
    }

    let period_start_dt = period_start
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc();
    let period_end_dt = (period_end + chrono::Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc();

    let figures =
        aggregate_transactions_for_period(pool, company_id, period_start_dt, period_end_dt).await?;

    let (gross_profit, corporate_tax_amount, article_31e_applied) = match corporate_figures {
        Some((gp, cta, a31e)) => (Some(gp), Some(cta), Some(a31e)),
        None => (None, None, None),
    };

    sqlx::query_as::<_, TaxPeriodRow>(
        r#"
        INSERT INTO tax_periods (
            company_id, period_type, period_start, period_end,
            gross_revenue, ppn_collected, pph_final_amount, status,
            gross_profit, corporate_tax_amount, article_31e_applied
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, 'open', $8, $9, $10)
        ON CONFLICT (company_id, period_type, period_start) DO UPDATE SET
            gross_revenue = $5, ppn_collected = $6, pph_final_amount = $7,
            gross_profit = $8, corporate_tax_amount = $9, article_31e_applied = $10
        RETURNING id, company_id, period_type, period_start, period_end,
                  gross_revenue, ppn_collected, pph_final_amount, status,
                  gross_profit, corporate_tax_amount, article_31e_applied
        "#,
    )
    .bind(company_id)
    .bind(period_type)
    .bind(period_start)
    .bind(period_end)
    .bind(figures.gross_revenue)
    .bind(figures.ppn_collected)
    .bind(pph_final_amount)
    .bind(gross_profit)
    .bind(corporate_tax_amount)
    .bind(article_31e_applied)
    .fetch_one(pool)
    .await
}

pub async fn list_tax_periods(
    pool: &PgPool,
    company_id: Uuid,
    period_type: &str,
) -> Result<Vec<TaxPeriodRow>, sqlx::Error> {
    sqlx::query_as::<_, TaxPeriodRow>(
        r#"
        SELECT id, company_id, period_type, period_start, period_end,
               gross_revenue, ppn_collected, pph_final_amount, status
        FROM tax_periods
        WHERE company_id = $1 AND period_type = $2
        ORDER BY period_start DESC
        "#,
    )
    .bind(company_id)
    .bind(period_type)
    .fetch_all(pool)
    .await
}

/// Kunci periode — biasanya dipanggil manual oleh owner/admin setelah yakin
/// data sudah final (misal akhir bulan setelah semua transaksi direkonsiliasi).
/// Setelah locked, generate_or_refresh_tax_period akan menolak perubahan lagi.
pub async fn lock_tax_period(pool: &PgPool, company_id: Uuid, tax_period_id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        r#"UPDATE tax_periods SET status = 'locked' WHERE id = $1 AND company_id = $2 AND status != 'locked'"#,
    )
    .bind(tax_period_id)
    .bind(company_id)
    .execute(pool)
    .await?;

    Ok(result.rows_affected() > 0)
}
