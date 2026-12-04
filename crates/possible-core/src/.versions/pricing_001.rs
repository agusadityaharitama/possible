//! Logic kalkulasi harga, diskon, dan pajak di level item/transaksi.
//! Modul pajak Indonesia yang lebih detail (PPN/PPh) ada di crate `possible-tax`;
//! di sini hanya logic umum menggabungkan subtotal + pajak dari `possible-tax`.

use rust_decimal::Decimal;

use crate::domain::Cart;

#[derive(Debug, Clone)]
pub struct PriceBreakdown {
    pub subtotal: Decimal,
    pub discount_total: Decimal,
    pub tax_total: Decimal,
    pub grand_total: Decimal,
}

/// Hitung breakdown harga untuk satu cart, dengan tax_total yang sudah dihitung
/// eksternal (lewat `possible-tax`) dan diinjeksi di sini.
pub fn calculate_breakdown(cart: &Cart, tax_total: Decimal) -> PriceBreakdown {
    let subtotal = cart.subtotal();
    let discount_total: Decimal = cart.lines.iter().map(|l| l.discount_amount).sum();
    let grand_total = subtotal + tax_total;

    PriceBreakdown {
        subtotal,
        discount_total,
        tax_total,
        grand_total,
    }
}
