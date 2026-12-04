//! Repository shift kasir — buka/tutup shift, hitung expected_cash dari
//! transaksi tunai dalam rentang shift, catat selisih untuk cash reconciliation.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CashierShiftRow {
    pub id: Uuid,
    pub outlet_id: Uuid,
    pub cashier_id: Uuid,
    pub opening_cash: Decimal,
    pub closing_cash: Option<Decimal>,
    pub expected_cash: Option<Decimal>,
    pub cash_difference: Option<Decimal>,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub status: String,
}

/// Cek apakah kasir ini SUDAH punya shift 'open' di outlet manapun — satu
/// kasir TIDAK boleh punya 2 shift terbuka bersamaan (akan membuat
/// reconciliation ambigu: transaksi masuk ke shift yang mana?).
pub async fn find_open_shift_for_cashier(
    pool: &PgPool,
    cashier_id: Uuid,
) -> Result<Option<CashierShiftRow>, sqlx::Error> {
    sqlx::query_as::<_, CashierShiftRow>(
        r#"
        SELECT id, outlet_id, cashier_id, opening_cash, closing_cash, expected_cash,
               cash_difference, opened_at, closed_at, status
        FROM cashier_shifts
        WHERE cashier_id = $1 AND status = 'open'
        "#,
    )
    .bind(cashier_id)
    .fetch_optional(pool)
    .await
}

pub async fn open_shift(
    pool: &PgPool,
    company_id: Uuid,
    outlet_id: Uuid,
    cashier_id: Uuid,
    opening_cash: Decimal,
) -> Result<CashierShiftRow, sqlx::Error> {
    sqlx::query_as::<_, CashierShiftRow>(
        r#"
        INSERT INTO cashier_shifts (company_id, outlet_id, cashier_id, opening_cash)
        VALUES ($1, $2, $3, $4)
        RETURNING id, outlet_id, cashier_id, opening_cash, closing_cash, expected_cash,
                  cash_difference, opened_at, closed_at, status
        "#,
    )
    .bind(company_id)
    .bind(outlet_id)
    .bind(cashier_id)
    .bind(opening_cash)
    .fetch_one(pool)
    .await
}

/// Hitung total pembayaran TUNAI (payment_method = 'cash') dari transaksi
/// yang dibuat oleh cashier_id ini, dalam rentang waktu shift (opened_at s.d.
/// sekarang), status != 'void' (transaksi void tidak pernah benar-benar
/// jadi uang tunai di laci).
///
/// DIPAKAI UNTUK PREVIEW saja (lihat routes/cashier_shifts.rs::preview_expected_cash)
/// — read-only tanpa row lock, jadi TIDAK dipakai di close_shift (yang butuh
/// hitung ulang DI DALAM transaction yang sama dengan row lock, lihat di bawah,
/// supaya tidak ada window waktu antara hitung dan commit penutupan shift).
pub async fn calculate_cash_sales_since(
    pool: &PgPool,
    cashier_id: Uuid,
    since: DateTime<Utc>,
) -> Result<Decimal, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT COALESCE(SUM(tp.amount), 0) AS total
        FROM transaction_payments tp
        JOIN transactions t ON t.id = tp.transaction_id
        WHERE t.cashier_id = $1
          AND t.created_at_client >= $2
          AND t.status != 'void'
          AND tp.payment_method = 'cash'
        "#,
    )
    .bind(cashier_id)
    .bind(since)
    .fetch_one(pool)
    .await?;

    Ok(row.get("total"))
}

/// Tutup shift — hitung expected_cash dari penjualan tunai, bandingkan dengan
/// closing_cash yang diinput kasir (hasil hitung fisik uang di laci), simpan
/// selisihnya. Row lock (`FOR UPDATE`) untuk mencegah tutup shift yang sama 2x
/// bersamaan (double-close akan menghitung ulang dan mungkin overwrite data).
pub async fn close_shift(
    pool: &PgPool,
    shift_id: Uuid,
    closing_cash: Decimal,
) -> Result<CashierShiftRow, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let shift = sqlx::query(
        r#"SELECT cashier_id, opening_cash, opened_at, status FROM cashier_shifts WHERE id = $1 FOR UPDATE"#,
    )
    .bind(shift_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(sqlx::Error::RowNotFound)?;

    let status: String = shift.get("status");
    if status != "open" {
        tx.rollback().await?;
        return Err(sqlx::Error::Protocol(format!(
            "Shift dalam status '{status}', hanya shift 'open' yang bisa ditutup"
        )));
    }

    let cashier_id: Uuid = shift.get("cashier_id");
    let opening_cash: Decimal = shift.get("opening_cash");
    let opened_at: DateTime<Utc> = shift.get("opened_at");

    // Dihitung di DALAM transaction yang sama (bukan via calculate_cash_sales_since
    // di luar) supaya konsisten dengan row lock di atas — tidak ada window waktu
    // di mana penjualan baru masuk ANTARA hitung dan commit penutupan shift.
    let cash_sales_row = sqlx::query(
        r#"
        SELECT COALESCE(SUM(tp.amount), 0) AS total
        FROM transaction_payments tp
        JOIN transactions t ON t.id = tp.transaction_id
        WHERE t.cashier_id = $1 AND t.created_at_client >= $2 AND t.status != 'void' AND tp.payment_method = 'cash'
        "#,
    )
    .bind(cashier_id)
    .bind(opened_at)
    .fetch_one(&mut *tx)
    .await?;

    let cash_sales: Decimal = cash_sales_row.get("total");
    let expected_cash = opening_cash + cash_sales;
    let cash_difference = closing_cash - expected_cash;

    let updated = sqlx::query_as::<_, CashierShiftRow>(
        r#"
        UPDATE cashier_shifts
        SET closing_cash = $1, expected_cash = $2, cash_difference = $3,
            closed_at = now(), status = 'closed'
        WHERE id = $4
        RETURNING id, outlet_id, cashier_id, opening_cash, closing_cash, expected_cash,
                  cash_difference, opened_at, closed_at, status
        "#,
    )
    .bind(closing_cash)
    .bind(expected_cash)
    .bind(cash_difference)
    .bind(shift_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(updated)
}

pub async fn list_shifts_for_outlet(
    pool: &PgPool,
    company_id: Uuid,
    outlet_id: Uuid,
    limit: i64,
) -> Result<Vec<CashierShiftRow>, sqlx::Error> {
    sqlx::query_as::<_, CashierShiftRow>(
        r#"
        SELECT id, outlet_id, cashier_id, opening_cash, closing_cash, expected_cash,
               cash_difference, opened_at, closed_at, status
        FROM cashier_shifts
        WHERE outlet_id = $1 AND company_id = $3
        ORDER BY opened_at DESC
        LIMIT $2
        "#,
    )
    .bind(outlet_id)
    .bind(limit)
    .bind(company_id)
    .fetch_all(pool)
    .await
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CashierShiftWithCashierName {
    pub id: Uuid,
    pub outlet_id: Uuid,
    pub cashier_name: String,
    pub opening_cash: Decimal,
    pub closing_cash: Option<Decimal>,
    pub expected_cash: Option<Decimal>,
    pub cash_difference: Option<Decimal>,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub status: String,
}

/// Versi dengan nama kasir (join users.full_name) — dipakai untuk laporan
/// admin, supaya tabel tidak menampilkan UUID mentah. `list_shifts_for_outlet`
/// (tanpa join) dipertahankan untuk caller yang hanya butuh data shift murni.
pub async fn list_shifts_with_cashier_name(
    pool: &PgPool,
    company_id: Uuid,
    outlet_id: Uuid,
    limit: i64,
) -> Result<Vec<CashierShiftWithCashierName>, sqlx::Error> {
    sqlx::query_as::<_, CashierShiftWithCashierName>(
        r#"
        SELECT cs.id, cs.outlet_id, u.full_name AS cashier_name, cs.opening_cash,
               cs.closing_cash, cs.expected_cash, cs.cash_difference,
               cs.opened_at, cs.closed_at, cs.status
        FROM cashier_shifts cs
        JOIN users u ON u.id = cs.cashier_id
        WHERE cs.outlet_id = $1 AND cs.company_id = $3
        ORDER BY cs.opened_at DESC
        LIMIT $2
        "#,
    )
    .bind(outlet_id)
    .bind(limit)
    .bind(company_id)
    .fetch_all(pool)
    .await
}
