use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PaymentChargeRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub outlet_id: Uuid,
    pub transaction_id: Option<Uuid>,
    pub gateway_provider: String,
    pub gateway_charge_id: String,
    pub charge_method: String,
    pub amount: Decimal,
    pub status: String,
    pub payment_instruction: Option<String>,
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_payment_charge(
    pool: &PgPool,
    company_id: Uuid,
    outlet_id: Uuid,
    gateway_provider: &str,
    gateway_charge_id: &str,
    charge_method: &str,
    amount: Decimal,
    status: &str,
    payment_instruction: Option<&str>,
) -> Result<PaymentChargeRow, sqlx::Error> {
    sqlx::query_as::<_, PaymentChargeRow>(
        r#"
        INSERT INTO payment_charges (
            company_id, outlet_id, gateway_provider, gateway_charge_id,
            charge_method, amount, status, payment_instruction
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING id, company_id, outlet_id, transaction_id, gateway_provider,
                  gateway_charge_id, charge_method, amount, status, payment_instruction
        "#,
    )
    .bind(company_id)
    .bind(outlet_id)
    .bind(gateway_provider)
    .bind(gateway_charge_id)
    .bind(charge_method)
    .bind(amount)
    .bind(status)
    .bind(payment_instruction)
    .fetch_one(pool)
    .await
}

/// Dipanggil dari webhook handler — update status berdasarkan gateway_charge_id
/// (BUKAN id internal kita, karena webhook hanya tahu ID dari sisi gateway).
/// Menyimpan raw payload untuk audit/debug jika ada dispute.
pub async fn update_charge_status_by_gateway_id(
    pool: &PgPool,
    gateway_provider: &str,
    gateway_charge_id: &str,
    new_status: &str,
    raw_payload: &serde_json::Value,
) -> Result<Option<PaymentChargeRow>, sqlx::Error> {
    sqlx::query_as::<_, PaymentChargeRow>(
        r#"
        UPDATE payment_charges
        SET status = $1, raw_webhook_payload = $2, updated_at = now()
        WHERE gateway_provider = $3 AND gateway_charge_id = $4
        RETURNING id, company_id, outlet_id, transaction_id, gateway_provider,
                  gateway_charge_id, charge_method, amount, status, payment_instruction
        "#,
    )
    .bind(new_status)
    .bind(raw_payload)
    .bind(gateway_provider)
    .bind(gateway_charge_id)
    .fetch_optional(pool)
    .await
}

pub async fn find_charge_by_id(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<PaymentChargeRow>, sqlx::Error> {
    sqlx::query_as::<_, PaymentChargeRow>(
        r#"
        SELECT id, company_id, outlet_id, transaction_id, gateway_provider,
               gateway_charge_id, charge_method, amount, status, payment_instruction
        FROM payment_charges
        WHERE id = $1 AND company_id = $2
        "#,
    )
    .bind(id)
    .bind(company_id)
    .fetch_optional(pool)
    .await
}

/// Link charge ke transaction_id setelah transaksi dibuat — dipanggil dari
/// alur checkout QRIS (lihat TODO desain lengkap di routes/payments.rs).
pub async fn link_charge_to_transaction(
    pool: &PgPool,
    company_id: Uuid,
    charge_id: Uuid,
    transaction_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(r#"UPDATE payment_charges SET transaction_id = $1 WHERE id = $2 AND company_id = $3"#)
        .bind(transaction_id)
        .bind(charge_id)
        .bind(company_id)
        .execute(pool)
        .await?;
    Ok(())
}
