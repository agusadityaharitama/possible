use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CategoryRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub sort_order: i32,
}

pub async fn list_categories(pool: &PgPool, company_id: Uuid) -> Result<Vec<CategoryRow>, sqlx::Error> {
    // Filter company_id EKSPLISIT — jangan andalkan RLS (koneksi app punya
    // BYPASSRLS, lihat repo/tenant.rs).
    sqlx::query_as::<_, CategoryRow>(
        r#"
        SELECT id, company_id, parent_id, name, sort_order
        FROM categories
        WHERE company_id = $1
        ORDER BY sort_order, name
        "#,
    )
    .bind(company_id)
    .fetch_all(pool)
    .await
}

pub async fn find_category_by_id(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<CategoryRow>, sqlx::Error> {
    sqlx::query_as::<_, CategoryRow>(
        r#"SELECT id, company_id, parent_id, name, sort_order FROM categories WHERE id = $1 AND company_id = $2"#,
    )
    .bind(id)
    .bind(company_id)
    .fetch_optional(pool)
    .await
}

pub async fn insert_category(
    pool: &PgPool,
    company_id: Uuid,
    parent_id: Option<Uuid>,
    name: &str,
    sort_order: i32,
) -> Result<CategoryRow, sqlx::Error> {
    sqlx::query_as::<_, CategoryRow>(
        r#"
        INSERT INTO categories (company_id, parent_id, name, sort_order)
        VALUES ($1, $2, $3, $4)
        RETURNING id, company_id, parent_id, name, sort_order
        "#,
    )
    .bind(company_id)
    .bind(parent_id)
    .bind(name)
    .bind(sort_order)
    .fetch_one(pool)
    .await
}

pub async fn update_category(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    name: &str,
    parent_id: Option<Uuid>,
    sort_order: i32,
) -> Result<Option<CategoryRow>, sqlx::Error> {
    sqlx::query_as::<_, CategoryRow>(
        r#"
        UPDATE categories
        SET name = $1, parent_id = $2, sort_order = $3
        WHERE id = $4 AND company_id = $5
        RETURNING id, company_id, parent_id, name, sort_order
        "#,
    )
    .bind(name)
    .bind(parent_id)
    .bind(sort_order)
    .bind(id)
    .bind(company_id)
    .fetch_optional(pool)
    .await
}

/// Hapus kategori HANYA jika tidak ada produk yang masih memakainya — supaya
/// tidak ada produk dengan category_id menggantung ke row yang sudah hilang
/// tanpa sepengetahuan user (lebih aman daripada ON DELETE SET NULL otomatis).
pub async fn delete_category(pool: &PgPool, company_id: Uuid, id: Uuid) -> Result<bool, sqlx::Error> {
    let product_count: i64 = sqlx::query(
        r#"SELECT COUNT(*) as count FROM products WHERE category_id = $1 AND company_id = $2"#,
    )
    .bind(id)
    .bind(company_id)
    .fetch_one(pool)
    .await?
    .get("count");

    if product_count > 0 {
        return Ok(false); // caller harus translate ini jadi error "masih dipakai produk"
    }

    let result = sqlx::query(r#"DELETE FROM categories WHERE id = $1 AND company_id = $2"#)
        .bind(id)
        .bind(company_id)
        .execute(pool)
        .await?;

    Ok(result.rows_affected() > 0)
}
