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

/// Set `app.current_company_id` untuk policy RLS, berlaku HANYA sampai akhir
/// DB transaction saat ini (`is_local = true`, setara `SET LOCAL`) — WAJIB
/// dipanggil di dalam transaction (`pool.begin()`), bukan di koneksi biasa.
/// Level session (`false`) dulu dipakai, tapi nilainya ikut tersimpan di
/// koneksi pool / pooler dan "bocor" ke request tenant lain berikutnya.
///
/// CATATAN: ini lapisan KEDUA. Selama app terkoneksi sebagai owner tabel
/// (BYPASSRLS), policy RLS tidak berlaku sama sekali — isolasi tenant yang
/// benar-benar aktif adalah filter `company_id` eksplisit di setiap query repo.
pub async fn set_tenant_context(
    conn: &mut sqlx::PgConnection,
    company_id: uuid::Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT set_config('app.current_company_id', $1, true)")
        .bind(company_id.to_string())
        .execute(conn)
        .await?;
    Ok(())
}
