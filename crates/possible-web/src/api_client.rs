//! Wrapper HTTP client ke backend possible-api, pakai gloo-net (fetch API untuk WASM).
//! Semua panggilan API frontend HARUS lewat sini — supaya base URL, header auth,
//! dan error handling konsisten di satu tempat.
//!
//! Refresh token otomatis: `get_authed`/`post_authed` retry SEKALI kalau respons
//! pertama 401 — refresh dulu via POST /api/v1/auth/refresh, simpan token baru
//! ke localStorage (auth_state), lalu ulangi request ASLI dengan access_token baru.
//! Kalau refresh sendiri gagal (refresh_token juga expired/invalid), session
//! dihapus (clear_session) dan error dikembalikan ke caller — caller (lihat
//! pages/cart.rs dkk) bertanggung jawab redirect ke /login saat menerima error ini.
//! Pola ini SENGAJA beda dari authed_request_with_refresh di possible-admin:
//! admin itu server-side (reqwest, token di cookie HttpOnly), closure bisa
//! membangun ulang RequestBuilder dengan mudah. Di sini (WASM, gloo-net) kita
//! bangun ulang request dari PARAMETER ASLI (path/body), bukan dari builder lama
//! yang sudah terkonsumsi — lebih sederhana daripada meniru pola closure admin
//! persis sama di lingkungan yang constraint-nya beda.

use gloo_net::http::Request;
use possible_shared::ApiError;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::auth_state::{clear_session, get_access_token, get_refresh_token, save_session, StoredSession};

/// TODO: ganti jadi configurable (env var saat build, atau deteksi dari window.location)
/// supaya tidak hardcode saat deploy ke domain production.
const API_BASE_URL: &str = "http://localhost:3000";

/// Serialize/Deserialize dibutuhkan karena hasil `create_resource` Leptos
/// (mis. `Result<_, ApiClientError>`) wajib bisa diserialisasi.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum ApiClientError {
    Network(String),
    Api(ApiError),
    Deserialize(String),
    /// Refresh token juga gagal (expired/invalid) — session SUDAH dihapus
    /// oleh fungsi ini sendiri. Caller harus redirect ke halaman login.
    SessionExpired,
}

impl std::fmt::Display for ApiClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiClientError::Network(msg) => write!(f, "Gagal terhubung ke server: {msg}"),
            ApiClientError::Api(e) => write!(f, "{}: {}", e.code, e.message),
            ApiClientError::Deserialize(msg) => write!(f, "Gagal membaca respons server: {msg}"),
            ApiClientError::SessionExpired => write!(f, "Sesi berakhir, silakan login kembali"),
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

/// Panggil POST /api/v1/auth/refresh dengan refresh_token dari localStorage,
/// simpan access+refresh token BARU (backend rotate refresh_token juga setiap
/// kali, lihat routes/auth.rs::refresh — bukan cuma access_token).
/// Return Err kalau tidak ada refresh_token tersimpan ATAU backend menolaknya.
async fn refresh_access_token() -> Result<String, ()> {
    let refresh_token = get_refresh_token().ok_or(())?;

    let body = serde_json::json!({ "refresh_token": refresh_token });

    let response = Request::post(&format!("{API_BASE_URL}/api/v1/auth/refresh"))
        .header("Content-Type", "application/json")
        .json(&body)
        .map_err(|_| ())?
        .send()
        .await
        .map_err(|_| ())?;

    if !response.ok() {
        return Err(());
    }

    let resp: possible_shared::LoginResponse = response.json().await.map_err(|_| ())?;

    save_session(&StoredSession {
        access_token: resp.access_token.clone(),
        refresh_token: resp.refresh_token,
        user: resp.user,
    });

    Ok(resp.access_token)
}

/// Dipanggil saat respons pertama 401 — coba refresh, kembalikan access_token
/// baru untuk dipakai retry, ATAU bersihkan session dan balas SessionExpired
/// kalau refresh sendiri gagal.
///
/// Redirect ke /login dilakukan DI SINI (satu tempat), bukan di tiap caller —
/// caller tetap menerima ApiClientError::SessionExpired seperti sebelumnya
/// (supaya bisa tampilkan pesan dulu kalau perlu), tapi navigasi browser
/// SUDAH berjalan di background begitu fungsi ini return. Dipakai
/// `web_sys::window().location().set_href(...)` (navigasi browser native),
/// BUKAN `leptos_router::use_navigate()` — fungsi ini dipanggil dari modul
/// api_client.rs yang murni (tidak jalan di dalam konteks komponen reaktif
/// Leptos), jadi hook router tidak tersedia di sini. KONSEKUENSI: ini FULL
/// PAGE RELOAD, bukan navigasi SPA seperti redirect /login lain di app.rs
/// (yang pakai use_navigate, tanpa reload) — dianggap TEPAT untuk kasus ini,
/// karena memastikan semua state in-memory (keranjang belanja, dll) benar-benar
/// bersih, bukan cuma pindah "halaman virtual" dengan state lama masih nyangkut.
async fn try_refresh_or_clear() -> Result<String, ApiClientError> {
    match refresh_access_token().await {
        Ok(new_token) => Ok(new_token),
        Err(()) => {
            clear_session();
            if let Some(window) = web_sys::window() {
                // Abaikan error set_href (seharusnya tidak pernah gagal untuk
                // path relatif seperti ini) — redirect gagal bukan alasan untuk
                // menyembunyikan SessionExpired dari caller, pesan error tetap
                // harus sampai walau navigasi browser entah kenapa tidak jalan.
                let _ = window.location().set_href("/login");
            }
            Err(ApiClientError::SessionExpired)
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

async fn do_get(path: &str, token: &str) -> Result<gloo_net::http::Response, ApiClientError> {
    Request::get(&format!("{API_BASE_URL}{path}"))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .map_err(|e| ApiClientError::Network(e.to_string()))
}

/// GET dengan Authorization: Bearer <access_token> dari auth_state. Retry SEKALI
/// dengan access_token baru kalau respons pertama HTTP 401 (access token expired
/// setelah ~15 menit, tapi refresh_token kasir belum tentu dicek ulang di sini —
/// lihat try_refresh_or_clear).
pub async fn get_authed<T: DeserializeOwned>(path: &str) -> Result<T, ApiClientError> {
    let token = get_access_token().ok_or_else(|| {
        ApiClientError::Network("Belum login — tidak ada access token".to_string())
    })?;

    let response = do_get(path, &token).await?;

    if response.status() == 401 {
        let new_token = try_refresh_or_clear().await?;
        let retry_response = do_get(path, &new_token).await?;
        return handle_response(retry_response).await;
    }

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

async fn do_post<B: Serialize>(
    path: &str,
    token: &str,
    body: &B,
) -> Result<gloo_net::http::Response, ApiClientError> {
    Request::post(&format!("{API_BASE_URL}{path}"))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .json(body)
        .map_err(|e| ApiClientError::Network(e.to_string()))?
        .send()
        .await
        .map_err(|e| ApiClientError::Network(e.to_string()))
}

/// POST dengan Authorization: Bearer <access_token>. Retry SEKALI pada 401,
/// sama seperti get_authed — `body` dipakai ulang lewat referensi (B: Serialize,
/// bukan dikonsumsi), jadi membangun request kedua dari parameter asli aman,
/// tidak perlu clone manual.
pub async fn post_authed<B: Serialize, T: DeserializeOwned>(
    path: &str,
    body: &B,
) -> Result<T, ApiClientError> {
    let token = get_access_token().ok_or_else(|| {
        ApiClientError::Network("Belum login — tidak ada access token".to_string())
    })?;

    let response = do_post(path, &token, body).await?;

    if response.status() == 401 {
        let new_token = try_refresh_or_clear().await?;
        let retry_response = do_post(path, &new_token, body).await?;
        return handle_response(retry_response).await;
    }

    handle_response(response).await
}

// TODO Fase 7 (offline-first): saat get_authed/post_authed gagal karena network
// error (bukan API error terstruktur), caller di pages/cart.rs harus fallback
// simpan ke offline_store.rs alih-alih langsung menampilkan error ke kasir.
