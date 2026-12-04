//! Session admin — simpan JWT access/refresh token di cookie HttpOnly.
//! Berbeda dari possible-web (CSR, localStorage) — di SSR, cookie HttpOnly
//! lebih aman karena JavaScript di browser TIDAK bisa membacanya sama sekali
//! (mencegah XSS mencuri token), pendekatan standar untuk aplikasi server-rendered.

use axum::http::header;
use axum_extra::extract::cookie::CookieJar;
use leptos::*;
use leptos_axum::ResponseOptions;

const ACCESS_TOKEN_COOKIE: &str = "possible_admin_access_token";
const REFRESH_TOKEN_COOKIE: &str = "possible_admin_refresh_token";

/// Set cookie session setelah login berhasil — dipanggil dari server function
/// login_admin(). HttpOnly + Secure + SameSite=Strict adalah kombinasi standar
/// untuk cookie sesi sensitif:
/// - HttpOnly: JS tidak bisa baca (cegah XSS mencuri token)
/// - Secure: hanya dikirim lewat HTTPS (WAJIB diaktifkan di production —
///   di dev tanpa HTTPS, browser akan MENOLAK cookie ini jika flag ini di-set,
///   makanya hanya ditambahkan saat ENVIRONMENT=production)
/// - SameSite=Strict: tidak dikirim di request cross-site (cegah CSRF)
pub fn set_session_cookies(access_token: &str, refresh_token: &str) {
    let Some(response_options) = use_context::<ResponseOptions>() else {
        return;
    };

    let is_production = std::env::var("ENVIRONMENT").map(|v| v == "production").unwrap_or(false);
    let secure_flag = if is_production { "; Secure" } else { "" };

    // Access token: masa hidup pendek, cocok dengan TTL JWT access (15 menit)
    // di possible-api — lihat possible-api::auth::jwt::ACCESS_TOKEN_TTL_MINUTES.
    let access_cookie = format!(
        "{ACCESS_TOKEN_COOKIE}={access_token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=900{secure_flag}"
    );
    // Refresh token: masa hidup panjang (7 hari), cocok dengan REFRESH_TOKEN_TTL_DAYS.
    let refresh_cookie = format!(
        "{REFRESH_TOKEN_COOKIE}={refresh_token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=604800{secure_flag}"
    );

    if let Ok(value) = access_cookie.parse() {
        response_options.insert_header(header::SET_COOKIE, value);
    }
    if let Ok(value) = refresh_cookie.parse() {
        response_options.append_header(header::SET_COOKIE, value);
    }
}

fn api_base_url() -> String {
    std::env::var("POSSIBLE_API_URL").unwrap_or_else(|_| "http://localhost:3000".to_string())
}

/// Panggil POST /api/v1/auth/refresh dengan refresh token dari cookie,
/// update cookie session dengan access+refresh token BARU yang dikembalikan
/// (possible-api me-rotate refresh token juga setiap kali dipakai — lihat
/// routes/auth.rs::refresh di possible-api).
///
/// Mengembalikan access token baru jika sukses, None jika refresh token
/// juga sudah invalid/expired (berarti user HARUS login ulang manual).
pub async fn try_refresh_access_token() -> Option<String> {
    let refresh_token = read_refresh_token_from_request().await?;

    let client = reqwest::Client::new();
    let body = serde_json::json!({ "refresh_token": refresh_token });

    let response = client
        .post(format!("{}/api/v1/auth/refresh", api_base_url()))
        .json(&body)
        .send()
        .await
        .ok()?;

    if !response.status().is_success() {
        return None;
    }

    let login_response: possible_shared::LoginResponse = response.json().await.ok()?;

    set_session_cookies(&login_response.access_token, &login_response.refresh_token);

    Some(login_response.access_token)
}

/// Helper terpusat untuk panggilan API yang butuh auth dari server function.
/// Mencoba dengan access token saat ini; kalau dapat 401 (expired), otomatis
/// refresh SEKALI dan retry request yang sama dengan token baru. Kalau refresh
/// juga gagal, balas error yang jelas supaya UI tahu harus redirect ke login.
///
/// `build_request` dipanggil dua kali (percobaan awal + retry setelah refresh)
/// dengan token yang berbeda — makanya berbentuk closure, bukan RequestBuilder
/// langsung (RequestBuilder tidak Clone setelah dikonsumsi .send()).
pub async fn authed_request_with_refresh<F>(build_request: F) -> Result<reqwest::Response, String>
where
    F: Fn(&str) -> reqwest::RequestBuilder,
{
    let access_token = read_access_token_from_request()
        .await
        .ok_or_else(|| "Sesi login tidak ditemukan — silakan login kembali".to_string())?;

    let response = build_request(&access_token)
        .send()
        .await
        .map_err(|e| format!("Gagal menghubungi API: {e}"))?;

    if response.status() != reqwest::StatusCode::UNAUTHORIZED {
        return Ok(response);
    }

    // 401 — coba refresh sekali, lalu retry. Kalau refresh gagal juga,
    // sesi benar-benar berakhir, user harus login ulang manual.
    let new_token = try_refresh_access_token()
        .await
        .ok_or_else(|| "Sesi telah berakhir — silakan login kembali".to_string())?;

    build_request(&new_token)
        .send()
        .await
        .map_err(|e| format!("Gagal menghubungi API setelah refresh: {e}"))
}

/// Hapus cookie session — dipanggil saat logout. Max-Age=0 adalah cara standar
/// memberitahu browser untuk langsung expire cookie ini.
pub fn clear_session_cookies() {
    let Some(response_options) = use_context::<ResponseOptions>() else {
        return;
    };

    if let Ok(value) = format!("{ACCESS_TOKEN_COOKIE}=; HttpOnly; Path=/; Max-Age=0").parse() {
        response_options.insert_header(header::SET_COOKIE, value);
    }
    if let Ok(value) = format!("{REFRESH_TOKEN_COOKIE}=; HttpOnly; Path=/; Max-Age=0").parse() {
        response_options.append_header(header::SET_COOKIE, value);
    }
}

/// Baca access token dari cookie request saat ini — dipanggil di setiap server
/// function yang butuh auth, MENGGANTIKAN env var ADMIN_SESSION_TOKEN statis
/// yang lama (lihat TODO keamanan yang sudah dicatat di README sebelumnya).
///
/// Dipakai di dalam server function (#[server]), yang berjalan di context
/// request Axum milik leptos_axum — `extract::<CookieJar>()` mengambil cookie
/// jar dari request yang sedang diproses saat ini.
pub async fn read_access_token_from_request() -> Option<String> {
    let jar: CookieJar = leptos_axum::extract().await.ok()?;
    jar.get(ACCESS_TOKEN_COOKIE).map(|c| c.value().to_string())
}

pub async fn read_refresh_token_from_request() -> Option<String> {
    let jar: CookieJar = leptos_axum::extract().await.ok()?;
    jar.get(REFRESH_TOKEN_COOKIE).map(|c| c.value().to_string())
}
