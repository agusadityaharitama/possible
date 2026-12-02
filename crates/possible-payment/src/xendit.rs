//! Implementasi PaymentGateway untuk Xendit.
//! Dokumentasi API: https://developers.xendit.co/
//!
//! Dua produk Xendit yang dipakai di sini:
//! - QR Code API (untuk QRIS)
//! - Webhook signature verification via header `x-callback-token` (token
//!   statis dari dashboard Xendit, BUKAN HMAC dinamis seperti beberapa
//!   gateway lain — lihat verify_and_parse_webhook untuk detail)

use async_trait::async_trait;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::gateway::{ChargeMethod, ChargeResult, ChargeStatus, CreateChargeRequest, PaymentGateway, WebhookEvent};
use crate::PaymentError;

pub struct XenditGateway {
    api_key: String,
    /// Token verifikasi webhook — didapat dari Xendit Dashboard > Callbacks,
    /// BUKAN rahasia yang sama dengan api_key. Dibandingkan string-exact
    /// dengan header `x-callback-token` pada setiap webhook masuk.
    webhook_verification_token: String,
    http_client: reqwest::Client,
    base_url: String,
}

impl XenditGateway {
    pub fn new(api_key: String, webhook_verification_token: String) -> Self {
        Self {
            api_key,
            webhook_verification_token,
            http_client: reqwest::Client::new(),
            base_url: "https://api.xendit.co".to_string(),
        }
    }

    /// Xendit pakai HTTP Basic Auth dengan api_key sebagai username, password kosong.
    fn auth_header_value(&self) -> String {
        use base64::Engine;
        let credentials = format!("{}:", self.api_key);
        format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(credentials)
        )
    }
}

#[derive(Debug, Serialize)]
struct XenditQrCodeRequest {
    reference_id: String,
    #[serde(rename = "type")]
    qr_type: String, // "DYNAMIC"
    currency: String,
    amount: f64,
}

#[derive(Debug, Deserialize)]
struct XenditQrCodeResponse {
    id: String,
    qr_string: String,
    status: String,
}

#[derive(Debug, Deserialize)]
struct XenditQrWebhookPayload {
    event: String,
    data: XenditQrWebhookData,
}

#[derive(Debug, Deserialize)]
struct XenditQrWebhookData {
    id: String,
    reference_id: String,
    status: String,
}

#[async_trait]
impl PaymentGateway for XenditGateway {
    async fn create_charge(&self, req: CreateChargeRequest) -> Result<ChargeResult, PaymentError> {
        match req.method {
            ChargeMethod::Qris => self.create_qris_charge(req).await,
            ChargeMethod::VirtualAccount => Err(PaymentError::ConfigError(
                "Virtual Account belum diimplementasi di XenditGateway — TODO".to_string(),
            )),
            ChargeMethod::Edc => Err(PaymentError::ConfigError(
                "EDC fisik via Xendit butuh produk terpisah (Xendit tidak punya EDC API \
                 standar seperti QRIS) — biasanya EDC vendor lain (misal bank) yang \
                 terintegrasi langsung, TODO: evaluasi provider EDC spesifik jika dibutuhkan"
                    .to_string(),
            )),
        }
    }

    fn verify_and_parse_webhook(
        &self,
        raw_body: &[u8],
        signature_header: &str,
    ) -> Result<WebhookEvent, PaymentError> {
        // Xendit webhook verification: bandingkan x-callback-token header dengan
        // token yang didaftarkan di dashboard. INI BUKAN HMAC — perbandingan
        // string langsung. WAJIB constant-time comparison untuk hindari timing
        // attack (meski risikonya kecil untuk token sepanjang ini, tetap best practice).
        if !constant_time_eq(signature_header.as_bytes(), self.webhook_verification_token.as_bytes()) {
            return Err(PaymentError::InvalidWebhookSignature);
        }

        let payload: XenditQrWebhookPayload = serde_json::from_slice(raw_body)
            .map_err(|e| PaymentError::ParseError(e.to_string()))?;

        let reference_id = Uuid::parse_str(&payload.data.reference_id).ok();

        let status = match payload.data.status.as_str() {
            "SUCCEEDED" | "COMPLETED" => ChargeStatus::Succeeded,
            "FAILED" => ChargeStatus::Failed,
            "EXPIRED" => ChargeStatus::Expired,
            _ => ChargeStatus::Pending,
        };

        Ok(WebhookEvent {
            gateway_charge_id: payload.data.id,
            reference_id,
            status,
            raw_payload: serde_json::to_value(&payload).unwrap_or_default(),
        })
    }

    async fn get_charge_status(&self, gateway_charge_id: &str) -> Result<ChargeStatus, PaymentError> {
        let url = format!("{}/qr_codes/{}", self.base_url, gateway_charge_id);

        let response = self
            .http_client
            .get(&url)
            .header("Authorization", self.auth_header_value())
            .send()
            .await
            .map_err(|e| PaymentError::GatewayUnreachable(e.to_string()))?;

        if !response.status().is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(PaymentError::GatewayRejected(body));
        }

        let parsed: XenditQrCodeResponse = response
            .json()
            .await
            .map_err(|e| PaymentError::ParseError(e.to_string()))?;

        Ok(match parsed.status.as_str() {
            "ACTIVE" => ChargeStatus::Pending,
            "COMPLETED" => ChargeStatus::Succeeded,
            "EXPIRED" => ChargeStatus::Expired,
            _ => ChargeStatus::Failed,
        })
    }
}

impl XenditGateway {
    async fn create_qris_charge(&self, req: CreateChargeRequest) -> Result<ChargeResult, PaymentError> {
        let url = format!("{}/qr_codes", self.base_url);

        let body = XenditQrCodeRequest {
            reference_id: req.reference_id.to_string(),
            qr_type: "DYNAMIC".to_string(),
            currency: "IDR".to_string(),
            amount: decimal_to_f64(req.amount),
        };

        let response = self
            .http_client
            .post(&url)
            .header("Authorization", self.auth_header_value())
            .json(&body)
            .send()
            .await
            .map_err(|e| PaymentError::GatewayUnreachable(e.to_string()))?;

        if !response.status().is_success() {
            let error_body = response.text().await.unwrap_or_default();
            return Err(PaymentError::GatewayRejected(error_body));
        }

        let parsed: XenditQrCodeResponse = response
            .json()
            .await
            .map_err(|e| PaymentError::ParseError(e.to_string()))?;

        Ok(ChargeResult {
            gateway_charge_id: parsed.id,
            payment_instruction: Some(parsed.qr_string),
            status: match parsed.status.as_str() {
                "ACTIVE" => ChargeStatus::Pending,
                "COMPLETED" => ChargeStatus::Succeeded,
                _ => ChargeStatus::Pending,
            },
        })
    }
}

/// Konversi Decimal ke f64 untuk serialisasi JSON — Xendit API menerima
/// amount sebagai number, bukan string. Rupiah tidak punya sub-unit desimal
/// signifikan untuk QRIS (selalu bulat), jadi presisi float tidak jadi masalah
/// praktis di sini, TAPI tetap dicatat sebagai potensi risiko floating point
/// jika suatu saat API Xendit berubah butuh presisi desimal.
fn decimal_to_f64(d: Decimal) -> f64 {
    use std::str::FromStr;
    f64::from_str(&d.to_string()).unwrap_or(0.0)
}

/// Constant-time string comparison — mencegah timing attack saat verifikasi
/// webhook token (perbedaan waktu eksekusi bisa jadi sinyal brute-force).
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut result = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        result |= x ^ y;
    }
    result == 0
}
