use axum::extract::{Extension, Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use possible_shared::{
    ApiError, CashierShiftDto, CashierShiftReportItemDto, CloseShiftRequest,
    ExpectedCashPreviewDto, OpenShiftRequest,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::middleware::TenantContext;
use crate::state::AppState;
use crate::tenant_guard::ensure_outlet;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_shift_report).post(open_shift))
        .route("/current", get(get_current_shift))
        .route("/:id/preview", get(preview_expected_cash))
        .route("/:id/close", post(close_shift))
}

fn to_err(code: &str, msg: impl Into<String>) -> Json<ApiError> {
    Json(ApiError {
        code: code.to_string(),
        message: msg.into(),
    })
}

fn to_dto(row: possible_db::repo::cashier_shifts::CashierShiftRow) -> CashierShiftDto {
    CashierShiftDto {
        id: row.id,
        outlet_id: row.outlet_id,
        cashier_id: row.cashier_id,
        opening_cash: row.opening_cash,
        closing_cash: row.closing_cash,
        expected_cash: row.expected_cash,
        cash_difference: row.cash_difference,
        opened_at: row.opened_at,
        closed_at: row.closed_at,
        status: row.status,
    }
}

#[derive(Debug, Deserialize)]
pub struct ShiftReportQuery {
    pub outlet_id: Uuid,
    #[serde(default = "default_report_limit")]
    pub limit: i64,
}

fn default_report_limit() -> i64 {
    100
}

/// GET /api/v1/cashier-shifts?outlet_id=...&limit=... — laporan riwayat
/// shift per outlet, dengan nama kasir (bukan UUID mentah). HANYA
/// owner/admin/supervisor — kasir biasa cukup lihat shift-nya sendiri lewat
/// /current, laporan lintas-kasir adalah visibilitas manajerial.
async fn list_shift_report(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Query(params): Query<ShiftReportQuery>,
) -> Result<Json<Vec<CashierShiftReportItemDto>>, Json<ApiError>> {
    if !ctx.can_manage_master_data() {
        return Err(to_err("forbidden", "Hanya owner/admin/supervisor yang boleh melihat laporan shift"));
    }

    let rows = possible_db::repo::cashier_shifts::list_shifts_with_cashier_name(&state.pool, ctx.company_id, params.outlet_id, params.limit)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(rows.into_iter().map(|r| CashierShiftReportItemDto {
        id: r.id,
        outlet_id: r.outlet_id,
        cashier_name: r.cashier_name,
        opening_cash: r.opening_cash,
        closing_cash: r.closing_cash,
        expected_cash: r.expected_cash,
        cash_difference: r.cash_difference,
        opened_at: r.opened_at,
        closed_at: r.closed_at,
        status: r.status,
    }).collect()))
}

/// POST /api/v1/cashier-shifts — buka shift baru. Semua role boleh (kasir
/// sendiri yang membuka shift-nya, bukan keputusan master data admin).
/// DITOLAK jika kasir ini SUDAH punya shift 'open' lain — satu kasir tidak
/// boleh punya 2 shift terbuka bersamaan (reconciliation jadi ambigu).
async fn open_shift(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<OpenShiftRequest>,
) -> Result<Json<CashierShiftDto>, Json<ApiError>> {
    if let Some(existing) = possible_db::repo::cashier_shifts::find_open_shift_for_cashier(&state.pool, ctx.user_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
    {
        return Err(to_err(
            "shift_already_open",
            format!("Anda masih punya shift terbuka (id: {}) — tutup shift itu dulu sebelum membuka yang baru", existing.id),
        ));
    }

    ensure_outlet(&state.pool, ctx.company_id, req.outlet_id).await?;

    let row = possible_db::repo::cashier_shifts::open_shift(&state.pool, ctx.company_id, req.outlet_id, ctx.user_id, req.opening_cash)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(to_dto(row)))
}

/// GET /api/v1/cashier-shifts/current — shift 'open' milik user yang login
/// saat ini, kalau ada. Dipakai UI kasir untuk tahu apakah perlu tampilkan
/// "buka shift" atau "tutup shift" saat halaman dimuat.
async fn get_current_shift(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
) -> Result<Json<Option<CashierShiftDto>>, Json<ApiError>> {
    let row = possible_db::repo::cashier_shifts::find_open_shift_for_cashier(&state.pool, ctx.user_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(row.map(to_dto)))
}

/// GET /api/v1/cashier-shifts/:id/preview — lihat perkiraan uang tunai di
/// laci SAAT INI (tanpa menutup shift). Dipakai kasir untuk cek sebelum
/// benar-benar tutup shift (misal mau tahu dulu berapa yang "seharusnya"
/// ada sebelum menghitung uang fisik).
async fn preview_expected_cash(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<ExpectedCashPreviewDto>, Json<ApiError>> {
    let shift = possible_db::repo::cashier_shifts::find_open_shift_for_cashier(&state.pool, ctx.user_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .filter(|s| s.id == id)
        .ok_or_else(|| to_err("not_found", "Shift tidak ditemukan atau bukan milik Anda"))?;

    let cash_sales = possible_db::repo::cashier_shifts::calculate_cash_sales_since(&state.pool, ctx.user_id, shift.opened_at)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(ExpectedCashPreviewDto {
        opening_cash: shift.opening_cash,
        cash_sales_so_far: cash_sales,
        expected_cash: shift.opening_cash + cash_sales,
    }))
}

/// POST /api/v1/cashier-shifts/:id/close — tutup shift, hitung selisih kas.
/// TIDAK dibatasi can_manage_master_data() — kasir sendiri yang menutup
/// shift-nya. Validasi kepemilikan (shift ini milik user yang login) dicek
/// implisit lewat find_open_shift_for_cashier yang filter by cashier_id.
async fn close_shift(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
    Json(req): Json<CloseShiftRequest>,
) -> Result<Json<CashierShiftDto>, Json<ApiError>> {
    let owned_shift = possible_db::repo::cashier_shifts::find_open_shift_for_cashier(&state.pool, ctx.user_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .filter(|s| s.id == id)
        .ok_or_else(|| to_err("not_found", "Shift tidak ditemukan, bukan milik Anda, atau sudah ditutup"))?;

    let row = possible_db::repo::cashier_shifts::close_shift(&state.pool, owned_shift.id, req.closing_cash)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    // Catat audit log kalau selisih kas SIGNIFIKAN (> Rp 10.000) — selisih
    // kecil biasa terjadi (pembulatan, kembalian), tapi selisih besar perlu
    // jejak untuk ditinjau (lihat pola audit_logger yang sudah dibangun
    // sebelumnya untuk price_change/stock_adjustment/void_transaction).
    if let Some(diff) = row.cash_difference {
        if diff.abs() > rust_decimal::Decimal::new(10_000, 0) {
            if let Err(e) = possible_db::repo::audit_logs::record_audit_log(
                &state.pool,
                ctx.company_id,
                Some(ctx.user_id),
                "cashier_shift_discrepancy",
                "cashier_shift",
                Some(row.id),
                Some(serde_json::json!({ "expected_cash": row.expected_cash })),
                Some(serde_json::json!({ "closing_cash": row.closing_cash, "cash_difference": diff })),
            )
            .await
            {
                tracing::warn!("Gagal mencatat audit log selisih kas shift {}: {e}", row.id);
            }
        }
    }

    Ok(Json(to_dto(row)))
}
