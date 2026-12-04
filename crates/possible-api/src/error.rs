//! Tipe error untuk semua handler: membungkus `ApiError` (body JSON
//! `{code, message}` yang sama seperti sebelumnya) DAN memberi HTTP status
//! yang sesuai dengan `code`.
//!
//! Sebelumnya handler mengembalikan `Json<ApiError>` sebagai error — axum
//! menganggap itu respons sukses biasa, jadi SEMUA error keluar sebagai
//! HTTP 200. Client (possible-web cek `response.ok()`) lalu salah mengira
//! error sebagai data, dan pesan error asli hilang.
//!
//! Pemetaan code -> status ada di SATU tempat (`status_for_code`); code baru
//! yang belum dipetakan jatuh ke 500 supaya tidak pernah lagi keluar sebagai 200.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use possible_shared::ApiError;

#[derive(Debug)]
pub struct AppError(pub ApiError);

pub fn status_for_code(code: &str) -> StatusCode {
    match code {
        "validation_error" | "bad_request" | "upload_error" => StatusCode::BAD_REQUEST,
        "invalid_credentials" | "invalid_token" | "invalid_webhook" => StatusCode::UNAUTHORIZED,
        "forbidden" => StatusCode::FORBIDDEN,
        "not_found" => StatusCode::NOT_FOUND,
        "insufficient_stock" => StatusCode::CONFLICT,
        "payment_mismatch" => StatusCode::UNPROCESSABLE_ENTITY,
        "not_implemented" => StatusCode::NOT_IMPLEMENTED,
        "payment_gateway_error" => StatusCode::BAD_GATEWAY,
        // db_error, io_error, hash_error, token_error, config_error,
        // data_error, dan code lain yang belum dipetakan.
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (status_for_code(&self.0.code), Json(self.0)).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status_of(code: &str) -> StatusCode {
        AppError(ApiError {
            code: code.to_string(),
            message: "x".to_string(),
        })
        .into_response()
        .status()
    }

    #[test]
    fn error_tidak_pernah_200() {
        assert_eq!(status_of("not_found"), StatusCode::NOT_FOUND);
        assert_eq!(status_of("invalid_credentials"), StatusCode::UNAUTHORIZED);
        assert_eq!(status_of("forbidden"), StatusCode::FORBIDDEN);
        assert_eq!(status_of("validation_error"), StatusCode::BAD_REQUEST);
        assert_eq!(status_of("db_error"), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(status_of("code_baru_belum_dipetakan"), StatusCode::INTERNAL_SERVER_ERROR);
    }
}
