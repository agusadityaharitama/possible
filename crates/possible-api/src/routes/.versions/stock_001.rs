use axum::extract::{Extension, Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use possible_shared::{
    ApiError, CreatePurchaseOrderRequest, PurchaseOrderDto, StockAdjustmentRequest, StockLevelDto,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::middleware::TenantContext;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/levels", get(list_stock_levels))
        .route("/adjustments", post(create_adjustment))
        .route("/purchase-orders", post(create_purchase_order))
        .route("/purchase-orders/:id/receive", post(receive_purchase_order))
}

fn to_err(code: &str, msg: impl Into<String>) -> Json<ApiError> {
    Json(ApiError {
        code: code.to_string(),
        message: msg.into(),
    })
}

#[derive(Debug, Deserialize)]
pub struct StockLevelsQuery {
    pub outlet_id: Uuid,
}

/// GET /api/v1/stock/levels?outlet_id=... — semua role boleh baca (kasir perlu
/// tahu stock sebelum jual, misal untuk warning "stock tipis").
async fn list_stock_levels(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Query(params): Query<StockLevelsQuery>,
) -> Result<Json<Vec<StockLevelDto>>, Json<ApiError>> {
    let mut conn = state
        .pool
        .acquire()
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;
    possible_db::set_tenant_context(&mut conn, ctx.company_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    let rows = possible_db::repo::stock_adjustments::list_stock_for_outlet(&state.pool, params.outlet_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(
        rows.into_iter()
            .map(|r| StockLevelDto {
                product_id: r.product_id,
                variant_id: r.variant_id,
                product_name: r.product_name,
                quantity: r.quantity,
                min_stock_alert: r.min_stock_alert,
            })
            .collect(),
    ))
}

/// POST /api/v1/stock/adjustments — HANYA owner/admin/supervisor.
/// Kasir TIDAK boleh adjustment manual (hanya lewat transaksi jual/retur) —
/// mencegah kasir menutupi kehilangan/pencurian dengan adjustment sendiri.
async fn create_adjustment(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<StockAdjustmentRequest>,
) -> Result<Json<()>, Json<ApiError>> {
    if !ctx.can_manage_master_data() {
        return Err(to_err(
            "forbidden",
            "Hanya owner/admin/supervisor yang boleh melakukan adjustment stock manual",
        ));
    }

    let mut tx = state
        .pool
        .begin()
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    possible_db::repo::stock_adjustments::record_adjustment(
        &mut tx,
        ctx.company_id,
        req.outlet_id,
        req.product_id,
        req.variant_id,
        req.quantity_delta,
        req.note.as_deref(),
        ctx.user_id,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    tx.commit()
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(()))
}

/// POST /api/v1/stock/purchase-orders — buat PO draft (belum pengaruhi stock).
/// HANYA owner/admin/supervisor.
async fn create_purchase_order(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<CreatePurchaseOrderRequest>,
) -> Result<Json<PurchaseOrderDto>, Json<ApiError>> {
    if !ctx.can_manage_master_data() {
        return Err(to_err(
            "forbidden",
            "Hanya owner/admin/supervisor yang boleh membuat purchase order",
        ));
    }

    if req.items.is_empty() {
        return Err(to_err("validation_error", "Purchase order harus punya minimal 1 item"));
    }

    let items: Vec<possible_db::repo::purchase_orders::PurchaseOrderItemInput> = req
        .items
        .iter()
        .map(|i| possible_db::repo::purchase_orders::PurchaseOrderItemInput {
            product_id: i.product_id,
            variant_id: i.variant_id,
            quantity: i.quantity,
            unit_cost: i.unit_cost,
        })
        .collect();

    let row = possible_db::repo::purchase_orders::create_purchase_order(
        &state.pool,
        ctx.company_id,
        req.outlet_id,
        req.supplier_name.as_deref(),
        ctx.user_id,
        &items,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(PurchaseOrderDto {
        id: row.id,
        outlet_id: row.outlet_id,
        supplier_name: row.supplier_name,
        status: row.status,
        total_cost: row.total_cost,
    }))
}

/// POST /api/v1/stock/purchase-orders/:id/receive — tandai PO diterima,
/// INI yang benar-benar menambah stock. Semua role boleh (termasuk cashier/
/// staff gudang yang menerima barang fisik), TIDAK dibatasi can_manage_master_data
/// karena menerima barang adalah operasi fisik harian, bukan mengubah master data.
async fn receive_purchase_order(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<()>, Json<ApiError>> {
    possible_db::repo::purchase_orders::receive_purchase_order(&state.pool, id, ctx.user_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(()))
}
