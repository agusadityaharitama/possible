use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("stock tidak cukup: tersedia {available}, dibutuhkan {requested}")]
    InsufficientStock {
        available: rust_decimal::Decimal,
        requested: rust_decimal::Decimal,
    },

    #[error("produk tidak ditemukan: {0}")]
    ProductNotFound(uuid::Uuid),

    #[error("transaksi tidak valid: {0}")]
    InvalidTransaction(String),

    #[error("total pembayaran tidak sesuai: dibayar {paid}, total {expected}")]
    PaymentMismatch {
        paid: rust_decimal::Decimal,
        expected: rust_decimal::Decimal,
    },
}
