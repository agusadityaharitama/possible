//! Endpoint payment gateway (fitur #9) — create charge (QRIS) dan webhook
//! handler untuk callback dari Xendit.
//!
//! DESAIN ALUR (penting, berbeda dari flow transaksi cash/EDC fisik biasa):
//! 1. Kasir pilih QRIS di UI → frontend panggil POST /api/v1/payments/charges
//!    (BELUM create transaction) → dapat QR code untuk ditampilkan ke pelanggan.
//! 2. Pelanggan scan & bayar lewat app e-wallet mereka.
//! 3. Xendit kirim webhook ke POST /api/v1/payments/webhooks/xendit (endpoint
//!    PUBLIK, tidak lewat tenant_resolver JWT — verifikasi via signature token).
//! 4. Webhook handler update payment_charges.status = 'succeeded'.
//! 5. Frontend POLLING status charge (GET /api/v1/payments/charges/:id) sampai
//!    'succeeded', BARU memanggil POST /api/v1/transactions dengan
//!    payment_method = 'qris' dan reference_number = gateway_charge_id.
//!
//! TODO: langkah 5 (polling) belum diimplementasi di frontend — perlu
//! komponen UI baru untuk tampilkan QR + polling, cukup besar untuk task
//! terpisah. Endpoint di sini menyediakan backend-nya saja.

use axum::body::Bytes;
use axum::extract::{Extension, Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use possible_payment::{ChargeMethod, ChargeStatus, CreateChargeRequest, PaymentGateway};
use possible_shared::{ApiError, ChargeDto, CreateChargeApiRequest};
use uuid::Uuid;

use crate::middleware::TenantContext;
use crate::state::AppState;
use crate::tenant_guard::ensure_outlet;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/charges", post(create_charge))
        .route("/charges/:id", get(get_charge_status))
}

/// Router TERPISAH untuk webhook — endpoint ini PUBLIK (tidak lewat
/// tenant_resolver), karena Xendit tidak punya JWT kita. Keamanan dijaga
/// lewat verifikasi token di gateway.verify_and_parse_webhook(), BUKAN
/// lewat auth middleware biasa.
pub fn webhook_router() -> Router<AppState> {
    Router::new().route("/xendit", post(xendit_webhook))
}

fn to_err(code: &str, msg: impl Into<String>) -> Json<ApiError> {
    Json(ApiError {
        code: code.to_string(),
        message: msg.into(),
    })
}

fn to_dto(row: possible_db::repo::payment_charges::PaymentChargeRow) -> ChargeDto {
    ChargeDto {
        id: row.id,
        gateway_charge_id: row.gateway_charge_id,
        charge_method: row.charge_method,
        amount: row.amount,
        status: row.status,
        payment_instruction: row.payment_instruction,
    }
}

/// POST /api/v1/payments/charges — generate QRIS (atau metode lain di masa
/// depan) untuk dibayar pelanggan SEBELUM transaction dibuat.
async fn create_charge(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<CreateChargeApiRequest>,
) -> Result<Json<ChargeDto>, Json<ApiError>> {
    let method = match req.method.as_str() {
        "qris" => ChargeMethod::Qris,
        "virtual_account" => ChargeMethod::VirtualAccount,
        "edc" => ChargeMethod::Edc,
        other => {
            return Err(to_err(
                "validation_error",
                format!("Metode pembayaran '{other}' tidak dikenal"),
            ))
        }
    };

    // Cek outlet SEBELUM memanggil gateway — jangan sampai charge sungguhan
    // terbuat di Xendit untuk outlet milik company lain.
    ensure_outlet(&state.pool, ctx.company_id, req.outlet_id).await?;

    // reference_id yang dikirim ke gateway adalah UUID baru (bukan transaction_id,
    // karena transaction belum dibuat di titik ini) — dipakai gateway sebagai
    // identitas charge, kita simpan hasilnya (gateway_charge_id) untuk query balik.
    let reference_id = Uuid::new_v4();

    let charge_result = state
        .payment_gateway
        .create_charge(CreateChargeRequest {
            reference_id,
            method,
            amount: req.amount,
            description: "Pembayaran POSsible".to_string(),
        })
        .await
        .map_err(|e| to_err("payment_gateway_error", e.to_string()))?;

    let status_str = charge_status_to_str(charge_result.status);

    let row = possible_db::repo::payment_charges::insert_payment_charge(
        &state.pool,
        ctx.company_id,
        req.outlet_id,
        "xendit",
        &charge_result.gateway_charge_id,
        &req.method,
        req.amount,
        status_str,
        charge_result.payment_instruction.as_deref(),
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(to_dto(row)))
}

/// GET /api/v1/payments/charges/:id — dipanggil frontend untuk POLLING status
/// setelah menampilkan QR code ke pelanggan.
async fn get_charge_status(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<ChargeDto>, Json<ApiError>> {
    let row = possible_db::repo::payment_charges::find_charge_by_id(&state.pool, ctx.company_id, id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .ok_or_else(|| to_err("not_found", "Charge tidak ditemukan"))?;

    Ok(Json(to_dto(row)))
}

/// POST /api/v1/payments/webhooks/xendit — PUBLIK, tanpa JWT. Verifikasi
/// keaslian lewat header x-callback-token (lihat XenditGateway::verify_and_parse_webhook).
async fn xendit_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<()>, Json<ApiError>> {
    let signature = headers
        .get("x-callback-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    let event = state
        .payment_gateway
        .verify_and_parse_webhook(&body, signature)
        .map_err(|e| to_err("invalid_webhook", e.to_string()))?;

    let status_str = charge_status_to_str(event.status);

    let updated = possible_db::repo::payment_charges::update_charge_status_by_gateway_id(
        &state.pool,
        "xendit",
        &event.gateway_charge_id,
        status_str,
        &event.raw_payload,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    if updated.is_none() {
        // Charge tidak ditemukan di DB kita — bisa jadi webhook test dari
        // Xendit dashboard, atau race condition (webhook sampai sebelum
        // insert_payment_charge selesai, meski jarang). Balas 200 OK tetap
        // (jangan 404) supaya Xendit tidak retry terus untuk kasus test.
        tracing::warn!(
            "Webhook Xendit untuk charge_id {} tidak ditemukan di payment_charges",
            event.gateway_charge_id
        );
    }

    Ok(Json(()))
}

fn charge_status_to_str(status: ChargeStatus) -> &'static str {
    match status {
        ChargeStatus::Pending => "pending",
        ChargeStatus::Succeeded => "succeeded",
        ChargeStatus::Failed => "failed",
        ChargeStatus::Expired => "expired",
    }
}
