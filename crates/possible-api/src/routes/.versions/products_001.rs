use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use possible_shared::{ApiError, ProductDto};
use uuid::Uuid;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_products))
        .route("/:id", get(get_product))
        .route("/barcode/:code", get(get_product_by_barcode))
}

/// GET /api/v1/products
/// TODO Fase 1: tambahkan filter by category, pagination.
async fn list_products(
    State(_state): State<AppState>,
) -> Result<Json<Vec<ProductDto>>, Json<ApiError>> {
    Ok(Json(vec![]))
}

/// GET /api/v1/products/:id
async fn get_product(
    State(_state): State<AppState>,
    Path(_id): Path<Uuid>,
) -> Result<Json<ProductDto>, Json<ApiError>> {
    Err(Json(ApiError {
        code: "not_found".into(),
        message: "Produk tidak ditemukan".into(),
    }))
}

/// GET /api/v1/products/barcode/:code — untuk scan barcode di kasir
async fn get_product_by_barcode(
    State(_state): State<AppState>,
    Path(_code): Path<String>,
) -> Result<Json<ProductDto>, Json<ApiError>> {
    Err(Json(ApiError {
        code: "not_found".into(),
        message: "Produk dengan barcode tersebut tidak ditemukan".into(),
    }))
}
