use sqlx::PgPool;
use uuid::Uuid;

use crate::models::UserRow;

pub async fn find_by_email(
    pool: &PgPool,
    company_id: Uuid,
    email: &str,
) -> Result<Option<UserRow>, sqlx::Error> {
    sqlx::query_as::<_, UserRow>(
        r#"
        SELECT id, company_id, outlet_id, full_name, email, password_hash, role, is_active
        FROM users
        WHERE company_id = $1 AND email = $2 AND is_active = true
        "#,
    )
    .bind(company_id)
    .bind(email)
    .fetch_optional(pool)
    .await
}

/// Cari user by email TANPA filter company_id — dipakai saat login karena user
/// belum tahu company_id mereka sendiri (mereka cuma punya email+password).
/// Email di tabel users hanya UNIQUE per (company_id, email), bukan global,
/// jadi secara teori bisa ada >1 row dengan email sama di company berbeda —
/// untuk kasus ini kita ambil semua kandidat dan biarkan caller pilih berdasarkan
/// context lain (misal subdomain perusahaan), atau — untuk versi sederhana —
/// asumsikan email unik secara de-facto dan ambil yang pertama ditemukan.
pub async fn find_by_email_any_company(
    pool: &PgPool,
    email: &str,
) -> Result<Vec<UserRow>, sqlx::Error> {
    sqlx::query_as::<_, UserRow>(
        r#"
        SELECT id, company_id, outlet_id, full_name, email, password_hash, role, is_active
        FROM users
        WHERE email = $1 AND is_active = true
        "#,
    )
    .bind(email)
    .fetch_all(pool)
    .await
}

pub async fn find_by_id(pool: &PgPool, id: Uuid) -> Result<Option<UserRow>, sqlx::Error> {
    sqlx::query_as::<_, UserRow>(
        r#"
        SELECT id, company_id, outlet_id, full_name, email, password_hash, role, is_active
        FROM users
        WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_user(
    pool: &PgPool,
    company_id: Uuid,
    outlet_id: Option<Uuid>,
    full_name: &str,
    email: &str,
    password_hash: &str,
    role: &str,
) -> Result<UserRow, sqlx::Error> {
    sqlx::query_as::<_, UserRow>(
        r#"
        INSERT INTO users (company_id, outlet_id, full_name, email, password_hash, role)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, company_id, outlet_id, full_name, email, password_hash, role, is_active
        "#,
    )
    .bind(company_id)
    .bind(outlet_id)
    .bind(full_name)
    .bind(email)
    .bind(password_hash)
    .bind(role)
    .fetch_one(pool)
    .await
}
