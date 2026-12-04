//! Alur onboarding perusahaan baru — wizard bertahap (bukan satu form besar).
//!
//! Urutan: basic-info -> tax-profile (preview + confirm) -> outlet -> completed.
//! Endpoint ini TIDAK dilindungi tenant_resolver (user belum punya token saat
//! daftar) — harus didaftarkan di luar middleware itu di router utama.

use axum::extract::{Json, State};
use axum::routing::post;
use axum::Router;
use possible_shared::{
    ApiError, LegalEntityType, OnboardingBasicInfoRequest, OnboardingBasicInfoResponse,
    OnboardingConfirmTaxProfileRequest, OnboardingOutletRequest, OnboardingTaxProfileRequest,
    TaxEligibilityPreview,
};
use possible_tax::{check_pph_final_eligibility, PphFinalEligibility};
use sqlx::Row;

use crate::auth::hash_password=[REDACTED_PASSWORD]
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/basic-info", post(submit_basic_info))
        .route("/tax-profile", post(submit_tax_profile))
        .route("/tax-profile/confirm", post(confirm_tax_profile))
        .route("/outlet", post(submit_outlet))
}

fn to_api_error(code: &str, message: impl Into<String>) -> Json<ApiError> {
    Json(ApiError {
        code: code.to_string(),
        message: message.into(),
    })
}

/// POST /api/v1/onboarding/basic-info
/// Step 1 — buat company + user owner pertama dalam SATU DB transaction,
/// supaya tidak pernah ada company tanpa owner jika terjadi kegagalan di tengah jalan.
async fn submit_basic_info(
    State(state): State<AppState>,
    Json(req): Json<OnboardingBasicInfoRequest>,
) -> Result<Json<OnboardingBasicInfoResponse>, Json<ApiError>> {
    let password_hash =[REDACTED_PASSWORD]
        .map_err(|e| to_api_error("hash_error", e.to_string()))?;

    let mut tx = state
        .pool
        .begin()
        .await
        .map_err(|e| to_api_error("db_error", e.to_string()))?;

    let company_row = sqlx::query(
        r#"
        INSERT INTO companies (name, address, phone)
        VALUES ($1, $2, $3)
        RETURNING id
        "#,
    )
    .bind(&req.company_name)
    .bind(&req.address)
    .bind(&req.phone)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| to_api_error("db_error", e.to_string()))?;

    let company_id: uuid::Uuid = company_row.get("id");

    let user_row = sqlx::query(
        r#"
        INSERT INTO users (company_id, full_name, email, password_hash, role)
        VALUES ($1, $2, $3, $4, 'owner')
        RETURNING id
        "#,
    )
    .bind(company_id)
    .bind(&req.owner_full_name)
    .bind(&req.owner_email)
    .bind(&password_hash)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| to_api_error("db_error", format!("Gagal membuat user owner: {e}")))?;

    let owner_user_id: uuid::Uuid = user_row.get("id");

    tx.commit()
        .await
        .map_err(|e| to_api_error("db_error", e.to_string()))?;

    Ok(Json(OnboardingBasicInfoResponse {
        company_id,
        owner_user_id,
    }))
}

/// POST /api/v1/onboarding/tax-profile
/// Step 2 — simpan legal_entity_type, registered_at, npwp, is_pkp sebagai draft,
/// jalankan check_pph_final_eligibility(), kembalikan preview (BELUM final/permanen).
async fn submit_tax_profile(
    State(state): State<AppState>,
    Json(req): Json<OnboardingTaxProfileRequest>,
) -> Result<Json<TaxEligibilityPreview>, Json<ApiError>> {
    let needs_registration_date = !matches!(req.legal_entity_type, LegalEntityType::Individual);
    if needs_registration_date && req.registered_at.is_none() {
        return Err(to_api_error(
            "validation_error",
            "Tanggal registrasi wajib diisi untuk bentuk badan usaha selain individu",
        ));
    }

    // TODO: cek omzet tahunan aktual dari data transaksi (untuk perusahaan yang
    // sudah berjalan & migrasi ke POSsible). Untuk perusahaan baru, asumsikan belum
    // melebihi cap.
    let annual_revenue_exceeds_cap = false;

    let eligibility = check_pph_final_eligibility(
        req.legal_entity_type,
        req.registered_at,
        annual_revenue_exceeds_cap,
    );

    let (eligibility_str, eligible_until_year, reason, recommended_tax_type) = match eligibility {
        PphFinalEligibility::EligibleUnlimited => (
            "eligible_unlimited".to_string(),
            None,
            None,
            "umkm_final".to_string(),
        ),
        PphFinalEligibility::EligibleUntilYear(year) => (
            "eligible_until_year".to_string(),
            Some(year),
            None,
            "umkm_final".to_string(),
        ),
        PphFinalEligibility::NotEligible { reason } => (
            "not_eligible".to_string(),
            None,
            Some(reason.to_string()),
            "general_profit_based".to_string(),
        ),
    };

    // Simpan sebagai draft (belum confirmed) — legal_entity_type, registered_at, npwp, is_pkp
    // disimpan sekarang; pph_final_eligibility & tax_profile_confirmed_at baru di-set
    // saat /tax-profile/confirm dipanggil, supaya preview bisa diulang (misal user ganti
    // bentuk badan usaha) sebelum benar-benar dikonfirmasi.
    sqlx::query(
        r#"
        UPDATE companies
        SET legal_entity_type = $1, registered_at = $2, npwp = $3, is_pkp = $4,
            onboarding_status = 'tax_profile'
        WHERE id = $5
        "#,
    )
    .bind(legal_entity_type_to_str(req.legal_entity_type))
    .bind(req.registered_at)
    .bind(&req.npwp)
    .bind(req.is_pkp)
    .bind(req.company_id)
    .execute(&state.pool)
    .await
    .map_err(|e| to_api_error("db_error", e.to_string()))?;

    Ok(Json(TaxEligibilityPreview {
        eligibility: eligibility_str,
        eligible_until_year,
        reason,
        recommended_tax_type,
    }))
}

/// POST /api/v1/onboarding/tax-profile/confirm
/// User mengonfirmasi preview — HITUNG ULANG eligibility dari data yang sudah
/// tersimpan (jangan percaya hasil preview dari client), baru simpan permanen.
async fn confirm_tax_profile(
    State(state): State<AppState>,
    Json(req): Json<OnboardingConfirmTaxProfileRequest>,
) -> Result<Json<()>, Json<ApiError>> {
    let row = sqlx::query(
        r#"SELECT legal_entity_type, registered_at FROM companies WHERE id = $1"#,
    )
    .bind(req.company_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| to_api_error("db_error", e.to_string()))?
    .ok_or_else(|| to_api_error("not_found", "Perusahaan tidak ditemukan"))?;

    let legal_entity_type_str: String = row.get("legal_entity_type");
    let registered_at: Option<chrono::NaiveDate> = row.get("registered_at");
    let legal_entity_type = str_to_legal_entity_type(&legal_entity_type_str)
        .ok_or_else(|| to_api_error("data_error", "legal_entity_type tersimpan tidak valid"))?;

    let eligibility = check_pph_final_eligibility(legal_entity_type, registered_at, false);

    let (eligibility_str, tax_type) = match eligibility {
        PphFinalEligibility::EligibleUnlimited | PphFinalEligibility::EligibleUntilYear(_) => {
            ("eligible", "umkm_final")
        }
        PphFinalEligibility::NotEligible { .. } => ("not_eligible", "general_profit_based"),
    };

    sqlx::query(
        r#"
        UPDATE companies
        SET pph_final_eligibility = $1, tax_type = $2,
            tax_profile_confirmed_at = now(), onboarding_status = 'outlet_setup'
        WHERE id = $3
        "#,
    )
    .bind(eligibility_str)
    .bind(tax_type)
    .bind(req.company_id)
    .execute(&state.pool)
    .await
    .map_err(|e| to_api_error("db_error", e.to_string()))?;

    Ok(Json(()))
}

/// POST /api/v1/onboarding/outlet
/// Step 4 — buat outlet pertama, tandai onboarding selesai.
async fn submit_outlet(
    State(state): State<AppState>,
    Json(req): Json<OnboardingOutletRequest>,
) -> Result<Json<()>, Json<ApiError>> {
    let mut tx = state
        .pool
        .begin()
        .await
        .map_err(|e| to_api_error("db_error", e.to_string()))?;

    sqlx::query(
        r#"INSERT INTO outlets (company_id, name, address) VALUES ($1, $2, $3)"#,
    )
    .bind(req.company_id)
    .bind(&req.outlet_name)
    .bind(&req.address)
    .execute(&mut *tx)
    .await
    .map_err(|e| to_api_error("db_error", e.to_string()))?;

    sqlx::query(
        r#"UPDATE companies SET onboarding_status = 'completed' WHERE id = $1"#,
    )
    .bind(req.company_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| to_api_error("db_error", e.to_string()))?;

    tx.commit()
        .await
        .map_err(|e| to_api_error("db_error", e.to_string()))?;

    Ok(Json(()))
}

fn legal_entity_type_to_str(t: LegalEntityType) -> &'static str {
    match t {
        LegalEntityType::Individual => "individual",
        LegalEntityType::PerseroanPerorangan => "perseroan_perorangan",
        LegalEntityType::Pt => "pt",
        LegalEntityType::Cv => "cv",
        LegalEntityType::Firma => "firma",
        LegalEntityType::Koperasi => "koperasi",
        LegalEntityType::Bumdes => "bumdes",
    }
}

fn str_to_legal_entity_type(s: &str) -> Option<LegalEntityType> {
    match s {
        "individual" => Some(LegalEntityType::Individual),
        "perseroan_perorangan" => Some(LegalEntityType::PerseroanPerorangan),
        "pt" => Some(LegalEntityType::Pt),
        "cv" => Some(LegalEntityType::Cv),
        "firma" => Some(LegalEntityType::Firma),
        "koperasi" => Some(LegalEntityType::Koperasi),
        "bumdes" => Some(LegalEntityType::Bumdes),
        _ => None,
    }
}
