//! Repository untuk QRIS statis yang diupload admin per outlet.
//! Berbeda dari payment_charges (QRIS dinamis via gateway) — ini murni
//! metadata file gambar, tidak ada status/polling.

use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct OutletQrisAssetRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub outlet_id: Uuid,
    pub file_path: String,
    pub original_filename: String,
    pub content_type: String,
    pub is_active: bool,
}

/// Upload gambar baru — menonaktifkan yang lama (jika ada) dalam transaction
/// yang sama, supaya TIDAK PERNAH ada 2 row aktif bersamaan untuk outlet yang
/// sama (constraint DB juga menjaga ini, tapi kita urus eksplisit di sini agar
/// riwayat is_active=false tetap konsisten dan mudah di-query).
pub async fn upload_qris_asset(
    pool: &PgPool,
    company_id: Uuid,
    outlet_id: Uuid,
    file_path: &str,
    original_filename: &str,
    content_type: &str,
    uploaded_by: Uuid,
) -> Result<OutletQrisAssetRow, sqlx::Error> {
    let mut tx = pool.begin().await?;

    sqlx::query(
        r#"UPDATE outlet_qris_assets SET is_active = false WHERE outlet_id = $1 AND company_id = $2 AND is_active = true"#,
    )
    .bind(outlet_id)
    .bind(company_id)
    .execute(&mut *tx)
        .await?;

    let row = sqlx::query_as::<_, OutletQrisAssetRow>(
        r#"
        INSERT INTO outlet_qris_assets (
            company_id, outlet_id, file_path, original_filename, content_type, uploaded_by
        )
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, company_id, outlet_id, file_path, original_filename, content_type, is_active
        "#,
    )
    .bind(company_id)
    .bind(outlet_id)
    .bind(file_path)
    .bind(original_filename)
    .bind(content_type)
    .bind(uploaded_by)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(row)
}

pub async fn find_active_qris_asset(
    pool: &PgPool,
    company_id: Uuid,
    outlet_id: Uuid,
) -> Result<Option<OutletQrisAssetRow>, sqlx::Error> {
    sqlx::query_as::<_, OutletQrisAssetRow>(
        r#"
        SELECT id, company_id, outlet_id, file_path, original_filename, content_type, is_active
        FROM outlet_qris_assets
        WHERE outlet_id = $1 AND company_id = $2 AND is_active = true
        "#,
    )
    .bind(outlet_id)
    .bind(company_id)
    .fetch_optional(pool)
    .await
}

/// Nonaktifkan QRIS statis outlet (misal rekening ditutup, ganti bank) —
/// setelah ini find_active_qris_asset akan balas None, UI kasir harus
/// sembunyikan opsi QRIS Statis untuk outlet tersebut.
pub async fn deactivate_qris_asset(pool: &PgPool, company_id: Uuid, outlet_id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        r#"UPDATE outlet_qris_assets SET is_active = false WHERE outlet_id = $1 AND company_id = $2 AND is_active = true"#,
    )
    .bind(outlet_id)
    .bind(company_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}
