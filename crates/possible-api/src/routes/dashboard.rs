use crate::error::AppError;
use axum::extract::{Extension, State};
use axum::routing::get;
use axum::{Json, Router};
use chrono::Datelike;
use possible_shared::{ApiError, DashboardSummaryDto};

use crate::middleware::TenantContext;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/summary", get(get_summary))
}

fn to_err(code: &str, msg: impl Into<String>) -> AppError {
    AppError(ApiError {
        code: code.to_string(),
        message: msg.into(),
    })
}

/// GET /api/v1/dashboard/summary — 4 kartu metrik dashboard admin.
/// Rentang "hari ini"/"bulan ini" dihitung di sini dari waktu UTC SAAT
/// REQUEST MASUK (chrono::Utc::now()) — KETERBATASAN DISENGAJA dicatat:
/// sama seperti invoice counter, ini masih asumsi WIB/UTC seragam, BELUM
/// per-timezone outlet. Untuk perusahaan yang semua outlet-nya di WIB,
/// hasilnya akan sedikit meleset di sekitar pergantian hari (WIB = UTC+7,
/// jadi "hari ini" versi UTC mulai 07:00 WIB, bukan 00:00 WIB).
async fn get_summary(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
) -> Result<Json<DashboardSummaryDto>, AppError> {
    let now = chrono::Utc::now();
    let today_start = now.date_naive().and_hms_opt(0, 0, 0).unwrap().and_utc();
    let today_end = today_start + chrono::Duration::days(1);

    let month_start = now
        .date_naive()
        .with_day(1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc();
    let month_end = if now.month() == 12 {
        month_start.with_year(now.year() + 1).unwrap().with_month(1).unwrap()
    } else {
        month_start.with_month(now.month() + 1).unwrap()
    };

    let summary = possible_db::repo::dashboard::get_dashboard_summary(
        &state.pool,
        ctx.company_id,
        today_start,
        today_end,
        month_start,
        month_end,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(DashboardSummaryDto {
        today_revenue: summary.today_revenue,
        today_transaction_count: summary.today_transaction_count,
        low_stock_count: summary.low_stock_count,
        ppn_collected_this_month: summary.ppn_collected_this_month,
    }))
}
