use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct OutletRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub address: Option<String>,
    pub is_active: bool,
}

pub async fn list_outlets(pool: &PgPool, company_id: Uuid) -> Result<Vec<OutletRow>, sqlx::Error> {
    sqlx::query_as::<_, OutletRow>(
        r#"
        SELECT id, company_id, name, address, is_active
        FROM outlets
        WHERE company_id = $1 AND is_active = true
        ORDER BY name
        "#,
    )
    .bind(company_id)
    .fetch_all(pool)
    .await
}

pub async fn find_outlet_by_id(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<OutletRow>, sqlx::Error> {
    sqlx::query_as::<_, OutletRow>(
        r#"SELECT id, company_id, name, address, is_active FROM outlets WHERE id = $1 AND company_id = $2"#,
    )
    .bind(id)
    .bind(company_id)
    .fetch_optional(pool)
    .await
}
