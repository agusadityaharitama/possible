//! Layer akses database — schema, migrations, dan query (sqlx, compile-time checked).

pub mod models;
pub mod repo;

pub use models::*;

use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

/// Buat connection pool Postgres dari DATABASE_URL.
pub async fn create_pool(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(20)
        .connect(database_url)
        .await
}

/// Set `app.current_company_id` di session Postgres untuk RLS — WAJIB dipanggil
/// di awal setiap request/transaction sebelum query lain, supaya tenant isolation aktif.
pub async fn set_tenant_context(
    conn: &mut sqlx::PgConnection,
    company_id: uuid::Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT set_config('app.current_company_id', $1, false)")
        .bind(company_id.to_string())
        .execute(conn)
        .await?;
    Ok(())
}
