use rust_decimal::Decimal;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

/// Insert satu baris transaction_items. Dipanggil di dalam DB transaction yang
/// sama dengan insert_transaction (butuh &mut PgConnection, bukan &PgPool, supaya
/// konsisten dalam satu atomic transaction).
#[allow(clippy::too_many_arguments)]
pub async fn insert_transaction_item(
    conn: &mut PgConnection,
    transaction_id: Uuid,
    product_id: Uuid,
    variant_id: Option<Uuid>,
    product_name_snapshot: &str,
    quantity: Decimal,
    unit_price: Decimal,
    discount_amount: Decimal,
    tax_amount: Decimal,
    line_total: Decimal,
) -> Result<Uuid, sqlx::Error> {
    let row = sqlx::query(
        r#"
        INSERT INTO transaction_items (
            transaction_id, product_id, variant_id, product_name_snapshot,
            quantity, unit_price, discount_amount, tax_amount, line_total
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        RETURNING id
        "#,
    )
    .bind(transaction_id)
    .bind(product_id)
    .bind(variant_id)
    .bind(product_name_snapshot)
    .bind(quantity)
    .bind(unit_price)
    .bind(discount_amount)
    .bind(tax_amount)
    .bind(line_total)
    .fetch_one(&mut *conn)
    .await?;

    Ok(row.get("id"))
}

pub async fn insert_transaction_payment(
    conn: &mut PgConnection,
    transaction_id: Uuid,
    payment_method: &str,
    amount: Decimal,
    reference_number: Option<&str>,
) -> Result<Uuid, sqlx::Error> {
    let row = sqlx::query(
        r#"
        INSERT INTO transaction_payments (transaction_id, payment_method, amount, reference_number)
        VALUES ($1, $2, $3, $4)
        RETURNING id
        "#,
    )
    .bind(transaction_id)
    .bind(payment_method)
    .bind(amount)
    .bind(reference_number)
    .fetch_one(&mut *conn)
    .await?;

    Ok(row.get("id"))
}
