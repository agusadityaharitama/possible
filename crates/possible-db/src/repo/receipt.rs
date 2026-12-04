//! Query gabungan untuk data struk — join transactions + transaction_items +
//! transaction_payments + outlets + companies + users, supaya frontend bisa
//! cetak struk dengan 1 request alih-alih berkali-kali.

use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use uuid::Uuid;

pub struct ReceiptLineData {
    pub product_name: String,
    pub quantity: Decimal,
    pub unit_price: Decimal,
    pub discount_amount: Decimal,
    pub line_total: Decimal,
}

pub struct ReceiptPaymentData {
    pub payment_method: String,
    pub amount: Decimal,
}

pub struct ReceiptData {
    pub invoice_number: String,
    pub company_name: String,
    pub outlet_name: String,
    pub outlet_address: Option<String>,
    pub cashier_name: String,
    pub transaction_id: Uuid,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub subtotal: Decimal,
    pub discount_total: Decimal,
    pub tax_total: Decimal,
    pub grand_total: Decimal,
    pub lines: Vec<ReceiptLineData>,
    pub payments: Vec<ReceiptPaymentData>,
}

pub async fn fetch_receipt_data(
    pool: &PgPool,
    company_id: Uuid,
    transaction_id: Uuid,
) -> Result<Option<ReceiptData>, sqlx::Error> {
    let header = sqlx::query(
        r#"
        SELECT
            t.invoice_number, t.created_at_client, t.subtotal, t.discount_total,
            t.tax_total, t.grand_total,
            c.name AS company_name,
            o.name AS outlet_name, o.address AS outlet_address,
            u.full_name AS cashier_name
        FROM transactions t
        JOIN companies c ON c.id = t.company_id
        JOIN outlets o ON o.id = t.outlet_id
        JOIN users u ON u.id = t.cashier_id
        WHERE t.id = $1 AND t.company_id = $2
        "#,
    )
    .bind(transaction_id)
    .bind(company_id)
    .fetch_optional(pool)
    .await?;

    // Item & pembayaran di bawah hanya diambil SETELAH header lolos filter
    // company_id di atas — transaksi milik company lain berhenti di sini.
    let header = match header {
        Some(h) => h,
        None => return Ok(None),
    };

    let item_rows = sqlx::query(
        r#"
        SELECT product_name_snapshot, quantity, unit_price, discount_amount, line_total
        FROM transaction_items
        WHERE transaction_id = $1
        "#,
    )
    .bind(transaction_id)
    .fetch_all(pool)
    .await?;

    let lines = item_rows
        .into_iter()
        .map(|r| ReceiptLineData {
            product_name: r.get("product_name_snapshot"),
            quantity: r.get("quantity"),
            unit_price: r.get("unit_price"),
            discount_amount: r.get("discount_amount"),
            line_total: r.get("line_total"),
        })
        .collect();

    let payment_rows = sqlx::query(
        r#"SELECT payment_method, amount FROM transaction_payments WHERE transaction_id = $1"#,
    )
    .bind(transaction_id)
    .fetch_all(pool)
    .await?;

    let payments = payment_rows
        .into_iter()
        .map(|r| ReceiptPaymentData {
            payment_method: r.get("payment_method"),
            amount: r.get("amount"),
        })
        .collect();

    Ok(Some(ReceiptData {
        invoice_number: header.get("invoice_number"),
        company_name: header.get("company_name"),
        outlet_name: header.get("outlet_name"),
        outlet_address: header.get("outlet_address"),
        cashier_name: header.get("cashier_name"),
        transaction_id,
        created_at: header.get("created_at_client"),
        subtotal: header.get("subtotal"),
        discount_total: header.get("discount_total"),
        tax_total: header.get("tax_total"),
        grand_total: header.get("grand_total"),
        lines,
        payments,
    }))
}
