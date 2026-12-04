use axum::extract::{Extension, Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use possible_shared::{ApiError, GenerateTaxReportRequest, TaxPeriodDto};
use possible_tax::calculate_pph_final_umkm;
use rust_decimal::Decimal;
use serde::Deserialize;
use sqlx::Row;
use uuid::Uuid;

use crate::middleware::TenantContext;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_tax_periods).post(generate_tax_report))
        .route("/:id/lock", post(lock_tax_period))
}

fn to_err(code: &str, msg: impl Into<String>) -> Json<ApiError> {
    Json(ApiError {
        code: code.to_string(),
        message: msg.into(),
    })
}

fn to_dto(row: possible_db::repo::tax_reports::TaxPeriodRow) -> TaxPeriodDto {
    TaxPeriodDto {
        id: row.id,
        period_type: row.period_type,
        period_start: row.period_start,
        period_end: row.period_end,
        gross_revenue: row.gross_revenue,
        ppn_collected: row.ppn_collected,
        pph_final_amount: row.pph_final_amount,
        status: row.status,
    }
}

#[derive(Debug, Deserialize)]
pub struct ListTaxPeriodsQuery {
    pub period_type: String,
}

/// GET /api/v1/tax-reports?period_type=daily|monthly — semua role boleh baca.
async fn list_tax_periods(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Query(params): Query<ListTaxPeriodsQuery>,
) -> Result<Json<Vec<TaxPeriodDto>>, Json<ApiError>> {
    let rows = possible_db::repo::tax_reports::list_tax_periods(&state.pool, ctx.company_id, &params.period_type)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(rows.into_iter().map(to_dto).collect()))
}

/// POST /api/v1/tax-reports — generate/refresh satu periode pajak.
/// HANYA owner/admin/supervisor (laporan pajak adalah data sensitif).
///
/// Alur: 1) agregasi omzet dari transactions (dilakukan di repo layer),
/// 2) cek apakah company eligible PPh Final (dari pph_final_eligibility yang
/// tersimpan saat onboarding — TIDAK dihitung ulang eligibility di sini,
/// karena itu snapshot keputusan yang sudah dikonfirmasi user saat onboarding),
/// 3) hitung nominal PPh final HANYA jika eligible, else 0 (company dengan
/// skema umum/PPN PKP akan dihitung lewat jalur lain, belum ada di versi ini).
async fn generate_tax_report(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<GenerateTaxReportRequest>,
) -> Result<Json<TaxPeriodDto>, Json<ApiError>> {
    if !ctx.can_manage_master_data() {
        return Err(to_err(
            "forbidden",
            "Hanya owner/admin/supervisor yang boleh membuat laporan pajak",
        ));
    }

    if req.period_type != "daily" && req.period_type != "monthly" {
        return Err(to_err(
            "validation_error",
            "period_type harus 'daily' atau 'monthly'",
        ));
    }

    // Ambil pph_final_eligibility & tax_type snapshot dari companies (diisi
    // saat onboarding, lihat routes/onboarding.rs::confirm_tax_profile).
    let company_row = sqlx::query(r#"SELECT pph_final_eligibility, tax_type FROM companies WHERE id = $1"#)
        .bind(ctx.company_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .ok_or_else(|| to_err("not_found", "Perusahaan tidak ditemukan"))?;

    let tax_type: String = company_row.get("tax_type");

    // Agregasi omzet dulu (dibutuhkan untuk hitung PPh final jika eligible).
    let period_start_dt = req
        .period_start
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc();
    let period_end_dt = (req.period_end + chrono::Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc();

    let figures = possible_db::repo::tax_reports::aggregate_transactions_for_period(
        &state.pool,
        ctx.company_id,
        period_start_dt,
        period_end_dt,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    let pph_final_amount = if tax_type == "umkm_final" {
        calculate_pph_final_umkm(figures.gross_revenue).pph_amount
    } else {
        // Company dengan skema umum (general_profit_based) atau PPN PKP —
        // PPh final 0.5% tidak relevan, nilai tetap 0 di tax_periods ini.
        // TODO: untuk skema umum, hitung PPh Badan dari laba kena pajak lewat
        // possible_tax::calculate_corporate_tax — butuh data laba (cost_price
        // dikurangi dari grand_total), belum diagregasi di sini.
        Decimal::ZERO
    };

    let row = possible_db::repo::tax_reports::generate_or_refresh_tax_period(
        &state.pool,
        ctx.company_id,
        &req.period_type,
        req.period_start,
        req.period_end,
        pph_final_amount,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(to_dto(row)))
}

/// POST /api/v1/tax-reports/:id/lock — kunci periode, HANYA owner/admin.
/// Supervisor TIDAK boleh (ini keputusan lebih sensitif dibanding sekadar
/// mengelola master data — mengunci berarti "data ini final untuk lapor pajak").
async fn lock_tax_period(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<()>, Json<ApiError>> {
    if ctx.role != "owner" && ctx.role != "admin" {
        return Err(to_err(
            "forbidden",
            "Hanya owner/admin yang boleh mengunci periode pajak",
        ));
    }

    let locked = possible_db::repo::tax_reports::lock_tax_period(&state.pool, id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    if !locked {
        return Err(to_err(
            "not_found_or_already_locked",
            "Periode tidak ditemukan atau sudah terkunci sebelumnya",
        ));
    }

    Ok(Json(()))
}
