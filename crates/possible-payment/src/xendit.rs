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
    /// Kode bank default untuk Virtual Account (misal "BCA", "BNI", "MANDIRI") —
    /// HANYA bank yang sudah diaktifkan untuk akun Xendit merchant ini yang akan
    /// berhasil; bank lain akan ditolak gateway (lihat GatewayRejected). TODO:
    /// jadikan ini pilihan per-transaksi (dari UI kasir) bukan satu default tetap
    /// per instance gateway, kalau nanti perlu dukung multi-bank sekaligus.
    default_va_bank_code: String,
}

impl XenditGateway {
    pub fn new(api_key: String, webhook_verification_token: String) -> Self {
        Self {
            api_key,
            webhook_verification_token,
            http_client: reqwest::Client::new(),
            base_url: "https://api.xendit.co".to_string(),
            default_va_bank_code: "BCA".to_string(),
        }
    }

    /// Override bank default VA — dipanggil dari state.rs saat setup gateway
    /// jika merchant ingin bank lain selain BCA (TERGANTUNG bank apa yang
    /// sudah diaktifkan Xendit untuk akun mereka, TIDAK semua bank otomatis aktif).
    pub fn with_va_bank_code(mut self, bank_code: impl Into<String>) -> Self {
        self.default_va_bank_code = bank_code.into();
        self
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

#[derive(Debug, Deserialize, Serialize)]
struct XenditQrWebhookPayload {
    event: String,
    data: XenditQrWebhookData,
}

#[derive(Debug, Deserialize, Serialize)]
struct XenditQrWebhookData {
    id: String,
    reference_id: String,
    status: String,
}

// --- Virtual Account ---
// Endpoint: POST /callback_virtual_accounts (produk "Fixed VA" Xendit).
// Field request/response diverifikasi dari dokumentasi SDK resmi Xendit
// (xendit-go, struct VirtualAccount) — BUKAN tebakan, karena field VA Xendit
// tidak sama persis pola camelCase/snake_case-nya dengan QR Code API.

#[derive(Debug, Serialize)]
struct XenditCreateVaRequest {
    external_id: String,
    bank_code: String,
    name: String,
    is_closed: bool,
    expected_amount: f64,
}

#[derive(Debug, Deserialize)]
struct XenditVaResponse {
    id: String,
    bank_code: String,
    account_number: String,
    status: String,
}

/// Payload webhook VA ("virtual account paid callback") — struktur FLAT,
/// BEDA dari webhook QRIS yang nested {event, data}. Xendit TIDAK mengirim
/// field `status` eksplisit di sini — webhook ini HANYA dikirim saat VA
/// sudah dibayar, jadi statusnya otomatis Succeeded begitu payload ini valid.
#[derive(Debug, Deserialize, Serialize)]
struct XenditVaWebhookPayload {
    id: String,
    external_id: String,
    bank_code: String,
    account_number: String,
    amount: f64,
}

#[async_trait]
impl PaymentGateway for XenditGateway {
    async fn create_charge(&self, req: CreateChargeRequest) -> Result<ChargeResult, PaymentError> {
        match req.method {
            ChargeMethod::Qris => self.create_qris_charge(req).await,
            ChargeMethod::VirtualAccount => self.create_virtual_account_charge(req).await,
            ChargeMethod::Edc => Err(PaymentError::ConfigError(
                "EDC fisik TIDAK didukung Xendit — Xendit tidak punya produk API standar \
                 untuk terminal EDC fisik (beda dari QRIS/VA yang murni API). EDC fisik \
                 biasanya terintegrasi LANGSUNG ke bank/penyedia mesin EDC itu sendiri, \
                 di luar payment gateway online seperti Xendit. Opsi kalau tetap perlu EDC \
                 fisik: (1) terima pembayaran EDC di luar sistem POSsible lalu catat manual \
                 sebagai metode 'cash-equivalent' di transaksi, atau (2) integrasikan \
                 langsung ke API bank/vendor EDC spesifik (butuh evaluasi terpisah per \
                 vendor, BUKAN sesuatu yang XenditGateway generik ini bisa cakup)."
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

        // Xendit mengirim JENIS webhook berbeda ke URL callback yang SAMA (QRIS,
        // VA, dll semua bisa masuk ke satu endpoint) — bedakan dari STRUKTUR payload,
        // bukan dari URL/header terpisah. Payload QRIS punya field top-level "event"
        // dan "data" (nested); payload VA tidak punya "event" sama sekali (flat).
        // Coba parse sebagai QRIS dulu (format lebih spesifik/ketat), baru fallback ke VA.
        if let Ok(qris_payload) = serde_json::from_slice::<XenditQrWebhookPayload>(raw_body) {
            return Ok(Self::parse_qris_webhook(qris_payload));
        }

        let va_payload: XenditVaWebhookPayload = serde_json::from_slice(raw_body)
            .map_err(|e| PaymentError::ParseError(format!(
                "Payload webhook tidak cocok format QRIS maupun VA yang dikenal: {e}"
            )))?;

        Ok(WebhookEvent {
            gateway_charge_id: va_payload.id.clone(),
            reference_id: Uuid::parse_str(&va_payload.external_id).ok(),
            // Webhook VA Xendit HANYA dikirim untuk event "paid" — tidak ada
            // varian gagal/expired terkirim lewat jalur ini (VA yang tidak
            // dibayar cukup "tidak pernah ada webhook", bukan webhook berisi
            // status gagal). Jadi begitu payload ini valid, statusnya PASTI Succeeded.
            status: ChargeStatus::Succeeded,
            raw_payload: serde_json::to_value(&va_payload).unwrap_or_default(),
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
    fn parse_qris_webhook(payload: XenditQrWebhookPayload) -> WebhookEvent {
        let reference_id = Uuid::parse_str(&payload.data.reference_id).ok();

        let status = match payload.data.status.as_str() {
            "SUCCEEDED" | "COMPLETED" => ChargeStatus::Succeeded,
            "FAILED" => ChargeStatus::Failed,
            "EXPIRED" => ChargeStatus::Expired,
            _ => ChargeStatus::Pending,
        };

        // Serialize SEBELUM payload.data.id di-move ke WebhookEvent di bawah.
        let raw_payload = serde_json::to_value(&payload).unwrap_or_default();
        WebhookEvent {
            gateway_charge_id: payload.data.id,
            reference_id,
            status,
            raw_payload,
        }
    }
}

impl XenditGateway {
    async fn create_virtual_account_charge(&self, req: CreateChargeRequest) -> Result<ChargeResult, PaymentError> {
        let url = format!("{}/callback_virtual_accounts", self.base_url);

        let body = XenditCreateVaRequest {
            external_id: req.reference_id.to_string(),
            bank_code: self.default_va_bank_code.clone(),
            name: "POSsible".to_string(),
            // true = "closed" VA: HARUS dibayar PERSIS sebesar expected_amount
            // (bukan "open" VA yang terima nominal berapapun) — sesuai kasus
            // pembayaran POS, nominal transaksi sudah pasti sebelum dibuat.
            is_closed: true,
            expected_amount: decimal_to_f64(req.amount),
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
            let body = response.text().await.unwrap_or_default();
            return Err(PaymentError::GatewayRejected(body));
        }

        let parsed: XenditVaResponse = response
            .json()
            .await
            .map_err(|e| PaymentError::ParseError(e.to_string()))?;

        Ok(ChargeResult {
            gateway_charge_id: parsed.id,
            // String manusiawi (BUKAN JSON terstruktur) — konsisten dengan
            // kontrak payment_instruction yang sudah ada: ditampilkan LANGSUNG
            // ke kasir di UI (lihat ChargeDto di possible-shared), jadi harus
            // berupa teks siap-baca, bukan sesuatu yang perlu di-parse ulang.
            payment_instruction: Some(format!(
                "Transfer Virtual Account {} ke nomor: {}",
                parsed.bank_code, parsed.account_number
            )),
            status: match parsed.status.as_str() {
                "PENDING" | "ACTIVE" => ChargeStatus::Pending,
                _ => ChargeStatus::Pending,
            },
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
