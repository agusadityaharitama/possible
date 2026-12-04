use sqlx::PgPool;
use uuid::Uuid;

use crate::models::ProductRow;

pub async fn find_by_id(pool: &PgPool, id: Uuid) -> Result<Option<ProductRow>, sqlx::Error> {
    sqlx::query_as::<_, ProductRow>(
        r#"
        SELECT id, company_id, category_id, sku, barcode, name, unit,
               cost_price, sell_price, tax_inclusive, track_stock, is_active
        FROM products
        WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

pub async fn list_by_category(
    pool: &PgPool,
    category_id: Uuid,
) -> Result<Vec<ProductRow>, sqlx::Error> {
    sqlx::query_as::<_, ProductRow>(
        r#"
        SELECT id, company_id, category_id, sku, barcode, name, unit,
               cost_price, sell_price, tax_inclusive, track_stock, is_active
        FROM products
        WHERE category_id = $1 AND is_active = true
        ORDER BY name
        "#,
    )
    .bind(category_id)
    .fetch_all(pool)
    .await
}

pub async fn find_by_barcode(
    pool: &PgPool,
    barcode: &str,
) -> Result<Option<ProductRow>, sqlx::Error> {
    sqlx::query_as::<_, ProductRow>(
        r#"
        SELECT id, company_id, category_id, sku, barcode, name, unit,
               cost_price, sell_price, tax_inclusive, track_stock, is_active
        FROM products
        WHERE barcode = $1 AND is_active = true
        "#,
    )
    .bind(barcode)
    .fetch_optional(pool)
    .await
}
