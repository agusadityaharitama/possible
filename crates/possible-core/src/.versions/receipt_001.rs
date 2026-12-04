//! Struktur data struk — representasi netral yang bisa dirender ke format
//! apa pun (HTML untuk window.print(), ESC/POS untuk thermal printer, atau PDF).
//! Dipisah dari rendering supaya logic "apa yang dicetak" tidak tercampur
//! dengan "bagaimana mencetaknya".

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ReceiptLine {
    pub product_name: String,
    pub quantity: Decimal,
    pub unit_price: Decimal,
    pub discount_amount: Decimal,
    pub line_total: Decimal,
}

#[derive(Debug, Clone)]
pub struct ReceiptPayment {
    pub method_label: String, // label siap tampil, misal "QRIS", "Tunai"
    pub amount: Decimal,
}

#[derive(Debug, Clone)]
pub struct Receipt {
    pub invoice_number: String,
    pub company_name: String,
    pub outlet_name: String,
    pub outlet_address: Option<String>,
    pub cashier_name: String,
    pub transaction_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub lines: Vec<ReceiptLine>,
    pub subtotal: Decimal,
    pub discount_total: Decimal,
    pub tax_total: Decimal,
    pub grand_total: Decimal,
    pub payments: Vec<ReceiptPayment>,
    /// Kembalian — hanya relevan untuk pembayaran tunai, None untuk non-cash.
    pub change_amount: Option<Decimal>,
    /// Catatan kaki (misal "Terima kasih", NPWP perusahaan untuk PKP, dll).
    pub footer_note: Option<String>,
}

impl Receipt {
    pub fn total_paid(&self) -> Decimal {
        self.payments.iter().map(|p| p.amount).sum()
    }
}
