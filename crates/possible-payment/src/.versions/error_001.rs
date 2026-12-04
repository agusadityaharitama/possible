use thiserror::Error;

#[derive(Debug, Error)]
pub enum PaymentError {
    #[error("gagal menghubungi payment gateway: {0}")]
    GatewayUnreachable(String),
    #[error("payment gateway menolak request: {0}")]
    GatewayRejected(String),
    #[error("gagal parse respons payment gateway: {0}")]
    ParseError(String),
    #[error("signature webhook tidak valid — kemungkinan bukan dari gateway asli")]
    InvalidWebhookSignature,
    #[error("konfigurasi payment gateway tidak lengkap: {0}")]
    ConfigError(String),
}
