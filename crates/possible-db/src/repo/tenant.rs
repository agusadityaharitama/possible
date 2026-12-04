//! Cek kepemilikan tenant untuk ID yang datang dari REQUEST (body/query/path),
//! misal `outlet_id`, `product_id`, `category_id`. Dipanggil SEBELUM mutasi
//! yang memakai ID tersebut, supaya user perusahaan A tidak bisa menulis ke
//! outlet/produk perusahaan B hanya dengan mengirim UUID milik B.
//!
//! Kenapa eksplisit di sini dan bukan mengandalkan RLS: aplikasi terkoneksi
//! sebagai owner tabel (`neondb_owner`, punya BYPASSRLS), jadi policy RLS
//! TIDAK pernah berlaku. Filter `company_id` eksplisit di setiap query adalah
//! lapisan isolasi tenant yang benar-benar aktif.

use sqlx::PgExecutor;
use uuid::Uuid;

pub async fn outlet_belongs_to_company<'e, E: PgExecutor<'e>>(
    executor: E,
    company_id: Uuid,
    outlet_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, bool>(
        r#"SELECT EXISTS (SELECT 1 FROM outlets WHERE id = $1 AND company_id = $2)"#,
    )
    .bind(outlet_id)
    .bind(company_id)
    .fetch_one(executor)
    .await
}

pub async fn category_belongs_to_company<'e, E: PgExecutor<'e>>(
    executor: E,
    company_id: Uuid,
    category_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, bool>(
        r#"SELECT EXISTS (SELECT 1 FROM categories WHERE id = $1 AND company_id = $2)"#,
    )
    .bind(category_id)
    .bind(company_id)
    .fetch_one(executor)
    .await
}

/// `true` hanya jika SEMUA product_id (dan variant_id, kalau ada) milik company
/// ini. ID duplikat di input dihitung sekali. Input kosong = `true`.
pub async fn products_belong_to_company(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
    product_ids: &[Uuid],
    variant_ids: &[Uuid],
) -> Result<bool, sqlx::Error> {
    let mut products: Vec<Uuid> = product_ids.to_vec();
    products.sort_unstable();
    products.dedup();
    let mut variants: Vec<Uuid> = variant_ids.to_vec();
    variants.sort_unstable();
    variants.dedup();

    if !products.is_empty() {
        let owned: i64 = sqlx::query_scalar(
            r#"SELECT COUNT(*) FROM products WHERE company_id = $1 AND id = ANY($2)"#,
        )
        .bind(company_id)
        .bind(&products)
        .fetch_one(&mut *conn)
        .await?;
        if owned != products.len() as i64 {
            return Ok(false);
        }
    }

    if !variants.is_empty() {
        let owned: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*) FROM product_variants v
            JOIN products p ON p.id = v.product_id
            WHERE p.company_id = $1 AND v.id = ANY($2)
            "#,
        )
        .bind(company_id)
        .bind(&variants)
        .fetch_one(&mut *conn)
        .await?;
        if owned != variants.len() as i64 {
            return Ok(false);
        }
    }

    Ok(true)
}
