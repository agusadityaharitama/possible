use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use possible_shared::{ApiError, LoginRequest, LoginResponse};

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", post(login))
        .route("/refresh", post(refresh))
}

/// POST /api/v1/auth/login
/// TODO Fase 0: implementasi penuh — lookup user by email, verify password_hash
/// dengan argon2, generate JWT access+refresh token.
async fn login(
    State(_state): State<AppState>,
    Json(_req): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, Json<ApiError>> {
    Err(Json(ApiError {
        code: "not_implemented".into(),
        message: "Login belum diimplementasi — lihat TODO Fase 0".into(),
    }))
}

/// POST /api/v1/auth/refresh
async fn refresh(State(_state): State<AppState>) -> Result<Json<LoginResponse>, Json<ApiError>> {
    Err(Json(ApiError {
        code: "not_implemented".into(),
        message: "Refresh token belum diimplementasi".into(),
    }))
}
