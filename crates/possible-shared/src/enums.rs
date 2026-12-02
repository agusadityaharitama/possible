//! Enum yang dipakai lintas layer (domain, db, api, frontend).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserRole {
    Owner,
    Admin,
    Supervisor,
    Cashier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransactionChannel {
    Offline,
    Online,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransactionStatus {
    Completed,
    Void,
    Refunded,
    Pending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentMethod {
    Cash,
    Qris,
    Debit,
    Credit,
    EwalletGopay,
    EwalletOvo,
    EwalletDana,
    EwalletShopeepay,
    Transfer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StockMovementType {
    PurchaseIn,
    SaleOut,
    Adjustment,
    TransferIn,
    TransferOut,
    ReturnIn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaxType {
    /// PPh Final UMKM 0.5% dari omzet bruto, maks. Rp 4,8 M/tahun (PP 23/2018, diubah PP 20/2026).
    /// Eligibility tergantung `LegalEntityType` + `registered_at` — lihat `possible-tax::pph`.
    UmkmFinal,
    /// Pengusaha Kena Pajak — PPN dengan tarif efektif 11% (basis 11/12 dari tarif statutori 12%)
    PpnPkp,
    /// Skema umum berbasis laba — PPh Badan 22%, dengan fasilitas Pasal 31E (11% efektif
    /// untuk porsi omzet <= Rp 4,8 M) jika omzet tahunan <= Rp 50 M.
    /// Wajib dipakai oleh PT/CV/firma/BUMDes yang terdaftar setelah 22 April 2026,
    /// atau yang sudah lewat masa transisi PP 20/2026.
    GeneralProfitBased,
}

/// Bentuk badan usaha — menentukan eligibility skema PPh Final UMKM 0.5%
/// sesuai PP 20/2026 (berlaku efektif 22 April 2026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegalEntityType {
    /// Orang Pribadi — bisa pakai PPh Final 0.5% tanpa batas waktu.
    Individual,
    /// Perseroan Perorangan (PT satu pendiri) — bisa pakai PPh Final 0.5% tanpa batas waktu,
    /// dengan beberapa pengecualian (lihat Pasal 57(2) PP 55/2022 jo. PP 20/2026).
    PerseroanPerorangan,
    /// PT biasa (bukan perseroan perorangan) — hanya bisa pakai final 0.5% jika terdaftar
    /// sebelum 22 April 2026, maksimal 3 tahun pajak dari tahun registrasi.
    Pt,
    /// CV — final 0.5% hanya jika terdaftar sebelum 22 April 2026, maks. 4 tahun dari registrasi.
    Cv,
    /// Firma — sama seperti CV.
    Firma,
    /// Koperasi — final 0.5% maks. 4 tahun pajak dari tahun registrasi (tanpa syarat tanggal cutoff).
    Koperasi,
    /// BUMDes/BUMDesma — sama seperti PT/CV: hanya jika terdaftar sebelum 22 April 2026.
    Bumdes,
}
