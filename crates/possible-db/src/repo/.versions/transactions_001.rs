use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

use crate::models::TransactionRow;

/// Insert transaksi baru. Memanfaatkan UNIQUE (company_id, client_generated_id)
/// di DB untuk idempotency — jika client retry sync transaksi yang sama,
/// insert ini akan gagal dengan constraint violation dan harus di-handle sebagai "sudah tersimpan".
pub async fn insert_transaction(
    pool: &PgPool,
    client_generated_id: Uuid,
    company_id: Uuid,
    outlet_id: Uuid,
    cashier_id: Uuid,
    channel: &str,
    invoice_number: &str,
    subtotal: Decimal,
    discount_total: Decimal,
    tax_total: Decimal,
    grand_total: Decimal,
    created_at_client: chrono::DateTime<chrono::Utc>,
) -> Result<TransactionRow, sqlx::Error> {
    sqlx::query_as::<_, TransactionRow>(
        r#"
        INSERT INTO transactions (
            client_generated_id, company_id, outlet_id, cashier_id, channel,
            invoice_number, subtotal, discount_total, tax_total, grand_total,
            created_at_client, synced_at
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, now())
        RETURNING id, client_generated_id, company_id, outlet_id, cashier_id,
                  channel, invoice_number, status, subtotal, discount_total,
                  tax_total, grand_total, created_at_client, synced_at
        "#,
    )
    .bind(client_generated_id)
    .bind(company_id)
    .bind(outlet_id)
    .bind(cashier_id)
    .bind(channel)
    .bind(invoice_number)
    .bind(subtotal)
    .bind(discount_total)
    .bind(tax_total)
    .bind(grand_total)
    .bind(created_at_client)
    .fetch_one(pool)
    .await
}

pub async fn find_by_client_generated_id(
    pool: &PgPool,
    company_id: Uuid,
    client_generated_id: Uuid,
) -> Result<Option<TransactionRow>, sqlx::Error> {
    sqlx::query_as::<_, TransactionRow>(
        r#"
        SELECT id, client_generated_id, company_id, outlet_id, cashier_id,
               channel, invoice_number, status, subtotal, discount_total,
               tax_total, grand_total, created_at_client, synced_at
        FROM transactions
        WHERE company_id = $1 AND client_generated_id = $2
        "#,
    )
    .bind(company_id)
    .bind(client_generated_id)
    .fetch_optional(pool)
    .await
}
