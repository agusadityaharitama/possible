//! State autentikasi sisi client — simpan access/refresh token di localStorage
//! (via gloo-storage) supaya session tetap ada setelah refresh browser/PWA reload.
//!
//! CATATAN KEAMANAN: localStorage rentan XSS (skrip jahat bisa baca token).
//! Untuk production, pertimbangkan httpOnly cookie dari backend alih-alih
//! localStorage — tapi itu butuh backend set cookie saat login/refresh,
//! yang belum ada di possible-api saat ini. Dicatat sebagai TODO keamanan,
//! bukan diabaikan.

use gloo_storage::{LocalStorage, Storage};
use possible_shared::UserDto;
use serde::{Deserialize, Serialize};

const ACCESS_TOKEN_KEY: &str = "possible_access_token";
const REFRESH_TOKEN_KEY: &str = "possible_refresh_token";
const CURRENT_USER_KEY: &str = "possible_current_user";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredSession {
    pub access_token: String,
    pub refresh_token: String,
    pub user: UserDto,
}

pub fn save_session(session: &StoredSession) {
    let _ = LocalStorage::set(ACCESS_TOKEN_KEY, &session.access_token);
    let _ = LocalStorage::set(REFRESH_TOKEN_KEY, &session.refresh_token);
    let _ = LocalStorage::set(CURRENT_USER_KEY, &session.user);
}

pub fn get_access_token() -> Option<String> {
    LocalStorage::get(ACCESS_TOKEN_KEY).ok()
}

pub fn get_refresh_token() -> Option<String> {
    LocalStorage::get(REFRESH_TOKEN_KEY).ok()
}

pub fn get_current_user() -> Option<UserDto> {
    LocalStorage::get(CURRENT_USER_KEY).ok()
}

pub fn is_logged_in() -> bool {
    get_access_token().is_some()
}

pub fn clear_session() {
    LocalStorage::delete(ACCESS_TOKEN_KEY);
    LocalStorage::delete(REFRESH_TOKEN_KEY);
    LocalStorage::delete(CURRENT_USER_KEY);
}
