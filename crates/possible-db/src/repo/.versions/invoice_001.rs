//! Generate invoice_number yang human-readable dan unik per outlet,
//! dengan increment atomic untuk mencegah 2 kasir di outlet yang sama
//! mendapat nomor invoice yang sama saat checkout bersamaan.
//!
//! Format: INV-{outlet_code}-{yyyymmdd}-{counter:04} contoh: INV-A1B2-20261202-0007

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

/// Increment counter outlet untuk tanggal hari ini (UTC — TODO: pertimbangkan
/// pakai tanggal lokal outlet jika outlet beda timezone, saat ini semua
/// diasumsikan WIB/Asia/Jakarta sesuai target pasar awal).
/// WAJIB dipanggil DI DALAM DB transaction yang sama dengan insert transaksi,
/// supaya rollback transaksi juga membatalkan increment ini (tidak ada gap
/// nomor invoice yang "hilang" karena transaksi gagal).
pub async fn next_invoice_sequence(
    conn: &mut PgConnection,
    outlet_id: Uuid,
    today: DateTime<Utc>,
) -> Result<i32, sqlx::Error> {
    let date = today.date_naive();

    // UPSERT: kalau tanggal berubah (hari baru), reset counter ke 1.
    // ON CONFLICT ... DO UPDATE dengan row lock implisit dari UPDATE memastikan
    // ini atomic walau 2 request datang bersamaan.
    let row = sqlx::query(
        r#"
        INSERT INTO outlet_invoice_counters (outlet_id, counter_date, last_counter)
        VALUES ($1, $2, 1)
        ON CONFLICT (outlet_id) DO UPDATE SET
            last_counter = CASE
                WHEN outlet_invoice_counters.counter_date = $2 THEN outlet_invoice_counters.last_counter + 1
                ELSE 1
            END,
            counter_date = $2
        RETURNING last_counter
        "#,
    )
    .bind(outlet_id)
    .bind(date)
    .fetch_one(&mut *conn)
    .await?;

    Ok(row.get("last_counter"))
}

/// Ambil 4 karakter pertama dari outlet_id sebagai kode singkat yang cukup
/// readable untuk dicetak di struk. TODO: ganti dengan `outlet_code` eksplisit
/// yang user-defined (misal "JKT1", "BDG2") saat setup outlet — lebih bermakna
/// daripada potongan UUID, tapi butuh kolom baru di tabel outlets.
pub fn short_outlet_code(outlet_id: Uuid) -> String {
    outlet_id.to_string()[..8].to_uppercase()
}

pub fn format_invoice_number(outlet_id: Uuid, today: DateTime<Utc>, sequence: i32) -> String {
    format!(
        "INV-{}-{}-{:04}",
        short_outlet_code(outlet_id),
        today.format("%Y%m%d"),
        sequence
    )
}
