//! Alur onboarding perusahaan baru — wizard bertahap (bukan satu form besar).
//!
//! Urutan: basic-info -> tax-profile (preview + confirm) -> outlet -> completed.
//! Setiap step disimpan segera (bukan ditahan di client) supaya user bisa lanjut
//! di sesi/device lain jika onboarding terputus.

use axum::extract::{Json, State};
use axum::routing::post;
use axum::Router;
use possible_shared::{
    ApiError, OnboardingBasicInfoRequest, OnboardingBasicInfoResponse,
    OnboardingConfirmTaxProfileRequest, OnboardingOutletRequest, OnboardingTaxProfileRequest,
    TaxEligibilityPreview,
};

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/basic-info", post(submit_basic_info))
        .route("/tax-profile", post(submit_tax_profile))
        .route("/tax-profile/confirm", post(confirm_tax_profile))
        .route("/outlet", post(submit_outlet))
}

/// POST /api/v1/onboarding/basic-info
/// Step 1 — buat company + user owner pertama dalam satu DB transaction
/// (tidak boleh ada company tanpa owner).
/// TODO Fase 0: hash password dengan argon2, insert companies + users,
/// set onboarding_status = 'tax_profile'.
async fn submit_basic_info(
    State(_state): State<AppState>,
    Json(_req): Json<OnboardingBasicInfoRequest>,
) -> Result<Json<OnboardingBasicInfoResponse>, Json<ApiError>> {
    Err(Json(ApiError {
        code: "not_implemented".into(),
        message: "Onboarding step 1 belum diimplementasi".into(),
    }))
}

/// POST /api/v1/onboarding/tax-profile
/// Step 2 — simpan legal_entity_type, registered_at, npwp, is_pkp, lalu jalankan
/// `possible_tax::check_pph_final_eligibility()` dan kembalikan preview ke user
/// SEBELUM disimpan permanen sebagai tax_type final (lihat /tax-profile/confirm).
///
/// TODO Fase 0:
/// 1. Validasi registered_at wajib ada jika legal_entity_type != Individual
/// 2. Panggil possible_tax::check_pph_final_eligibility(...)
/// 3. Simpan hasil sementara (belum confirmed) + kembalikan TaxEligibilityPreview
async fn submit_tax_profile(
    State(_state): State<AppState>,
    Json(_req): Json<OnboardingTaxProfileRequest>,
) -> Result<Json<TaxEligibilityPreview>, Json<ApiError>> {
    Err(Json(ApiError {
        code: "not_implemented".into(),
        message: "Onboarding step 2 belum diimplementasi".into(),
    }))
}

/// POST /api/v1/onboarding/tax-profile/confirm
/// User mengonfirmasi preview yang ditampilkan — baru di titik ini
/// `pph_final_eligibility` dan `tax_profile_confirmed_at` disimpan permanen.
/// Pemisahan preview/confirm ini penting sebagai bukti user sudah diberi tahu
/// skema pajak yang berlaku sebelum sistem menghitung pajak mereka.
async fn confirm_tax_profile(
    State(_state): State<AppState>,
    Json(_req): Json<OnboardingConfirmTaxProfileRequest>,
) -> Result<Json<()>, Json<ApiError>> {
    Err(Json(ApiError {
        code: "not_implemented".into(),
        message: "Konfirmasi profil pajak belum diimplementasi".into(),
    }))
}

/// POST /api/v1/onboarding/outlet
/// Step 4 — buat outlet pertama, set onboarding_status = 'completed'.
async fn submit_outlet(
    State(_state): State<AppState>,
    Json(_req): Json<OnboardingOutletRequest>,
) -> Result<Json<()>, Json<ApiError>> {
    Err(Json(ApiError {
        code: "not_implemented".into(),
        message: "Onboarding step 4 belum diimplementasi".into(),
    }))
}
