//! Struct yang merepresentasikan row database (lewat `sqlx::FromRow`).
//! Berbeda dari DTO di `possible-shared` — ini 1:1 dengan kolom tabel.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct CompanyRow {
    pub id: Uuid,
    pub name: String,
    pub npwp: Option<String>,
    pub tax_type: String,
    pub is_pkp: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct UserRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub outlet_id: Option<Uuid>,
    pub full_name: String,
    pub email: String,
    pub password_hash: String,
    pub role: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, FromRow)]
pub struct ProductRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub category_id: Option<Uuid>,
    pub sku: String,
    pub barcode: Option<String>,
    pub name: String,
    pub unit: String,
    pub cost_price: Decimal,
    pub sell_price: Decimal,
    pub tax_inclusive: bool,
    pub track_stock: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, FromRow)]
pub struct TransactionRow {
    pub id: Uuid,
    pub client_generated_id: Uuid,
    pub company_id: Uuid,
    pub outlet_id: Uuid,
    pub cashier_id: Uuid,
    pub channel: String,
    pub invoice_number: String,
    pub status: String,
    pub subtotal: Decimal,
    pub discount_total: Decimal,
    pub tax_total: Decimal,
    pub grand_total: Decimal,
    pub created_at_client: DateTime<Utc>,
    pub synced_at: Option<DateTime<Utc>>,
}
