//! Logic kalkulasi harga, diskon, dan pajak di level item/transaksi.
//! Modul pajak Indonesia yang lebih detail (PPN/PPh) ada di crate `possible-tax`;
//! di sini hanya logic umum menggabungkan subtotal + pajak dari `possible-tax`.

use rust_decimal::Decimal;

use crate::domain::Cart;
use crate::errors::CoreError;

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

/// Validasi total pembayaran sama dengan grand total transaksi.
/// Dipakai sebelum transaksi disimpan — mencegah transaksi tersimpan dengan
/// pembayaran yang kurang/lebih dari total yang harus dibayar.
///
/// Toleransi kecil (1 rupiah) diperbolehkan untuk mengakomodasi pembulatan
/// desimal dari kalkulasi pajak bertingkat — TIDAK untuk menutupi bug,
/// jadi nilainya sengaja dibuat sangat kecil.
pub fn validate_payment_total(total_paid: Decimal, grand_total: Decimal) -> Result<(), CoreError> {
    let tolerance = Decimal::new(1, 0); // Rp 1
    let diff = (total_paid - grand_total).abs();

    if diff > tolerance {
        return Err(CoreError::PaymentMismatch {
            paid: total_paid,
            expected: grand_total,
        });
    }

    Ok(())
}
