use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

use crate::models::ProductRow;

pub async fn list_products(pool: &PgPool, company_id: Uuid) -> Result<Vec<ProductRow>, sqlx::Error> {
    // Filter company_id EKSPLISIT — jangan andalkan RLS (lihat repo/tenant.rs).
    sqlx::query_as::<_, ProductRow>(
        r#"
        SELECT id, company_id, category_id, sku, barcode, name, unit,
               cost_price, sell_price, tax_inclusive, track_stock, is_active
        FROM products
        WHERE company_id = $1 AND is_active = true
        ORDER BY name
        "#,
    )
    .bind(company_id)
    .fetch_all(pool)
    .await
}

pub async fn find_by_id(pool: &PgPool, company_id: Uuid, id: Uuid) -> Result<Option<ProductRow>, sqlx::Error> {
    sqlx::query_as::<_, ProductRow>(
        r#"
        SELECT id, company_id, category_id, sku, barcode, name, unit,
               cost_price, sell_price, tax_inclusive, track_stock, is_active
        FROM products
        WHERE id = $1 AND company_id = $2
        "#,
    )
    .bind(id)
    .bind(company_id)
    .fetch_optional(pool)
    .await
}

pub async fn list_by_category(
    pool: &PgPool,
    company_id: Uuid,
    category_id: Uuid,
) -> Result<Vec<ProductRow>, sqlx::Error> {
    sqlx::query_as::<_, ProductRow>(
        r#"
        SELECT id, company_id, category_id, sku, barcode, name, unit,
               cost_price, sell_price, tax_inclusive, track_stock, is_active
        FROM products
        WHERE category_id = $1 AND company_id = $2 AND is_active = true
        ORDER BY name
        "#,
    )
    .bind(category_id)
    .bind(company_id)
    .fetch_all(pool)
    .await
}

pub async fn find_by_barcode(
    pool: &PgPool,
    company_id: Uuid,
    barcode: &str,
) -> Result<Option<ProductRow>, sqlx::Error> {
    sqlx::query_as::<_, ProductRow>(
        r#"
        SELECT id, company_id, category_id, sku, barcode, name, unit,
               cost_price, sell_price, tax_inclusive, track_stock, is_active
        FROM products
        WHERE barcode = $1 AND company_id = $2 AND is_active = true
        "#,
    )
    .bind(barcode)
    .bind(company_id)
    .fetch_optional(pool)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_product(
    pool: &PgPool,
    company_id: Uuid,
    category_id: Option<Uuid>,
    sku: &str,
    barcode: Option<&str>,
    name: &str,
    unit: &str,
    cost_price: Decimal,
    sell_price: Decimal,
    tax_inclusive: bool,
    track_stock: bool,
) -> Result<ProductRow, sqlx::Error> {
    sqlx::query_as::<_, ProductRow>(
        r#"
        INSERT INTO products (
            company_id, category_id, sku, barcode, name, unit,
            cost_price, sell_price, tax_inclusive, track_stock
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        RETURNING id, company_id, category_id, sku, barcode, name, unit,
                  cost_price, sell_price, tax_inclusive, track_stock, is_active
        "#,
    )
    .bind(company_id)
    .bind(category_id)
    .bind(sku)
    .bind(barcode)
    .bind(name)
    .bind(unit)
    .bind(cost_price)
    .bind(sell_price)
    .bind(tax_inclusive)
    .bind(track_stock)
    .fetch_one(pool)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn update_product(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    category_id: Option<Uuid>,
    name: &str,
    barcode: Option<&str>,
    unit: &str,
    cost_price: Decimal,
    sell_price: Decimal,
    tax_inclusive: bool,
    track_stock: bool,
) -> Result<Option<ProductRow>, sqlx::Error> {
    sqlx::query_as::<_, ProductRow>(
        r#"
        UPDATE products
        SET category_id = $1, name = $2, barcode = $3, unit = $4, cost_price = $5,
            sell_price = $6, tax_inclusive = $7, track_stock = $8, updated_at = now()
        WHERE id = $9 AND company_id = $10
        RETURNING id, company_id, category_id, sku, barcode, name, unit,
                  cost_price, sell_price, tax_inclusive, track_stock, is_active
        "#,
    )
    .bind(category_id)
    .bind(name)
    .bind(barcode)
    .bind(unit)
    .bind(cost_price)
    .bind(sell_price)
    .bind(tax_inclusive)
    .bind(track_stock)
    .bind(id)
    .bind(company_id)
    .fetch_optional(pool)
    .await
}

/// Soft delete — set is_active = false, BUKAN hapus baris, supaya histori
/// transaction_items (yang snapshot nama produk tapi masih reference product_id)
/// tetap valid dan tidak pernah terkena foreign key error.
pub async fn deactivate_product(pool: &PgPool, company_id: Uuid, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(r#"UPDATE products SET is_active = false WHERE id = $1 AND company_id = $2"#)
        .bind(id)
        .bind(company_id)
        .execute(pool)
        .await?;

    Ok(result.rows_affected() > 0)
}
