use crate::error::AppError;
use axum::extract::{Extension, Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use possible_shared::{ApiError, GenerateTaxReportRequest, TaxPeriodDto};
use possible_tax::{calculate_corporate_tax, calculate_pph_final_umkm};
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

fn to_err(code: &str, msg: impl Into<String>) -> AppError {
    AppError(ApiError {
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
        gross_profit: row.gross_profit,
        corporate_tax_amount: row.corporate_tax_amount,
        article_31e_applied: row.article_31e_applied,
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
) -> Result<Json<Vec<TaxPeriodDto>>, AppError> {
    let rows = possible_db::repo::tax_reports::list_tax_periods(&state.pool, ctx.company_id, &params.period_type)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(rows.into_iter().map(to_dto).collect()))
}

/// POST /api/v1/tax-reports — generate/refresh satu periode pajak.
/// HANYA owner/admin/supervisor (laporan pajak adalah data sensitif).
///
/// Dua jalur kalkulasi tergantung tax_type company (snapshot dari onboarding):
/// - 'umkm_final': PPh Final 0.5% dari omzet periode (seperti sebelumnya).
/// - 'general_profit_based' (PT yang wajib skema umum sejak PP 20/2026):
///   agregasi laba kotor dari transaction_items, cek fasilitas Pasal 31E
///   berdasarkan OMZET TAHUNAN (bukan omzet periode), lalu hitung PPh Badan.
///
/// PENTING — keterbatasan yang disengaja, bukan diabaikan: gross_profit di sini
/// adalah laba kotor AKUNTANSI (revenue - cost_price tercatat saat ini), BUKAN
/// laba kena pajak FISKAL yang sebenarnya (butuh koreksi fiskal: biaya yang
/// tidak boleh dikurangkan, penyusutan, dll — tidak dimodelkan). Hasil
/// corporate_tax_amount adalah ESTIMASI KASAR untuk visibilitas internal,
/// BUKAN angka siap lapor SPT — selalu perlu diverifikasi konsultan pajak.
async fn generate_tax_report(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<GenerateTaxReportRequest>,
) -> Result<Json<TaxPeriodDto>, AppError> {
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

    let company_row = sqlx::query(r#"SELECT tax_type FROM companies WHERE id = $1"#)
        .bind(ctx.company_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .ok_or_else(|| to_err("not_found", "Perusahaan tidak ditemukan"))?;

    let tax_type: String = company_row.get("tax_type");

    let period_start_dt = req.period_start.and_hms_opt(0, 0, 0).unwrap().and_utc();
    let period_end_dt = (req.period_end + chrono::Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc();

    let (pph_final_amount, corporate_figures) = if tax_type == "umkm_final" {
        let figures = possible_db::repo::tax_reports::aggregate_transactions_for_period(
            &state.pool,
            ctx.company_id,
            period_start_dt,
            period_end_dt,
        )
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

        (calculate_pph_final_umkm(figures.gross_revenue).pph_amount, None)
    } else {
        // Skema umum — agregasi laba kotor periode + omzet TAHUNAN (untuk cek
        // fasilitas Pasal 31E, yang berbasis omzet setahun penuh, bukan periode
        // laporan yang mungkin cuma harian/bulanan).
        let profit_figures = possible_db::repo::tax_reports::aggregate_gross_profit_for_period(
            &state.pool,
            ctx.company_id,
            period_start_dt,
            period_end_dt,
        )
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

        let annual_revenue = possible_db::repo::tax_reports::aggregate_annual_revenue(
            &state.pool,
            ctx.company_id,
            req.period_start.format("%Y").to_string().parse::<i32>().unwrap_or(0),
        )
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

        let corp_result = calculate_corporate_tax(annual_revenue, profit_figures.gross_profit);

        (
            Decimal::ZERO, // pph_final_amount tidak relevan untuk skema umum
            Some((
                profit_figures.gross_profit,
                corp_result.tax_amount,
                corp_result.effective_rate_applied,
            )),
        )
    };

    let row = possible_db::repo::tax_reports::generate_or_refresh_tax_period(
        &state.pool,
        ctx.company_id,
        &req.period_type,
        req.period_start,
        req.period_end,
        pph_final_amount,
        corporate_figures,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(to_dto(row)))
}

/// POST /api/v1/tax-reports/:id/lock — kunci periode, HANYA owner/admin.
async fn lock_tax_period(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<()>, AppError> {
    if ctx.role != "owner" && ctx.role != "admin" {
        return Err(to_err(
            "forbidden",
            "Hanya owner/admin yang boleh mengunci periode pajak",
        ));
    }

    let locked = possible_db::repo::tax_reports::lock_tax_period(&state.pool, ctx.company_id, id)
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
