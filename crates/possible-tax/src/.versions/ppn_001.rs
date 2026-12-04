//! Kalkulasi PPN (Pajak Pertambahan Nilai).
//!
//! Untuk PKP (Pengusaha Kena Pajak):
//! - Jika harga jual SUDAH termasuk PPN (tax_inclusive): PPN = harga * (rate / (1 + rate))
//! - Jika harga jual BELUM termasuk PPN: PPN = harga * rate

use rust_decimal::Decimal;

use crate::decimal_rate;

#[derive(Debug, Clone, Copy)]
pub struct PpnResult {
    pub dpp: Decimal, // Dasar Pengenaan Pajak
    pub ppn_amount: Decimal,
    pub total_with_ppn: Decimal,
}

/// Hitung PPN dari harga yang SUDAH termasuk pajak (tax_inclusive = true).
/// Contoh: harga jual Rp 111.000, rate 11% -> DPP = 100.000, PPN = 11.000
pub fn calculate_ppn_from_inclusive(price_incl_tax: Decimal, rate: Decimal) -> PpnResult {
    let dpp = price_incl_tax / (Decimal::ONE + rate);
    let ppn_amount = price_incl_tax - dpp;

    PpnResult {
        dpp,
        ppn_amount,
        total_with_ppn: price_incl_tax,
    }
}

/// Hitung PPN dari harga yang BELUM termasuk pajak (tax_inclusive = false).
/// Contoh: harga jual Rp 100.000, rate 11% -> PPN = 11.000, total = 111.000
pub fn calculate_ppn_from_exclusive(price_excl_tax: Decimal, rate: Decimal) -> PpnResult {
    let ppn_amount = price_excl_tax * rate;

    PpnResult {
        dpp: price_excl_tax,
        ppn_amount,
        total_with_ppn: price_excl_tax + ppn_amount,
    }
}

/// Helper dengan rate default (11%) dari konstanta modul.
pub fn calculate_ppn_default(price: Decimal, tax_inclusive: bool) -> PpnResult {
    let rate = decimal_rate(crate::PPN_RATE_DEFAULT);
    if tax_inclusive {
        calculate_ppn_from_inclusive(price, rate)
    } else {
        calculate_ppn_from_exclusive(price, rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_ppn_inclusive() {
        let result = calculate_ppn_from_inclusive(dec!(111000), dec!(0.11));
        // DPP seharusnya mendekati 100_000, PPN mendekati 11_000
        assert!((result.dpp - dec!(100000)).abs() < dec!(1));
    }

    #[test]
    fn test_ppn_exclusive() {
        let result = calculate_ppn_from_exclusive(dec!(100000), dec!(0.11));
        assert_eq!(result.ppn_amount, dec!(11000));
        assert_eq!(result.total_with_ppn, dec!(111000));
    }
}
