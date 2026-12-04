//! Upload & serve QRIS statis per outlet — disimpan di local disk server
//! (keputusan: local disk, bukan S3, untuk kesederhanaan awal — lihat README
//! untuk catatan keterbatasan skala multi-server).
//!
//! Struktur folder: {QRIS_UPLOAD_DIR}/{company_id}/{outlet_id}/{uuid}.{ext}
//! UUID sebagai nama file (bukan nama asli) untuk hindari path traversal dan
//! konflik nama file dari upload berbeda.

use crate::error::AppError;
use axum::body::Bytes;
use axum::extract::{Extension, Multipart, Path, Query, State};
use axum::http::{header, HeaderMap};
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use possible_shared::{ApiError, CreateOutletRequest, OutletDto, OutletQrisAssetDto, UpdateOutletRequest};
use serde::Deserialize;
use uuid::Uuid;

use crate::middleware::TenantContext;
use crate::state::AppState;
use crate::tenant_guard::ensure_outlet;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_outlets).post(create_outlet))
        .route("/:outlet_id", put(update_outlet))
        .route("/:outlet_id/qris-asset", post(upload_qris_asset).get(get_qris_asset_metadata))
        .route("/:outlet_id/qris-image", get(serve_qris_image))
}

fn to_err(code: &str, msg: impl Into<String>) -> AppError {
    AppError(ApiError {
        code: code.to_string(),
        message: msg.into(),
    })
}

fn upload_root() -> String {
    std::env::var("QRIS_UPLOAD_DIR").unwrap_or_else(|_| "./uploads/qris".to_string())
}

#[derive(Debug, Deserialize)]
struct ListOutletsQuery {
    #[serde(default)]
    include_inactive: bool,
}

fn to_dto(r: possible_db::repo::outlets::OutletRow) -> OutletDto {
    OutletDto {
        id: r.id,
        name: r.name,
        address: r.address,
        phone: r.phone,
        is_active: r.is_active,
    }
}

/// String kosong / spasi saja dianggap "tidak diisi" (NULL di DB).
fn blank_to_none(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn validated_name(name: &str) -> Result<String, AppError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(to_err("validation_error", "Nama outlet wajib diisi"));
    }
    if name.chars().count() > 100 {
        return Err(to_err("validation_error", "Nama outlet maksimal 100 karakter"));
    }
    Ok(name.to_string())
}

/// GET /api/v1/outlets — list outlet aktif milik company (dari token).
/// Semua role boleh baca — dipakai untuk dropdown pilihan outlet di berbagai
/// tempat (upload QRIS, laporan, dll).
///
/// `?include_inactive=true` (halaman master data outlet) ikut menampilkan
/// outlet nonaktif — HANYA untuk owner/admin/supervisor; role lain tetap
/// hanya melihat outlet aktif.
async fn list_outlets(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Query(q): Query<ListOutletsQuery>,
) -> Result<Json<Vec<OutletDto>>, AppError> {
    let include_inactive = q.include_inactive && ctx.can_manage_master_data();
    let rows = possible_db::repo::outlets::list_outlets_filtered(&state.pool, ctx.company_id, include_inactive)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(rows.into_iter().map(to_dto).collect()))
}

/// POST /api/v1/outlets — tambah outlet baru, HANYA owner/admin/supervisor.
async fn create_outlet(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Json(req): Json<CreateOutletRequest>,
) -> Result<Json<OutletDto>, AppError> {
    if !ctx.can_manage_master_data() {
        return Err(to_err("forbidden", "Hanya owner/admin/supervisor yang boleh menambah outlet"));
    }
    let name = validated_name(&req.name)?;
    let address = blank_to_none(req.address);
    let phone = blank_to_none(req.phone);

    let row = possible_db::repo::outlets::insert_outlet(
        &state.pool,
        ctx.company_id,
        &name,
        address.as_deref(),
        phone.as_deref(),
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    let new_value = serde_json::json!({ "name": row.name, "address": row.address, "phone": row.phone });
    if let Err(e) = possible_db::repo::audit_logs::record_audit_log(
        &state.pool,
        ctx.company_id,
        Some(ctx.user_id),
        "outlet_create",
        "outlet",
        Some(row.id),
        None,
        Some(new_value),
    )
    .await
    {
        tracing::warn!("Gagal mencatat audit log outlet_create untuk outlet {}: {e}", row.id);
    }

    Ok(Json(to_dto(row)))
}

/// PUT /api/v1/outlets/:outlet_id — ubah nama/alamat/telepon dan status aktif,
/// HANYA owner/admin/supervisor. Menonaktifkan outlet = soft delete; outlet
/// tidak pernah dihapus permanen karena dirujuk transaksi, stock dan user.
async fn update_outlet(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(outlet_id): Path<Uuid>,
    Json(req): Json<UpdateOutletRequest>,
) -> Result<Json<OutletDto>, AppError> {
    if !ctx.can_manage_master_data() {
        return Err(to_err("forbidden", "Hanya owner/admin/supervisor yang boleh mengubah outlet"));
    }
    let name = validated_name(&req.name)?;
    let address = blank_to_none(req.address);
    let phone = blank_to_none(req.phone);

    let before = possible_db::repo::outlets::find_outlet_by_id(&state.pool, ctx.company_id, outlet_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .ok_or_else(|| to_err("not_found", "Outlet tidak ditemukan"))?;

    let row = possible_db::repo::outlets::update_outlet(
        &state.pool,
        ctx.company_id,
        outlet_id,
        &name,
        address.as_deref(),
        phone.as_deref(),
        req.is_active,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?
    .ok_or_else(|| to_err("not_found", "Outlet tidak ditemukan"))?;

    let old_value = serde_json::json!({
        "name": before.name, "address": before.address, "phone": before.phone, "is_active": before.is_active,
    });
    let new_value = serde_json::json!({
        "name": row.name, "address": row.address, "phone": row.phone, "is_active": row.is_active,
    });
    if old_value != new_value {
        if let Err(e) = possible_db::repo::audit_logs::record_audit_log(
            &state.pool,
            ctx.company_id,
            Some(ctx.user_id),
            "outlet_update",
            "outlet",
            Some(outlet_id),
            Some(old_value),
            Some(new_value),
        )
        .await
        {
            tracing::warn!("Gagal mencatat audit log outlet_update untuk outlet {outlet_id}: {e}");
        }
    }

    Ok(Json(to_dto(row)))
}

/// POST /api/v1/outlets/:outlet_id/qris-asset — HANYA owner/admin/supervisor.
/// multipart/form-data dengan field "file" (image/png atau image/jpeg).
async fn upload_qris_asset(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(outlet_id): Path<Uuid>,
    mut multipart: Multipart,
) -> Result<Json<OutletQrisAssetDto>, AppError> {
    if !ctx.can_manage_master_data() {
        return Err(to_err(
            "forbidden",
            "Hanya owner/admin/supervisor yang boleh mengubah QRIS statis outlet",
        ));
    }
    // Cek SEBELUM menulis file ke disk — outlet milik company lain tidak
    // boleh sampai membuat folder/file di bawah upload root.
    ensure_outlet(&state.pool, ctx.company_id, outlet_id).await?;

    let mut file_bytes: Option<Bytes> = None;
    let mut content_type = String::new();
    let mut original_filename = String::new();

    while let Ok(Some(field)) = multipart.next_field().await {
        if field.name() == Some("file") {
            content_type = field.content_type().unwrap_or("application/octet-stream").to_string();
            original_filename = field.file_name().unwrap_or("qris.png").to_string();
            file_bytes = Some(
                field
                    .bytes()
                    .await
                    .map_err(|e| to_err("upload_error", format!("Gagal membaca file: {e}")))?,
            );
        }
    }

    let bytes = file_bytes.ok_or_else(|| to_err("validation_error", "Field 'file' tidak ditemukan di request"))?;

    // Validasi content-type — hanya gambar, mencegah upload file arbitrary
    // yang bisa jadi vektor serangan (misal .html yang dieksekusi browser
    // kalau di-serve tanpa Content-Disposition yang benar).
    if content_type != "image/png" && content_type != "image/jpeg" {
        return Err(to_err(
            "validation_error",
            format!("Tipe file '{content_type}' tidak didukung — hanya PNG atau JPEG"),
        ));
    }

    // Batas ukuran wajar untuk gambar QR (biasanya < 500KB) — cegah upload
    // file besar yang tidak masuk akal untuk sebuah QR code.
    const MAX_SIZE_BYTES: usize = 5 * 1024 * 1024; // 5MB
    if bytes.len() > MAX_SIZE_BYTES {
        return Err(to_err("validation_error", "Ukuran file maksimal 5MB"));
    }

    let ext = if content_type == "image/png" { "png" } else { "jpg" };
    let file_uuid = Uuid::new_v4();
    let relative_dir = format!("{}/{}", ctx.company_id, outlet_id);
    let relative_path = format!("{relative_dir}/{file_uuid}.{ext}");
    let absolute_dir = format!("{}/{}", upload_root(), relative_dir);
    let absolute_path = format!("{}/{}.{}", absolute_dir, file_uuid, ext);

    tokio::fs::create_dir_all(&absolute_dir)
        .await
        .map_err(|e| to_err("io_error", format!("Gagal membuat folder upload: {e}")))?;

    tokio::fs::write(&absolute_path, &bytes)
        .await
        .map_err(|e| to_err("io_error", format!("Gagal menyimpan file: {e}")))?;

    let row = possible_db::repo::qris_assets::upload_qris_asset(
        &state.pool,
        ctx.company_id,
        outlet_id,
        &relative_path,
        &original_filename,
        &content_type,
        ctx.user_id,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(OutletQrisAssetDto {
        id: row.id,
        outlet_id: row.outlet_id,
        image_url: format!("/api/v1/outlets/{outlet_id}/qris-image"),
        original_filename: row.original_filename,
    }))
}

/// GET /api/v1/outlets/:outlet_id/qris-asset — metadata (ada/tidak ada QRIS
/// statis aktif), dipakai frontend untuk tahu apakah opsi "QRIS Statis"
/// perlu ditampilkan di pilihan metode bayar.
async fn get_qris_asset_metadata(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(outlet_id): Path<Uuid>,
) -> Result<Json<OutletQrisAssetDto>, AppError> {
    let row = possible_db::repo::qris_assets::find_active_qris_asset(&state.pool, ctx.company_id, outlet_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .ok_or_else(|| to_err("not_found", "Outlet ini belum punya QRIS statis"))?;

    Ok(Json(OutletQrisAssetDto {
        id: row.id,
        outlet_id: row.outlet_id,
        image_url: format!("/api/v1/outlets/{outlet_id}/qris-image"),
        original_filename: row.original_filename,
    }))
}

/// GET /api/v1/outlets/:outlet_id/qris-image — serve file gambar langsung.
/// Gambar ditampilkan ke PELANGGAN lewat <img> di browser kasir, tapi request-
/// nya tetap dari kasir yang login (lewat tenant_resolver, perlu JWT valid),
/// jadi company_id dari token tetap dipakai untuk filter: kasir company A
/// tidak bisa mengambil QRIS outlet company B.
async fn serve_qris_image(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Path(outlet_id): Path<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    let row = possible_db::repo::qris_assets::find_active_qris_asset(&state.pool, ctx.company_id, outlet_id)
        .await
        .map_err(|e| to_err("db_error", e.to_string()))?
        .ok_or_else(|| to_err("not_found", "Outlet ini belum punya QRIS statis"))?;

    let absolute_path = format!("{}/{}", upload_root(), row.file_path);
    let bytes = tokio::fs::read(&absolute_path)
        .await
        .map_err(|e| to_err("io_error", format!("Gagal membaca file gambar: {e}")))?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        row.content_type.parse().unwrap_or(header::HeaderValue::from_static("application/octet-stream")),
    );
    // Cache pendek — gambar bisa diganti admin kapan saja, jangan cache
    // terlalu lama di browser kasir.
    headers.insert(header::CACHE_CONTROL, header::HeaderValue::from_static("private, max-age=300"));

    Ok((headers, bytes))
}
