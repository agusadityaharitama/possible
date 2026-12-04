//! Validasi kepemilikan tenant untuk ID yang dikirim client (body/query) —
//! outlet_id, category_id, product_id/variant_id. Dipanggil handler SEBELUM
//! memakai ID tersebut untuk menulis data, supaya user company A tidak bisa
//! menulis ke outlet/produk company B dengan mengirim UUID milik B.
//!
//! ID milik company lain dibalas "not_found" (bukan "forbidden") supaya API
//! tidak membocorkan bahwa UUID tersebut ada di tenant lain.

use axum::Json;
use possible_shared::ApiError;
use sqlx::PgPool;
use uuid::Uuid;

fn to_err(code: &str, msg: impl Into<String>) -> Json<ApiError> {
    Json(ApiError {
        code: code.to_string(),
        message: msg.into(),
    })
}

pub async fn ensure_outlet(pool: &PgPool, company_id: Uuid, outlet_id: Uuid) -> Result<(), Json<ApiError>> {
    let owned = possible_db::repo::tenant::outlet_belongs_to_company(pool, company_id, outlet_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;
    if owned {
        Ok(())
    } else {
        Err(to_err("not_found", "Outlet tidak ditemukan"))
    }
}

/// `None` (tanpa kategori / tanpa parent) selalu lolos.
pub async fn ensure_category(
    pool: &PgPool,
    company_id: Uuid,
    category_id: Option<Uuid>,
) -> Result<(), Json<ApiError>> {
    let Some(category_id) = category_id else {
        return Ok(());
    };
    let owned = possible_db::repo::tenant::category_belongs_to_company(pool, company_id, category_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;
    if owned {
        Ok(())
    } else {
        Err(to_err("not_found", "Kategori tidak ditemukan"))
    }
}

/// `items` = pasangan (product_id, variant_id) dari request.
pub async fn ensure_products(
    pool: &PgPool,
    company_id: Uuid,
    items: impl IntoIterator<Item = (Uuid, Option<Uuid>)>,
) -> Result<(), Json<ApiError>> {
    let (product_ids, variant_ids): (Vec<Uuid>, Vec<Option<Uuid>>) = items.into_iter().unzip();
    let variant_ids: Vec<Uuid> = variant_ids.into_iter().flatten().collect();

    let mut conn = pool.acquire().await.map_err(|e| to_err("db_error", e.to_string()))?;
    let owned = possible_db::repo::tenant::products_belong_to_company(&mut conn, company_id, &product_ids, &variant_ids)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;
    if owned {
        Ok(())
    } else {
        Err(to_err("not_found", "Satu atau lebih produk/varian tidak ditemukan"))
    }
}
