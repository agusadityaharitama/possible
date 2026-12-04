use axum::extract::{Extension, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use possible_shared::ApiError;
use serde::{Deserialize, Serialize};

use crate::middleware::TenantContext;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(list_audit_logs))
}

fn to_err(code: &str, msg: impl Into<String>) -> Json<ApiError> {
    Json(ApiError {
        code: code.to_string(),
        message: msg.into(),
    })
}

#[derive(Debug, Serialize)]
pub struct AuditLogDto {
    pub id: uuid::Uuid,
    pub user_id: Option<uuid::Uuid>,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<uuid::Uuid>,
    pub old_value: Option<serde_json::Value>,
    pub new_value: Option<serde_json::Value>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct AuditLogQuery {
    pub entity_type: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: i64,
}

fn default_limit() -> i64 {
    100
}

/// GET /api/v1/audit-logs?entity_type=...&limit=... — HANYA owner/admin
/// (bukan supervisor) yang boleh lihat log investigasi. Ini keputusan lebih
/// ketat daripada can_manage_master_data() biasa — audit log sendiri adalah
/// data sensitif (siapa melakukan apa), supervisor yang notabene bisa jadi
/// SUBJEK investigasi seharusnya tidak otomatis bisa lihat log tentang dirinya.
async fn list_audit_logs(
    State(state): State<AppState>,
    Extension(ctx): Extension<TenantContext>,
    Query(params): Query<AuditLogQuery>,
) -> Result<Json<Vec<AuditLogDto>>, Json<ApiError>> {
    if ctx.role != "owner" && ctx.role != "admin" {
        return Err(to_err("forbidden", "Hanya owner/admin yang boleh melihat audit log"));
    }

    let rows = possible_db::repo::audit_logs::list_audit_logs(
        &state.pool,
        ctx.company_id,
        params.entity_type.as_deref(),
        params.limit,
    )
    .await
    .map_err(|e| to_err("db_error", e.to_string()))?;

    Ok(Json(
        rows.into_iter()
            .map(|r| AuditLogDto {
                id: r.id,
                user_id: r.user_id,
                action: r.action,
                entity_type: r.entity_type,
                entity_id: r.entity_id,
                old_value: r.old_value,
                new_value: r.new_value,
                created_at: r.created_at,
            })
            .collect(),
    ))
}
