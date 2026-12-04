use axum::extract::{Extension, Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use possible_shared::{
    ApiError, CreatePurchaseOrderRequest, CreateStockTransferRequest, PurchaseOrderDto,
    StockAdjustmentRequest, StockLevelDto, StockTransferDto, StockTransferItemDto, StockTransferListItemDto,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::middleware::TenantContext;
use crate::state::AppState;
use crate::tenant_guard::{ensure_outlet, ensure_products};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/levels", get(list_stock_levels))
        .route("/adjustments", post(create_adjustment))
        .route("/purchase-orders", post(create_purchase_order))
        .route("/purchase-orders/:id/receive", post(receive_purchase_order))
        .route("/transfers", get(list_transfers).post(create_transfer))
        .route("/transfers/:id/items", get(list_transfer_items))
        .route("/transfers/:id/dispatch", post(dispatch_transfer))
        .route("/transfers/:id/complete", post(complete_transfer))
        .route("/transfers/:id/cancel", post(cancel_transfer))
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
    let rows = possible_db::repo::stock_adjustments::list_stock_for_outlet(&state.pool, ctx.company_id, params.outlet_id)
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
    ensure_outlet(&state.pool, ctx.company_id, req.outlet_id).await?;
    ensure_products(&state.pool, ctx.company_id, [(req.product_id, req.variant_id)]).await?;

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

    // Audit log DI DALAM transaction yang sama dengan adjustment — atomic:
    // kalau salah satu gagal, keduanya rollback. Adjustment manual adalah
    // titik yang paling rawan dipakai menutupi kehilangan/pencurian, jadi
    // WAJIB tercatat siapa yang melakukan, bukan opsional seperti price_change.
    possible_db::repo::audit_logs::record_audit_log_tx(
        &mut tx,
        ctx.company_id,
        Some(ctx.user_id),
        "stock_adjustment",
        "stock_level",
        Some(req.product_id),
        None, // tidak ada "old_value" tunggal — adjustment adalah delta, bukan replace
        Some(serde_json::json!({ "outlet_id": req.outlet_id, "quantity_delta": req.quantity_delta, "note": req.note })),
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
    ensure_outlet(&state.pool, ctx.company_id, req.outlet_id).await?;
    ensure_products(&state.pool, ctx.company_id, req.items.iter().map(|i| (i.product_id, i.variant_id))).await?;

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
    possible_db::repo::purchase_orders::receive_purchase_order(&state.pool, ctx.company_id, id, ctx.user_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(()))
}

/// POST /api/v1/stock/transfers — buat transfer draft ('pending'), belum
/// mempengaruhi stock. HANYA owner/admin/supervisor (keputusan logistik antar outlet).
async fn create_transfer(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<CreateStockTransferRequest>,
) -> Result<Json<StockTransferDto>, Json<ApiError>> {
    if !ctx.can_manage_master_data() {
        return Err(to_err(
            "forbidden",
            "Hanya owner/admin/supervisor yang boleh membuat transfer stock",
        ));
    }

    if req.from_outlet_id == req.to_outlet_id {
        return Err(to_err(
            "validation_error",
            "Outlet asal dan tujuan tidak boleh sama",
        ));
    }

    if req.items.is_empty() {
        return Err(to_err("validation_error", "Transfer harus punya minimal 1 item"));
    }
    ensure_outlet(&state.pool, ctx.company_id, req.from_outlet_id).await?;
    ensure_outlet(&state.pool, ctx.company_id, req.to_outlet_id).await?;
    ensure_products(&state.pool, ctx.company_id, req.items.iter().map(|i| (i.product_id, i.variant_id))).await?;

    let items: Vec<possible_db::repo::stock_transfers::StockTransferItemInput> = req
        .items
        .iter()
        .map(|i| possible_db::repo::stock_transfers::StockTransferItemInput {
            product_id: i.product_id,
            variant_id: i.variant_id,
            quantity: i.quantity,
        })
        .collect();

    let row = possible_db::repo::stock_transfers::create_stock_transfer(
        &state.pool,
        ctx.company_id,
        req.from_outlet_id,
        req.to_outlet_id,
        ctx.user_id,
        &items,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(StockTransferDto {
        id: row.id,
        from_outlet_id: row.from_outlet_id,
        to_outlet_id: row.to_outlet_id,
        status: row.status,
    }))
}

/// POST /api/v1/stock/transfers/:id/dispatch — pending -> in_transit,
/// KURANGI stock outlet asal sekarang. Boleh semua role (staf gudang yang
/// fisik mengirim barang), bukan keputusan master data.
async fn dispatch_transfer(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<()>, Json<ApiError>> {
    possible_db::repo::stock_transfers::dispatch_stock_transfer(&state.pool, ctx.company_id, id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;
    Ok(Json(()))
}

/// GET /api/v1/stock/transfers — list semua transfer milik company, join nama
/// outlet. Semua role boleh baca (staf gudang perlu lihat transfer apa yang
/// perlu di-dispatch/di-complete).
async fn list_transfers(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
) -> Result<Json<Vec<StockTransferListItemDto>>, Json<ApiError>> {
    let rows = possible_db::repo::stock_transfers::list_stock_transfers(&state.pool, ctx.company_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(rows.into_iter().map(|r| StockTransferListItemDto {
        id: r.id,
        from_outlet_name: r.from_outlet_name,
        to_outlet_name: r.to_outlet_name,
        status: r.status,
        created_at: r.created_at,
    }).collect()))
}

/// GET /api/v1/stock/transfers/:id/items — detail item dalam satu transfer.
async fn list_transfer_items(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<StockTransferItemDto>>, Json<ApiError>> {
    let rows = possible_db::repo::stock_transfers::list_stock_transfer_items(&state.pool, ctx.company_id, id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(rows.into_iter().map(|r| StockTransferItemDto {
        product_name: r.product_name,
        quantity: r.quantity,
    }).collect()))
}

/// POST /api/v1/stock/transfers/:id/complete — in_transit -> completed,
/// TAMBAH stock outlet tujuan. Boleh semua role (staf outlet tujuan yang
/// menerima barang secara fisik).
async fn complete_transfer(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<()>, Json<ApiError>> {
    possible_db::repo::stock_transfers::complete_stock_transfer(&state.pool, ctx.company_id, id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;
    Ok(Json(()))
}

/// POST /api/v1/stock/transfers/:id/cancel — HANYA dari status 'pending'.
/// HANYA owner/admin/supervisor (membatalkan keputusan logistik).
async fn cancel_transfer(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<()>, Json<ApiError>> {
    if !ctx.can_manage_master_data() {
        return Err(to_err(
            "forbidden",
            "Hanya owner/admin/supervisor yang boleh membatalkan transfer stock",
        ));
    }

    possible_db::repo::stock_transfers::cancel_stock_transfer(&state.pool, ctx.company_id, id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;
    Ok(Json(()))
}
