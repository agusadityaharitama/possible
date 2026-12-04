//! Data Transfer Objects (DTO) untuk request/response API.
//! Struct di sini dipakai langsung oleh frontend Leptos (via WASM) dan backend Axum,
//! supaya validasi tipe konsisten di kedua sisi.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::enums::{PaymentMethod, TransactionChannel, TransactionStatus, UserRole};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub user: UserDto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserDto {
    pub id: Uuid,
    pub company_id: Uuid,
    pub outlet_id: Option<Uuid>,
    pub full_name: String,
    pub email: String,
    pub role: UserRole,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductDto {
    pub id: Uuid,
    pub category_id: Option<Uuid>,
    pub sku: String,
    pub barcode: Option<String>,
    pub name: String,
    pub unit: String,
    pub sell_price: Decimal,
    pub tax_inclusive: bool,
    pub track_stock: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTransactionRequest {
    /// Dibuat di client saat transaksi terjadi (termasuk saat offline) — kunci idempotency sync.
    pub client_generated_id: Uuid,
    pub outlet_id: Uuid,
    pub customer_id: Option<Uuid>,
    pub channel: TransactionChannel,
    pub items: Vec<CreateTransactionItemDto>,
    pub payments: Vec<CreateTransactionPaymentDto>,
    pub created_at_client: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTransactionItemDto {
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub quantity: Decimal,
    pub unit_price: Decimal,
    pub discount_amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTransactionPaymentDto {
    pub payment_method: PaymentMethod,
    pub amount: Decimal,
    pub reference_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionDto {
    pub id: Uuid,
    pub invoice_number: String,
    pub status: TransactionStatus,
    pub subtotal: Decimal,
    pub discount_total: Decimal,
    pub tax_total: Decimal,
    pub grand_total: Decimal,
    pub created_at_client: DateTime<Utc>,
}

/// Response generik untuk error API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
}
