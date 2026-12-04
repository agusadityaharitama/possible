use crate::error::AppError;
use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use possible_shared::{ApiError, LoginRequest, LoginResponse, UserDto};

use crate::auth::{generate_access_token, generate_refresh_token, verify_password, verify_token};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", post(login))
        .route("/refresh", post(refresh))
}

fn to_api_error(code: &str, message: impl Into<String>) -> AppError {
    AppError(ApiError {
        code: code.to_string(),
        message: message.into(),
    })
}

/// POST /api/v1/auth/login
/// Lookup user by email (lintas company — lihat catatan di repo::users), verify
/// password dengan argon2, generate JWT access+refresh token.
async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {
    let candidates = possible_db::repo::users::find_by_email_any_company(&state.pool, &req.email)
        .await
        .map_err(|e| to_api_error("db_error", e.to_string()))?;

    // Catatan: untuk versi awal kita asumsikan email unik secara de-facto.
    // TODO Fase 0+: jika ada >1 kandidat (user daftar di beberapa company dengan
    // email sama), minta user pilih company dulu sebelum login, atau haruskan
    // email benar-benar unique secara global.
    let user = candidates
        .into_iter()
        .next()
        .ok_or_else(|| to_api_error("invalid_credentials", "Email atau password salah"))?;

    verify_password(&req.password, &user.password_hash)
        .map_err(|_| to_api_error("invalid_credentials", "Email atau password salah"))?;

    let access_token =
        generate_access_token(&state.jwt_secret, user.id, user.company_id, user.outlet_id, &user.role)
            .map_err(|e| to_api_error("token_error", e.to_string()))?;
    let refresh_token =
        generate_refresh_token(&state.jwt_secret, user.id, user.company_id, user.outlet_id, &user.role)
            .map_err(|e| to_api_error("token_error", e.to_string()))?;

    Ok(Json(LoginResponse {
        access_token,
        refresh_token,
        user: UserDto {
            id: user.id,
            company_id: user.company_id,
            outlet_id: user.outlet_id,
            full_name: user.full_name,
            email: user.email,
            role: parse_role(&user.role),
        },
    }))
}

/// POST /api/v1/auth/refresh
/// Verifikasi refresh token, lookup user terbaru (untuk cek is_active masih true,
/// dan role belum berubah), generate access+refresh token baru.
async fn refresh(
    State(state): State<AppState>,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<LoginResponse>, AppError> {
    let refresh_token = body
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| to_api_error("bad_request", "refresh_token wajib diisi"))?;

    let claims = verify_token(&state.jwt_secret, refresh_token, "refresh")
        .map_err(|_| to_api_error("invalid_token", "Refresh token tidak valid atau expired"))?;

    let user = possible_db::repo::users::find_by_id(&state.pool, claims.sub)
        .await
        .map_err(|e| to_api_error("db_error", e.to_string()))?
        .filter(|u| u.is_active)
        .ok_or_else(|| to_api_error("invalid_token", "User tidak ditemukan atau tidak aktif"))?;

    let access_token =
        generate_access_token(&state.jwt_secret, user.id, user.company_id, user.outlet_id, &user.role)
            .map_err(|e| to_api_error("token_error", e.to_string()))?;
    let new_refresh_token =
        generate_refresh_token(&state.jwt_secret, user.id, user.company_id, user.outlet_id, &user.role)
            .map_err(|e| to_api_error("token_error", e.to_string()))?;

    Ok(Json(LoginResponse {
        access_token,
        refresh_token: new_refresh_token,
        user: UserDto {
            id: user.id,
            company_id: user.company_id,
            outlet_id: user.outlet_id,
            full_name: user.full_name,
            email: user.email,
            role: parse_role(&user.role),
        },
    }))
}

fn parse_role(role: &str) -> possible_shared::UserRole {
    match role {
        "owner" => possible_shared::UserRole::Owner,
        "admin" => possible_shared::UserRole::Admin,
        "supervisor" => possible_shared::UserRole::Supervisor,
        _ => possible_shared::UserRole::Cashier,
    }
}
