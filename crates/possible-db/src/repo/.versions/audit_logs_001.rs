//! Repository untuk tabel audit_logs — mencatat mutasi sensitif (perubahan
//! harga, adjustment stock manual, void transaksi, dll) untuk investigasi
//! kecurangan/kesalahan di kemudian hari.

use serde_json::Value as JsonValue;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// Insert satu baris audit log di dalam koneksi/transaction yang SAMA dengan
/// mutasi yang dicatat — supaya atomic: kalau mutasi di-rollback, log-nya juga
/// ikut rollback (tidak ada log "hantu" untuk perubahan yang sebenarnya gagal).
#[allow(clippy::too_many_arguments)]
pub async fn record_audit_log_tx(
    conn: &mut PgConnection,
    company_id: Uuid,
    user_id: Option<Uuid>,
    action: &str,
    entity_type: &str,
    entity_id: Option<Uuid>,
    old_value: Option<JsonValue>,
    new_value: Option<JsonValue>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO audit_logs (company_id, user_id, action, entity_type, entity_id, old_value, new_value)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
    )
    .bind(company_id)
    .bind(user_id)
    .bind(action)
    .bind(entity_type)
    .bind(entity_id)
    .bind(old_value)
    .bind(new_value)
    .execute(&mut *conn)
    .await?;

    Ok(())
}

/// Varian non-transactional — dipakai untuk mutasi yang TIDAK di dalam DB
/// transaction eksplisit (misal sudah selesai sebelum log dicatat). Kurang
/// ideal dibanding record_audit_log_tx (tidak atomic dengan mutasinya), tapi
/// tetap lebih baik daripada tidak mencatat sama sekali.
#[allow(clippy::too_many_arguments)]
pub async fn record_audit_log(
    pool: &PgPool,
    company_id: Uuid,
    user_id: Option<Uuid>,
    action: &str,
    entity_type: &str,
    entity_id: Option<Uuid>,
    old_value: Option<JsonValue>,
    new_value: Option<JsonValue>,
) -> Result<(), sqlx::Error> {
    let mut conn = pool.acquire().await?;
    record_audit_log_tx(&mut conn, company_id, user_id, action, entity_type, entity_id, old_value, new_value).await
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AuditLogRow {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub old_value: Option<JsonValue>,
    pub new_value: Option<JsonValue>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// List audit log milik company, terbaru dulu — dipakai halaman investigasi
/// admin. Filter opsional by entity_type (misal "product" untuk lihat semua
/// perubahan harga produk saja).
pub async fn list_audit_logs(
    pool: &PgPool,
    company_id: Uuid,
    entity_type: Option<&str>,
    limit: i64,
) -> Result<Vec<AuditLogRow>, sqlx::Error> {
    match entity_type {
        Some(et) => {
            sqlx::query_as::<_, AuditLogRow>(
                r#"
                SELECT id, user_id, action, entity_type, entity_id, old_value, new_value, created_at
                FROM audit_logs
                WHERE company_id = $1 AND entity_type = $2
                ORDER BY created_at DESC
                LIMIT $3
                "#,
            )
            .bind(company_id)
            .bind(et)
            .bind(limit)
            .fetch_all(pool)
            .await
        }
        None => {
            sqlx::query_as::<_, AuditLogRow>(
                r#"
                SELECT id, user_id, action, entity_type, entity_id, old_value, new_value, created_at
                FROM audit_logs
                WHERE company_id = $1
                ORDER BY created_at DESC
                LIMIT $2
                "#,
            )
            .bind(company_id)
            .bind(limit)
            .fetch_all(pool)
            .await
        }
    }
}
