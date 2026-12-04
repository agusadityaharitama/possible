//! Wrapper HTTP client ke backend possible-api, pakai gloo-net (fetch API untuk WASM).
//! Semua panggilan API frontend HARUS lewat sini — supaya base URL, header auth,
//! dan error handling konsisten di satu tempat.

use gloo_net::http::Request;
use possible_shared::ApiError;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::auth_state::get_access_token;

/// TODO: ganti jadi configurable (env var saat build, atau deteksi dari window.location)
/// supaya tidak hardcode saat deploy ke domain production.
const API_BASE_URL: &str = "http://localhost:3000";

#[derive(Debug)]
pub enum ApiClientError {
    Network(String),
    Api(ApiError),
    Deserialize(String),
}

impl std::fmt::Display for ApiClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiClientError::Network(msg) => write!(f, "Gagal terhubung ke server: {msg}"),
            ApiClientError::Api(e) => write!(f, "{}: {}", e.code, e.message),
            ApiClientError::Deserialize(msg) => write!(f, "Gagal membaca respons server: {msg}"),
        }
    }
}

async fn handle_response<T: DeserializeOwned>(
    response: gloo_net::http::Response,
) -> Result<T, ApiClientError> {
    if response.ok() {
        response
            .json::<T>()
            .await
            .map_err(|e| ApiClientError::Deserialize(e.to_string()))
    } else {
        // Backend selalu balas ApiError { code, message } saat gagal (lihat
        // pola to_err() di semua handler possible-api) — coba parse itu dulu.
        match response.json::<ApiError>().await {
            Ok(api_err) => Err(ApiClientError::Api(api_err)),
            Err(_) => Err(ApiClientError::Network(format!(
                "HTTP {} tanpa body error yang bisa dibaca",
                response.status()
            ))),
        }
    }
}

/// GET tanpa auth (untuk endpoint publik seperti belum dipakai saat ini,
/// disiapkan untuk konsistensi).
pub async fn get_public<T: DeserializeOwned>(path: &str) -> Result<T, ApiClientError> {
    let response = Request::get(&format!("{API_BASE_URL}{path}"))
        .send()
        .await
        .map_err(|e| ApiClientError::Network(e.to_string()))?;

    handle_response(response).await
}

/// GET dengan Authorization: Bearer <access_token> dari auth_state.
pub async fn get_authed<T: DeserializeOwned>(path: &str) -> Result<T, ApiClientError> {
    let token = get_access_token().ok_or_else(|| {
        ApiClientError::Network("Belum login — tidak ada access token".to_string())
    })?;

    let response = Request::get(&format!("{API_BASE_URL}{path}"))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .map_err(|e| ApiClientError::Network(e.to_string()))?;

    handle_response(response).await
}

/// POST tanpa auth (dipakai untuk login & onboarding).
pub async fn post_public<B: Serialize, T: DeserializeOwned>(
    path: &str,
    body: &B,
) -> Result<T, ApiClientError> {
    let response = Request::post(&format!("{API_BASE_URL}{path}"))
        .header("Content-Type", "application/json")
        .json(body)
        .map_err(|e| ApiClientError::Network(e.to_string()))?
        .send()
        .await
        .map_err(|e| ApiClientError::Network(e.to_string()))?;

    handle_response(response).await
}

/// POST dengan Authorization: Bearer <access_token>.
pub async fn post_authed<B: Serialize, T: DeserializeOwned>(
    path: &str,
    body: &B,
) -> Result<T, ApiClientError> {
    let token = get_access_token().ok_or_else(|| {
        ApiClientError::Network("Belum login — tidak ada access token".to_string())
    })?;

    let response = Request::post(&format!("{API_BASE_URL}{path}"))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .json(body)
        .map_err(|e| ApiClientError::Network(e.to_string()))?
        .send()
        .await
        .map_err(|e| ApiClientError::Network(e.to_string()))?;

    handle_response(response).await
}

// TODO Fase 7 (offline-first): saat get_authed/post_authed gagal karena network
// error (bukan API error terstruktur), caller di pages/cart.rs harus fallback
// simpan ke offline_store.rs alih-alih langsung menampilkan error ke kasir.
