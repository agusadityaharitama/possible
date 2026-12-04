use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct OutletRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub address: Option<String>,
    pub phone: Option<String>,
    pub is_active: bool,
}

/// Outlet AKTIF saja — dipakai dropdown pilihan outlet (kasir, upload QRIS,
/// transfer stock, laporan).
pub async fn list_outlets(pool: &PgPool, company_id: Uuid) -> Result<Vec<OutletRow>, sqlx::Error> {
    list_outlets_filtered(pool, company_id, false).await
}

/// `include_inactive = true` dipakai halaman master data outlet di admin,
/// supaya outlet yang sudah dinonaktifkan tetap terlihat dan bisa diaktifkan lagi.
pub async fn list_outlets_filtered(
    pool: &PgPool,
    company_id: Uuid,
    include_inactive: bool,
) -> Result<Vec<OutletRow>, sqlx::Error> {
    sqlx::query_as::<_, OutletRow>(
        r#"
        SELECT id, company_id, name, address, phone, is_active
        FROM outlets
        WHERE company_id = $1 AND ($2 OR is_active = true)
        ORDER BY is_active DESC, name
        "#,
    )
    .bind(company_id)
    .bind(include_inactive)
    .fetch_all(pool)
    .await
}

pub async fn find_outlet_by_id(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<OutletRow>, sqlx::Error> {
    sqlx::query_as::<_, OutletRow>(
        r#"SELECT id, company_id, name, address, phone, is_active FROM outlets WHERE id = $1 AND company_id = $2"#,
    )
    .bind(id)
    .bind(company_id)
    .fetch_optional(pool)
    .await
}

pub async fn insert_outlet(
    pool: &PgPool,
    company_id: Uuid,
    name: &str,
    address: Option<&str>,
    phone: Option<&str>,
) -> Result<OutletRow, sqlx::Error> {
    sqlx::query_as::<_, OutletRow>(
        r#"
        INSERT INTO outlets (company_id, name, address, phone)
        VALUES ($1, $2, $3, $4)
        RETURNING id, company_id, name, address, phone, is_active
        "#,
    )
    .bind(company_id)
    .bind(name)
    .bind(address)
    .bind(phone)
    .fetch_one(pool)
    .await
}

/// `None` = outlet tidak ada / milik company lain (filter company_id eksplisit).
pub async fn update_outlet(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    name: &str,
    address: Option<&str>,
    phone: Option<&str>,
    is_active: bool,
) -> Result<Option<OutletRow>, sqlx::Error> {
    sqlx::query_as::<_, OutletRow>(
        r#"
        UPDATE outlets
        SET name = $1, address = $2, phone = $3, is_active = $4
        WHERE id = $5 AND company_id = $6
        RETURNING id, company_id, name, address, phone, is_active
        "#,
    )
    .bind(name)
    .bind(address)
    .bind(phone)
    .bind(is_active)
    .bind(id)
    .bind(company_id)
    .fetch_optional(pool)
    .await
}
