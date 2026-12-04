//! Purchase Order — stock masuk dari supplier. Berbeda dari adjustment manual:
//! PO punya status (draft -> received) dan item detail dengan unit_cost,
//! supaya cost_price produk bisa diupdate otomatis (opsional, lihat TODO).

use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PurchaseOrderRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub outlet_id: Uuid,
    pub supplier_name: Option<String>,
    pub status: String,
    pub total_cost: Decimal,
}

pub struct PurchaseOrderItemInput {
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub quantity: Decimal,
    pub unit_cost: Decimal,
}

/// Buat PO baru dalam status 'draft' — belum mempengaruhi stock sama sekali.
/// Stock baru bertambah saat PO di-mark 'received' lewat `receive_purchase_order`.
pub async fn create_purchase_order(
    pool: &PgPool,
    company_id: Uuid,
    outlet_id: Uuid,
    supplier_name: Option<&str>,
    created_by: Uuid,
    items: &[PurchaseOrderItemInput],
) -> Result<PurchaseOrderRow, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let total_cost: Decimal = items.iter().map(|i| i.unit_cost * i.quantity).sum();

    let po_row = sqlx::query(
        r#"
        INSERT INTO purchase_orders (company_id, outlet_id, supplier_name, total_cost, created_by)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id, company_id, outlet_id, supplier_name, status, total_cost
        "#,
    )
    .bind(company_id)
    .bind(outlet_id)
    .bind(supplier_name)
    .bind(total_cost)
    .bind(created_by)
    .fetch_one(&mut *tx)
    .await?;

    let po_id: Uuid = po_row.get("id");

    for item in items {
        sqlx::query(
            r#"
            INSERT INTO purchase_order_items (purchase_order_id, product_id, variant_id, quantity, unit_cost)
            VALUES ($1, $2, $3, $4, $5)
            "#,
        )
        .bind(po_id)
        .bind(item.product_id)
        .bind(item.variant_id)
        .bind(item.quantity)
        .bind(item.unit_cost)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(PurchaseOrderRow {
        id: po_id,
        company_id,
        outlet_id,
        supplier_name: supplier_name.map(String::from),
        status: "draft".to_string(),
        total_cost,
    })
}

/// Tandai PO sebagai 'received' — INI yang benar-benar menambah stock_levels
/// dan mencatat stock_movements (movement_type = 'purchase_in'). Memakai
/// row lock implisit dari UPDATE untuk mencegah PO yang sama di-receive 2x
/// bersamaan (double increment stock).
///
/// Juga menerapkan strategi costing "Last Cost": cost_price produk langsung
/// diganti ke unit_cost PO ini — cara paling sederhana, cocok untuk bisnis
/// kecil/menengah yang tidak butuh akurasi akuntansi berjenjang (FIFO/average).
/// Lihat catatan di bawah untuk alternatif yang ditimbang tapi tidak dipilih.
pub async fn receive_purchase_order(
    pool: &PgPool,
    company_id: Uuid,
    purchase_order_id: Uuid,
    received_by: Uuid,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;

    // Lock + validasi status masih 'draft' — kalau sudah 'received', tolak
    // (mencegah double-receive yang akan menambah stock 2x). Filter company_id
    // = PO milik company lain diperlakukan sama seperti tidak ada (RowNotFound).
    let po_row = sqlx::query(
        r#"SELECT outlet_id, status FROM purchase_orders WHERE id = $1 AND company_id = $2 FOR UPDATE"#,
    )
    .bind(purchase_order_id)
    .bind(company_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(sqlx::Error::RowNotFound)?;

    let status: String = po_row.get("status");
    if status != "draft" {
        tx.rollback().await?;
        return Err(sqlx::Error::Protocol(format!(
            "PO sudah dalam status '{status}', tidak bisa di-receive lagi"
        )));
    }

    let outlet_id: Uuid = po_row.get("outlet_id");

    let items = sqlx::query(
        r#"SELECT product_id, variant_id, quantity, unit_cost FROM purchase_order_items WHERE purchase_order_id = $1"#,
    )
    .bind(purchase_order_id)
    .fetch_all(&mut *tx)
    .await?;

    for item in items {
        let product_id: Uuid = item.get("product_id");
        let variant_id: Option<Uuid> = item.get("variant_id");
        let quantity: Decimal = item.get("quantity");
        let unit_cost: Decimal = item.get("unit_cost");

        sqlx::query(
            r#"
            INSERT INTO stock_levels (outlet_id, product_id, variant_id, quantity)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (outlet_id, product_id, variant_id) DO UPDATE SET
                quantity = stock_levels.quantity + $4, updated_at = now()
            "#,
        )
        .bind(outlet_id)
        .bind(product_id)
        .bind(variant_id)
        .bind(quantity)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO stock_movements (
                company_id, outlet_id, product_id, variant_id, movement_type,
                quantity, reference_id, reference_type, created_by
            )
            VALUES ($1, $2, $3, $4, 'purchase_in', $5, $6, 'purchase_order', $7)
            "#,
        )
        .bind(company_id)
        .bind(outlet_id)
        .bind(product_id)
        .bind(variant_id)
        .bind(quantity) // positif — stock masuk
        .bind(purchase_order_id)
        .bind(received_by)
        .execute(&mut *tx)
        .await?;

        // Last Cost: cost_price produk diganti langsung ke unit_cost PO ini.
        // CATATAN: ini berlaku GLOBAL per produk (products.cost_price bukan
        // per-outlet), jadi kalau produk yang sama dibeli di harga berbeda
        // untuk outlet berbeda, cost_price yang tercatat adalah yang PALING
        // BARU di-receive dari outlet mana pun — bukan per-outlet. Ini
        // simplifikasi yang disengaja (konsisten dengan skema saat ini di
        // mana cost_price adalah kolom tunggal di products, bukan per-outlet);
        // kalau bisnis butuh cost_price berbeda per outlet, perlu migrasi
        // skema terpisah (kolom cost_price pindah ke stock_levels).
        sqlx::query(r#"UPDATE products SET cost_price = $1, updated_at = now() WHERE id = $2 AND company_id = $3"#)
            .bind(unit_cost)
            .bind(product_id)
            .bind(company_id)
            .execute(&mut *tx)
            .await?;
    }

    sqlx::query(r#"UPDATE purchase_orders SET status = 'received', received_at = now() WHERE id = $1"#)
        .bind(purchase_order_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(())
}

// Keputusan: Last Cost dipilih sebagai strategi costing (bukan Weighted
// Average atau FIFO) karena paling sederhana untuk implementasi awal dan
// cukup untuk kebanyakan bisnis retail/F&B kecil-menengah target POSsible.
// Trade-off yang disadari: cost_price bisa melonjak drastis kalau ada 1 PO
// dengan harga beli tidak wajar (misal typo unit_cost), karena TIDAK ada
// pemulusan/rata-rata — nilai langsung berganti 100% ke harga PO terakhir.
// Jika nanti dibutuhkan akurasi lebih (laporan laba-rugi yang lebih presisi),
// pertimbangkan migrasi ke Weighted Average: cost_price_baru =
// ((stock_lama * cost_lama) + (qty_po * unit_cost)) / (stock_lama + qty_po).
