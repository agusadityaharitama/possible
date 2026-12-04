//! Trait generik yang harus diimplementasikan setiap payment gateway provider.
//! Dirancang supaya business logic di possible-api (create_transaction, dll)
//! tidak perlu tahu provider mana yang dipakai.

use async_trait::async_trait;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::PaymentError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChargeMethod {
    Qris,
    /// Virtual Account — transfer bank dengan nomor VA unik.
    VirtualAccount,
    /// EDC fisik yang terhubung ke gateway (bukan akses hardware langsung —
    /// gateway yang mengelola komunikasi ke terminal EDC).
    Edc,
}

#[derive(Debug, Clone)]
pub struct CreateChargeRequest {
    /// Reference ID kita sendiri (biasanya transaction_id atau client_generated_id)
    /// — dikirim ke gateway sebagai external_id, dipakai untuk mencocokkan
    /// webhook balik ke transaksi yang benar.
    pub reference_id: Uuid,
    pub method: ChargeMethod,
    pub amount: Decimal,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct ChargeResult {
    /// ID charge dari sisi gateway (BUKAN reference_id kita) — simpan ini
    /// untuk query status atau rekonsiliasi manual jika webhook tidak sampai.
    pub gateway_charge_id: String,
    /// Untuk QRIS: string QR yang di-render jadi gambar di UI kasir.
    /// Untuk VA: nomor virtual account. Untuk EDC: biasanya None (instruksi
    /// muncul di layar EDC itu sendiri, bukan dari respons API ini).
    pub payment_instruction: Option<String>,
    pub status: ChargeStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChargeStatus {
    Pending,
    Succeeded,
    Failed,
    Expired,
}

#[derive(Debug, Clone)]
pub struct WebhookEvent {
    pub gateway_charge_id: String,
    pub reference_id: Option<Uuid>,
    pub status: ChargeStatus,
    pub raw_payload: serde_json::Value,
}

#[async_trait]
pub trait PaymentGateway: Send + Sync {
    /// Buat charge baru di gateway (misal generate QRIS code).
    async fn create_charge(&self, req: CreateChargeRequest) -> Result<ChargeResult, PaymentError>;

    /// Verifikasi signature webhook DAN parse payload jadi WebhookEvent.
    /// WAJIB verifikasi signature SEBELUM parse — payload tidak terverifikasi
    /// tidak boleh dipercaya untuk update status transaksi (lihat implementasi
    /// xendit.rs untuk detail HMAC verification).
    fn verify_and_parse_webhook(
        &self,
        raw_body: &[u8],
        signature_header: &str,
    ) -> Result<WebhookEvent, PaymentError>;

    /// Query status charge langsung ke gateway — dipakai untuk rekonsiliasi
    /// manual jika webhook diduga tidak sampai (misal setelah downtime).
    async fn get_charge_status(&self, gateway_charge_id: &str) -> Result<ChargeStatus, PaymentError>;
}
