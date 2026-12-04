use axum::extract::{Extension, Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use possible_shared::{ApiError, CreateProductRequest, ProductDto, UpdateProductRequest};
use uuid::Uuid;

use crate::middleware::TenantContext;
use crate::state::AppState;
use crate::tenant_guard::ensure_category;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_products).post(create_product))
        .route("/:id", get(get_product).put(update_product).delete(delete_product))
        .route("/barcode/:code", get(get_product_by_barcode))
}

fn to_err(code: &str, msg: impl Into<String>) -> Json<ApiError> {
    Json(ApiError {
        code: code.to_string(),
        message: msg.into(),
    })
}

fn to_dto(row: possible_db::ProductRow) -> ProductDto {
    ProductDto {
        id: row.id,
        category_id: row.category_id,
        sku: row.sku,
        barcode: row.barcode,
        name: row.name,
        unit: row.unit,
        sell_price: row.sell_price,
        tax_inclusive: row.tax_inclusive,
        track_stock: row.track_stock,
    }
}

/// GET /api/v1/products — semua role boleh baca (kasir butuh ini untuk cari produk).
async fn list_products(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
) -> Result<Json<Vec<ProductDto>>, Json<ApiError>> {
    let rows = possible_db::repo::products::list_products(&state.pool, ctx.company_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(rows.into_iter().map(to_dto).collect()))
}

/// POST /api/v1/products — HANYA owner/admin/supervisor.
async fn create_product(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<CreateProductRequest>,
) -> Result<Json<ProductDto>, Json<ApiError>> {
    if !ctx.can_manage_master_data() {
        return Err(to_err("forbidden", "Hanya owner/admin/supervisor yang boleh menambah produk"));
    }
    ensure_category(&state.pool, ctx.company_id, req.category_id).await?;

    let row = possible_db::repo::products::insert_product(
        &state.pool,
        ctx.company_id,
        req.category_id,
        &req.sku,
        req.barcode.as_deref(),
        &req.name,
        &req.unit,
        req.cost_price,
        req.sell_price,
        req.tax_inclusive,
        req.track_stock,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(to_dto(row)))
}

/// GET /api/v1/products/:id
async fn get_product(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<ProductDto>, Json<ApiError>> {
    let row = possible_db::repo::products::find_by_id(&state.pool, ctx.company_id, id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .ok_or_else(|| to_err("not_found", "Produk tidak ditemukan"))?;

    Ok(Json(to_dto(row)))
}

/// PUT /api/v1/products/:id — HANYA owner/admin/supervisor. SKU tidak bisa diubah
/// lewat endpoint ini (SKU adalah identitas produk; ganti SKU = buat produk baru).
/// Jika `sell_price` berubah, catat audit log "price_change" dengan old/new
/// value — mutasi harga adalah titik yang paling sering jadi sumber dispute
/// atau kecurangan (misal kasir diam-diam menurunkan harga produk sendiri).
async fn update_product(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateProductRequest>,
) -> Result<Json<ProductDto>, Json<ApiError>> {
    if !ctx.can_manage_master_data() {
        return Err(to_err("forbidden", "Hanya owner/admin/supervisor yang boleh mengubah produk"));
    }

    // Ambil harga SEBELUM update, untuk dibandingkan dengan harga baru.
    let before = possible_db::repo::products::find_by_id(&state.pool, ctx.company_id, id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .ok_or_else(|| to_err("not_found", "Produk tidak ditemukan"))?;
    ensure_category(&state.pool, ctx.company_id, req.category_id).await?;

    let row = possible_db::repo::products::update_product(
        &state.pool,
        ctx.company_id,
        id,
        req.category_id,
        &req.name,
        req.barcode.as_deref(),
        &req.unit,
        req.cost_price,
        req.sell_price,
        req.tax_inclusive,
        req.track_stock,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?
    .ok_or_else(|| to_err("not_found", "Produk tidak ditemukan"))?;

    if before.sell_price != row.sell_price {
        let old_value = serde_json::json!({ "sell_price": before.sell_price });
        let new_value = serde_json::json!({ "sell_price": row.sell_price });

        // Audit log dicatat SETELAH update berhasil (bukan dalam transaction
        // yang sama) — kegagalan mencatat log tidak boleh membuat perubahan
        // harga yang sah jadi gagal total, hanya di-log sebagai warning untuk
        // ditinjau manual kalau terjadi.
        if let Err(e) = possible_db::repo::audit_logs::record_audit_log(
            &state.pool,
            ctx.company_id,
            Some(ctx.user_id),
            "price_change",
            "product",
            Some(id),
            Some(old_value),
            Some(new_value),
        )
        .await
        {
            tracing::warn!("Gagal mencatat audit log price_change untuk produk {id}: {e}");
        }
    }

    Ok(Json(to_dto(row)))
}

/// DELETE /api/v1/products/:id — soft delete (is_active = false), HANYA
/// owner/admin/supervisor. Produk TIDAK dihapus permanen supaya histori
/// transaction_items tetap valid.
async fn delete_product(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<()>, Json<ApiError>> {
    if !ctx.can_manage_master_data() {
        return Err(to_err("forbidden", "Hanya owner/admin/supervisor yang boleh menghapus produk"));
    }

    let deactivated = possible_db::repo::products::deactivate_product(&state.pool, ctx.company_id, id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    if !deactivated {
        return Err(to_err("not_found", "Produk tidak ditemukan"));
    }

    Ok(Json(()))
}

/// GET /api/v1/products/barcode/:code — untuk scan barcode di kasir
async fn get_product_by_barcode(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(code): Path<String>,
) -> Result<Json<ProductDto>, Json<ApiError>> {
    let row = possible_db::repo::products::find_by_barcode(&state.pool, ctx.company_id, &code)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .ok_or_else(|| to_err("not_found", "Produk dengan barcode tersebut tidak ditemukan"))?;

    Ok(Json(to_dto(row)))
}
