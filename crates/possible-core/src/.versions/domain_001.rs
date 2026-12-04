//! Model domain inti — representasi bisnis murni, independen dari skema DB.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct Company {
    pub id: Uuid,
    pub name: String,
    pub npwp: Option<String>,
    pub is_pkp: bool,
}

#[derive(Debug, Clone)]
pub struct Product {
    pub id: Uuid,
    pub company_id: Uuid,
    pub sku: String,
    pub name: String,
    pub sell_price: Decimal,
    pub tax_inclusive: bool,
    pub track_stock: bool,
}

/// Satu item dalam keranjang belanja kasir, sebelum dipersist sebagai transaksi.
#[derive(Debug, Clone)]
pub struct CartLine {
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub quantity: Decimal,
    pub unit_price: Decimal,
    pub discount_amount: Decimal,
}

impl CartLine {
    /// Total baris setelah diskon, sebelum pajak.
    pub fn line_subtotal(&self) -> Decimal {
        (self.unit_price * self.quantity) - self.discount_amount
    }
}

/// Representasi keranjang transaksi yang sedang berjalan di kasir.
#[derive(Debug, Clone, Default)]
pub struct Cart {
    pub lines: Vec<CartLine>,
}

impl Cart {
    pub fn subtotal(&self) -> Decimal {
        self.lines.iter().map(|l| l.line_subtotal()).sum()
    }
}

#[derive(Debug, Clone)]
pub struct Transaction {
    pub id: Uuid,
    pub client_generated_id: Uuid,
    pub company_id: Uuid,
    pub outlet_id: Uuid,
    pub subtotal: Decimal,
    pub discount_total: Decimal,
    pub tax_total: Decimal,
    pub grand_total: Decimal,
    pub created_at_client: DateTime<Utc>,
}
