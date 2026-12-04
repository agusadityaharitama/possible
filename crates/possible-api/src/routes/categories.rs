use axum::extract::{Extension, Path, State};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use possible_shared::{ApiError, CategoryDto, CreateCategoryRequest, UpdateCategoryRequest};
use uuid::Uuid;

use crate::middleware::TenantContext;
use crate::state::AppState;
use crate::tenant_guard::ensure_category;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_categories).post(create_category))
        .route("/:id", put(update_category).delete(delete_category))
}

fn to_err(code: &str, msg: impl Into<String>) -> Json<ApiError> {
    Json(ApiError {
        code: code.to_string(),
        message: msg.into(),
    })
}

fn to_dto(row: possible_db::repo::categories::CategoryRow) -> CategoryDto {
    CategoryDto {
        id: row.id,
        parent_id: row.parent_id,
        name: row.name,
        sort_order: row.sort_order,
    }
}

/// GET /api/v1/categories — semua role (termasuk cashier) boleh baca.
async fn list_categories(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
) -> Result<Json<Vec<CategoryDto>>, Json<ApiError>> {
    let rows = possible_db::repo::categories::list_categories(&state.pool, ctx.company_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(rows.into_iter().map(to_dto).collect()))
}

/// POST /api/v1/categories — HANYA owner/admin/supervisor.
async fn create_category(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<CreateCategoryRequest>,
) -> Result<Json<CategoryDto>, Json<ApiError>> {
    if !ctx.can_manage_master_data() {
        return Err(to_err("forbidden", "Hanya owner/admin/supervisor yang boleh mengubah kategori"));
    }
    ensure_category(&state.pool, ctx.company_id, req.parent_id).await?;

    let row = possible_db::repo::categories::insert_category(
        &state.pool,
        ctx.company_id,
        req.parent_id,
        &req.name,
        req.sort_order.unwrap_or(0),
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(to_dto(row)))
}

/// PUT /api/v1/categories/:id — HANYA owner/admin/supervisor.
async fn update_category(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateCategoryRequest>,
) -> Result<Json<CategoryDto>, Json<ApiError>> {
    if !ctx.can_manage_master_data() {
        return Err(to_err("forbidden", "Hanya owner/admin/supervisor yang boleh mengubah kategori"));
    }

    ensure_category(&state.pool, ctx.company_id, req.parent_id).await?;

    let row = possible_db::repo::categories::update_category(
        &state.pool,
        ctx.company_id,
        id,
        &req.name,
        req.parent_id,
        req.sort_order,
    )
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .ok_or_else(|| to_err("not_found", "Kategori tidak ditemukan"))?;

    Ok(Json(to_dto(row)))
}

/// DELETE /api/v1/categories/:id — HANYA owner/admin/supervisor, ditolak jika
/// masih ada produk yang memakai kategori ini.
async fn delete_category(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(id): Path<Uuid>,
) -> Result<Json<()>, Json<ApiError>> {
    if !ctx.can_manage_master_data() {
        return Err(to_err("forbidden", "Hanya owner/admin/supervisor yang boleh menghapus kategori"));
    }

    let deleted = possible_db::repo::categories::delete_category(&state.pool, ctx.company_id, id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    if !deleted {
        return Err(to_err(
            "category_in_use",
            "Kategori masih dipakai oleh satu atau lebih produk — pindahkan produk tersebut dulu",
        ));
    }

    Ok(Json(()))
}
