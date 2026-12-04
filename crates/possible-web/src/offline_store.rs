//! Layer penyimpanan lokal untuk mode offline-first — IndexedDB via `rexie`.
//!
//! Dua object store:
//! - `pending_transactions`: transaksi yang dibuat saat offline (atau saat
//!   request online gagal karena network), menunggu sync ke server.
//! - `product_cache`: snapshot produk terakhir yang berhasil di-fetch, supaya
//!   kasir tetap bisa cari produk by barcode saat offline total.
//!
//! Konsisten dengan strategi conflict resolution di `possible-sync`:
//! transaksi idempotent lewat `client_generated_id` (IdempotentInsert),
//! jadi retry sync yang gagal separuh jalan tetap aman diulang.

use possible_shared::{CreateTransactionRequest, ProductDto};
use rexie::{Index, ObjectStore, Rexie, TransactionMode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use wasm_bindgen::JsValue;

const DB_NAME: &str = "possible_offline_store";
const DB_VERSION: u32 = 1;
const PENDING_TX_STORE: &str = "pending_transactions";
const PRODUCT_CACHE_STORE: &str = "product_cache";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingTransaction {
    pub client_generated_id: Uuid,
    pub request: CreateTransactionRequest,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub sync_attempts: u32,
    pub last_error: Option<String>,
}

async fn open_db() -> Result<Rexie, String> {
    Rexie::builder(DB_NAME)
        .version(DB_VERSION)
        .add_object_store(
            ObjectStore::new(PENDING_TX_STORE)
                .key_path("client_generated_id")
                .add_index(Index::new("created_at", "created_at")),
        )
        .add_object_store(ObjectStore::new(PRODUCT_CACHE_STORE).key_path("id"))
        .build()
        .await
        .map_err(|e| format!("Gagal membuka IndexedDB: {e:?}"))
}

/// Simpan transaksi yang gagal kirim (offline atau network error) ke IndexedDB.
/// Dipanggil dari pages/cart.rs saat ApiClientError::Network terjadi di create_transaction.
pub async fn queue_pending_transaction(req: CreateTransactionRequest) -> Result<(), String> {
    let db = open_db().await?;

    let pending = PendingTransaction {
        client_generated_id: req.client_generated_id,
        request: req,
        created_at: chrono::Utc::now(),
        sync_attempts: 0,
        last_error: None,
    };

    let tx = db
        .transaction(&[PENDING_TX_STORE], TransactionMode::ReadWrite)
        .map_err(|e| format!("Gagal buka transaction IndexedDB: {e:?}"))?;
    let store = tx
        .store(PENDING_TX_STORE)
        .map_err(|e| format!("Gagal akses store: {e:?}"))?;

    let value = serde_wasm_bindgen::to_value(&pending)
        .map_err(|e| format!("Gagal serialize PendingTransaction: {e:?}"))?;

    store
        .add(&value, None)
        .await
        .map_err(|e| format!("Gagal simpan pending transaction: {e:?}"))?;

    tx.done()
        .await
        .map_err(|e| format!("Gagal commit IndexedDB transaction: {e:?}"))?;

    Ok(())
}

/// Ambil semua transaksi yang masih menunggu sync, diurutkan dari paling lama
/// (FIFO — penting supaya urutan invoice/stock movement tetap konsisten saat
/// akhirnya tersinkron, meski server akan generate invoice_number sendiri).
pub async fn list_pending_transactions() -> Result<Vec<PendingTransaction>, String> {
    let db = open_db().await?;

    let tx = db
        .transaction(&[PENDING_TX_STORE], TransactionMode::ReadOnly)
        .map_err(|e| format!("Gagal buka transaction IndexedDB: {e:?}"))?;
    let store = tx
        .store(PENDING_TX_STORE)
        .map_err(|e| format!("Gagal akses store: {e:?}"))?;

    let values = store
        .get_all(None, None, None, None)
        .await
        .map_err(|e| format!("Gagal baca pending transactions: {e:?}"))?;

    let mut results = Vec::new();
    for (_key, value) in values {
        let pending: PendingTransaction = serde_wasm_bindgen::from_value(value)
            .map_err(|e| format!("Gagal deserialize PendingTransaction: {e:?}"))?;
        results.push(pending);
    }

    results.sort_by_key(|p| p.created_at);
    Ok(results)
}

/// Hapus satu pending transaction setelah berhasil tersinkron ke server.
pub async fn remove_pending_transaction(client_generated_id: Uuid) -> Result<(), String> {
    let db = open_db().await?;

    let tx = db
        .transaction(&[PENDING_TX_STORE], TransactionMode::ReadWrite)
        .map_err(|e| format!("Gagal buka transaction IndexedDB: {e:?}"))?;
    let store = tx
        .store(PENDING_TX_STORE)
        .map_err(|e| format!("Gagal akses store: {e:?}"))?;

    let key = JsValue::from_str(&client_generated_id.to_string());
    store
        .delete(&key)
        .await
        .map_err(|e| format!("Gagal hapus pending transaction: {e:?}"))?;

    tx.done()
        .await
        .map_err(|e| format!("Gagal commit IndexedDB transaction: {e:?}"))?;

    Ok(())
}

/// Update counter percobaan sync + error terakhir — dipanggil saat retry gagal
/// lagi, supaya UI bisa tampilkan "sudah dicoba N kali, terakhir gagal: ...".
pub async fn mark_sync_attempt_failed(
    client_generated_id: Uuid,
    error: &str,
) -> Result<(), String> {
    let db = open_db().await?;

    let tx = db
        .transaction(&[PENDING_TX_STORE], TransactionMode::ReadWrite)
        .map_err(|e| format!("Gagal buka transaction IndexedDB: {e:?}"))?;
    let store = tx
        .store(PENDING_TX_STORE)
        .map_err(|e| format!("Gagal akses store: {e:?}"))?;

    let key = JsValue::from_str(&client_generated_id.to_string());
    let existing = store
        .get(&key)
        .await
        .map_err(|e| format!("Gagal baca pending transaction: {e:?}"))?;

    // rexie 0.5: key yang tidak ada dibalas `undefined`, bukan Option.
    if !existing.is_undefined() && !existing.is_null() {
        let value = existing;
        let mut pending: PendingTransaction = serde_wasm_bindgen::from_value(value)
            .map_err(|e| format!("Gagal deserialize PendingTransaction: {e:?}"))?;
        pending.sync_attempts += 1;
        pending.last_error = Some(error.to_string());

        let updated_value = serde_wasm_bindgen::to_value(&pending)
            .map_err(|e| format!("Gagal serialize PendingTransaction: {e:?}"))?;
        store
            .put(&updated_value, None)
            .await
            .map_err(|e| format!("Gagal update pending transaction: {e:?}"))?;
    }

    tx.done()
        .await
        .map_err(|e| format!("Gagal commit IndexedDB transaction: {e:?}"))?;

    Ok(())
}

/// Simpan snapshot produk terakhir yang berhasil di-fetch — dipakai sebagai
/// fallback pencarian barcode saat offline total (tidak bisa panggil API sama sekali).
pub async fn cache_products(products: &[ProductDto]) -> Result<(), String> {
    let db = open_db().await?;

    let tx = db
        .transaction(&[PRODUCT_CACHE_STORE], TransactionMode::ReadWrite)
        .map_err(|e| format!("Gagal buka transaction IndexedDB: {e:?}"))?;
    let store = tx
        .store(PRODUCT_CACHE_STORE)
        .map_err(|e| format!("Gagal akses store: {e:?}"))?;

    for product in products {
        let value = serde_wasm_bindgen::to_value(product)
            .map_err(|e| format!("Gagal serialize ProductDto: {e:?}"))?;
        store
            .put(&value, None)
            .await
            .map_err(|e| format!("Gagal cache produk: {e:?}"))?;
    }

    tx.done()
        .await
        .map_err(|e| format!("Gagal commit IndexedDB transaction: {e:?}"))?;

    Ok(())
}

/// Cari produk dari cache lokal by barcode — fallback saat GET
/// /api/v1/products/barcode/:code gagal karena offline.
pub async fn find_cached_product_by_barcode(barcode: &str) -> Result<Option<ProductDto>, String> {
    let db = open_db().await?;

    let tx = db
        .transaction(&[PRODUCT_CACHE_STORE], TransactionMode::ReadOnly)
        .map_err(|e| format!("Gagal buka transaction IndexedDB: {e:?}"))?;
    let store = tx
        .store(PRODUCT_CACHE_STORE)
        .map_err(|e| format!("Gagal akses store: {e:?}"))?;

    let values = store
        .get_all(None, None, None, None)
        .await
        .map_err(|e| format!("Gagal baca product cache: {e:?}"))?;

    for (_key, value) in values {
        let product: ProductDto = serde_wasm_bindgen::from_value(value)
            .map_err(|e| format!("Gagal deserialize ProductDto: {e:?}"))?;
        if product.barcode.as_deref() == Some(barcode) {
            return Ok(Some(product));
        }
    }

    Ok(None)
}
