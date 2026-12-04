//! Deteksi status online/offline browser, dan logic sync queue (proses
//! pending_transactions di IndexedDB saat koneksi kembali).

use leptos::*;
use possible_shared::TransactionDto;
use uuid::Uuid;

use crate::api_client::{post_authed, ApiClientError};
use crate::offline_store::{list_pending_transactions, mark_sync_attempt_failed, remove_pending_transaction};

/// Baca window.navigator.onLine — true jika browser menganggap ada koneksi.
/// CATATAN: ini heuristik browser (cek status network interface), BUKAN
/// garansi server benar-benar bisa dihubungi — tetap perlu actual request
/// untuk tahu pasti (makanya sync_pending_transactions tetap handle error
/// per item, bukan asumsi semua pasti berhasil begitu online == true).
pub fn is_browser_online() -> bool {
    web_sys::window()
        .map(|w| w.navigator().on_line())
        .unwrap_or(true) // asumsikan online jika tidak bisa deteksi, supaya tidak blok transaksi tanpa alasan
}

/// Pasang listener untuk event 'online' dari browser, panggil callback setiap
/// kali koneksi terdeteksi kembali. Dipanggil sekali saat app mount (lihat app.rs).
///
/// TODO: pasang juga listener 'offline' untuk update indikator UI secara real-time
/// (saat ini is_browser_online() hanya dicek on-demand, bukan reactive signal).
pub fn on_connection_restored(callback: impl Fn() + 'static) {
    use wasm_bindgen::prelude::Closure;
    use wasm_bindgen::JsCast;

    if let Some(window) = web_sys::window() {
        let closure = Closure::wrap(Box::new(move |_event: web_sys::Event| {
            callback();
        }) as Box<dyn FnMut(web_sys::Event)>);

        let _ = window.add_event_listener_with_callback(
            "online",
            closure.as_ref().unchecked_ref(),
        );

        // Closure sengaja di-leak (forget) — listener ini berlaku sepanjang
        // umur aplikasi SPA (tidak pernah di-unmount), jadi tidak ada leak
        // praktis selama app hidup. Pola umum untuk listener global di Leptos CSR.
        closure.forget();
    }
}

#[derive(Debug, Clone)]
pub struct SyncResult {
    pub synced_count: usize,
    pub failed_count: usize,
}

/// Proses semua pending_transactions di IndexedDB — coba kirim satu per satu
/// ke server. Berhasil -> hapus dari queue. Gagal -> catat error, SIMPAN
/// kembali di queue untuk dicoba lagi nanti (tidak di-drop).
///
/// Idempotent by design: client_generated_id yang sudah pernah tersimpan di
/// server akan dibalas datanya oleh create_transaction (lihat implementasi
/// possible-api), bukan error — jadi retry yang "sebenarnya sudah berhasil
/// tapi responsnya hilang" tetap aman diulang.
pub async fn sync_pending_transactions() -> SyncResult {
    let pending = match list_pending_transactions().await {
        Ok(items) => items,
        Err(e) => {
            leptos::logging::warn!("Gagal baca pending transactions: {e}");
            return SyncResult {
                synced_count: 0,
                failed_count: 0,
            };
        }
    };

    let mut synced_count = 0;
    let mut failed_count = 0;

    for item in pending {
        let client_generated_id: Uuid = item.client_generated_id;

        match post_authed::<_, TransactionDto>("/api/v1/transactions", &item.request).await {
            Ok(_tx) => {
                if let Err(e) = remove_pending_transaction(client_generated_id).await {
                    leptos::logging::warn!("Transaksi {client_generated_id} tersinkron tapi gagal dihapus dari queue lokal: {e}");
                }
                synced_count += 1;
            }
            Err(ApiClientError::Api(api_err)) => {
                // Error terstruktur dari server (misal insufficient_stock) —
                // ini BUKAN masalah koneksi, jadi tetap gagal walau diulang
                // terus. Tetap disimpan di queue supaya kasir/admin sadar ada
                // transaksi yang perlu ditinjau manual (TODO: UI untuk ini).
                let _ = mark_sync_attempt_failed(client_generated_id, &api_err.message).await;
                failed_count += 1;
            }
            Err(e) => {
                // Network error lagi — kemungkinan koneksi putus-sambung.
                // Biarkan di queue, akan dicoba lagi saat event 'online' berikutnya.
                let _ = mark_sync_attempt_failed(client_generated_id, &e.to_string()).await;
                failed_count += 1;
            }
        }
    }

    SyncResult {
        synced_count,
        failed_count,
    }
}
