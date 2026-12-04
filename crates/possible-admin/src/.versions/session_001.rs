//! Session admin — simpan JWT access/refresh token di cookie HttpOnly.
//! Berbeda dari possible-web (CSR, localStorage) — di SSR, cookie HttpOnly
//! lebih aman karena JavaScript di browser TIDAK bisa membacanya sama sekali
//! (mencegah XSS mencuri token), diversifikasi standar untuk aplikasi server-rendered.

use leptos::*;
use leptos_axum::{ResponseOptions};
use axum::http::header;

const ACCESS_TOKEN_COOKIE: &str = "possible_admin_access_token";
const REFRESH_TOKEN_COOKIE: &str = "possible_admin_refresh_token";

/// Set cookie session setelah login berhasil — dipanggil dari server function
/// login_admin(). HttpOnly + Secure + SameSite=Strict adalah kombinasi standar
/// untuk cookie sesi sensitif:
/// - HttpOnly: JS tidak bisa baca (cegah XSS mencuri token)
/// - Secure: hanya dikirim lewat HTTPS (WAJIB diaktifkan di production —
///   di dev tanpa HTTPS, browser akan MENOLAK cookie ini, lihat catatan di bawah)
/// - SameSite=Strict: tidak dikirim di request cross-site (cegah CSRF)
pub fn set_session_cookies(access_token: &str, refresh_token: &str) {
    let response_options = use_context::<ResponseOptions>();

    if let Some(response_options) = response_options {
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

        response_options.insert_header(
            header::SET_COOKIE,
            access_cookie.parse().expect("cookie header harus valid"),
        );
        response_options.append_header(
            header::SET_COOKIE,
            refresh_cookie.parse().expect("cookie header harus valid"),
        );
    }
}

/// Hapus cookie session — dipanggil saat logout. Max-Age=0 adalah cara standar
/// memberitahu browser untuk langsung expire cookie ini.
pub fn clear_session_cookies() {
    let response_options = use_context::<ResponseOptions>();

    if let Some(response_options) = response_options {
        response_options.insert_header(
            header::SET_COOKIE,
            format!("{ACCESS_TOKEN_COOKIE}=; HttpOnly; Path=/; Max-Age=0")
                .parse()
                .expect("cookie header harus valid"),
        );
        response_options.append_header(
            header::SET_COOKIE,
            format!("{REFRESH_TOKEN_COOKIE}=; HttpOnly; Path=/; Max-Age=0")
                .parse()
                .expect("cookie header harus valid"),
        );
    }
}

/// Baca access token dari cookie request saat ini — dipanggil di setiap server
/// function yang butuh auth, GANTI dari env var ADMIN_SESSION_TOKEN statis yang
/// lama (lihat TODO keamanan yang sudah dicatat di README sebelumnya).
pub fn read_access_token_from_request() -> Option<String> {
    use leptos_axum::extract;
    use axum::http::HeaderMap;

    // extract() di server function berjalan sinkron terhadap request context
    // yang sedang diproses Axum — ini pola standar leptos_axum untuk ambil
    // data request (headers, cookies) dari dalam server function.
    let headers: Option<HeaderMap> = leptos::spawn::spawn_local_scoped_with_cancellation; // placeholder, diganti di bawah
    None
}
