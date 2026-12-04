use leptos::*;
use possible_shared::{ChargeDto, CreateChargeApiRequest};
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::api_client::{get_authed, post_authed, ApiClientError};
use crate::qr_render::render_qr_svg;

const POLL_INTERVAL_MS: u32 = 3000;
/// Batas maksimum polling — mencegah polling selamanya kalau pelanggan batal
/// bayar dan tidak ada aksi apa pun. QRIS Xendit biasanya expired 15 menit,
/// tapi kita berhenti polling lebih awal (5 menit) supaya kasir tidak
/// menunggu tanpa kejelasan terlalu lama — bisa cancel manual & pilih metode lain.
const MAX_POLL_ATTEMPTS: u32 = 100; // 100 x 3s = 5 menit

#[derive(Debug, Clone, PartialEq)]
pub enum QrisPaymentOutcome {
    Succeeded { gateway_charge_id: String },
    Cancelled,
    TimedOut,
}

/// Modal pembayaran QRIS — generate charge, tampilkan QR, polling status.
/// Dipanggil dari cart.rs saat kasir pilih metode QRIS.
///
/// `on_outcome` dipanggil sekali saat hasil final diketahui (sukses/batal/timeout) —
/// cart.rs yang memutuskan langkah berikutnya (lanjut create_transaction atau
/// biarkan kasir pilih metode lain).
#[component]
pub fn QrisPaymentModal(
    outlet_id: Uuid,
    amount: Decimal,
    on_outcome: Callback<QrisPaymentOutcome>,
) -> impl IntoView {
    let (charge, set_charge) = create_signal(Option::<ChargeDto>::None);
    let (qr_svg, set_qr_svg) = create_signal(Option::<String>::None);
    let (error_message, set_error_message) = create_signal(Option::<String>::None);
    let (is_loading, set_is_loading) = create_signal(true);

    // Buat charge begitu komponen mount.
    spawn_local(async move {
        let req = CreateChargeApiRequest {
            outlet_id,
            method: "qris".to_string(),
            amount,
        };

        match post_authed::<_, ChargeDto>("/api/v1/payments/charges", &req).await {
            Ok(charge_dto) => {
                if let Some(instruction) = &charge_dto.payment_instruction {
                    match render_qr_svg(instruction) {
                        Ok(svg) => set_qr_svg.set(Some(svg)),
                        Err(e) => set_error_message.set(Some(format!("Gagal render QR: {e}"))),
                    }
                }
                let charge_id = charge_dto.id;
                set_charge.set(Some(charge_dto));
                set_is_loading.set(false);

                start_polling(charge_id, on_outcome, set_charge, set_error_message);
            }
            Err(ApiClientError::Api(e)) => {
                set_is_loading.set(false);
                set_error_message.set(Some(format!("Gagal membuat QRIS: {}", e.message)));
            }
            Err(e) => {
                set_is_loading.set(false);
                set_error_message.set(Some(e.to_string()));
            }
        }
    });

    let on_cancel = move |_| {
        on_outcome.call(QrisPaymentOutcome::Cancelled);
    };

    view! {
        <div class="qris-modal-overlay">
            <div class="qris-modal">
                <h2>"Pembayaran QRIS"</h2>
                <p>"Total: Rp " {amount.to_string()}</p>

                {move || if is_loading.get() {
                    view! { <p>"Memuat QR code..."</p> }.into_view()
                } else if let Some(msg) = error_message.get() {
                    view! { <p class="error-message">{msg}</p> }.into_view()
                } else if let Some(svg) = qr_svg.get() {
                    view! {
                        <div class="qr-container" inner_html=svg></div>
                        <p class="qris-status">"Menunggu pembayaran dari pelanggan..."</p>
                    }.into_view()
                } else {
                    view! { <p>"QR code tidak tersedia"</p> }.into_view()
                }}

                <button on:click=on_cancel class="qris-cancel-btn">"Batalkan"</button>
            </div>
        </div>
    }
}

/// Jalankan polling berulang via set_timeout rekursif (bukan loop blocking —
/// WASM single-threaded, tidak boleh blocking event loop). Berhenti saat:
/// status succeeded (-> on_outcome Succeeded), gagal/expired (-> error ditampilkan,
/// kasir harus cancel manual), atau MAX_POLL_ATTEMPTS tercapai (-> TimedOut).
fn start_polling(
    charge_id: Uuid,
    on_outcome: Callback<QrisPaymentOutcome>,
    set_charge: WriteSignal<Option<ChargeDto>>,
    set_error_message: WriteSignal<Option<String>>,
) {
    poll_once(charge_id, 0, on_outcome, set_charge, set_error_message);
}

fn poll_once(
    charge_id: Uuid,
    attempt: u32,
    on_outcome: Callback<QrisPaymentOutcome>,
    set_charge: WriteSignal<Option<ChargeDto>>,
    set_error_message: WriteSignal<Option<String>>,
) {
    if attempt >= MAX_POLL_ATTEMPTS {
        on_outcome.call(QrisPaymentOutcome::TimedOut);
        return;
    }

    set_timeout(
        move || {
            spawn_local(async move {
                match get_authed::<ChargeDto>(&format!("/api/v1/payments/charges/{charge_id}")).await {
                    Ok(charge_dto) => {
                        let status = charge_dto.status.clone();
                        set_charge.set(Some(charge_dto.clone()));

                        match status.as_str() {
                            "succeeded" => {
                                on_outcome.call(QrisPaymentOutcome::Succeeded {
                                    gateway_charge_id: charge_dto.gateway_charge_id,
                                });
                            }
                            "failed" | "expired" => {
                                set_error_message.set(Some(format!(
                                    "Pembayaran {status} — silakan coba lagi atau pilih metode lain"
                                )));
                            }
                            _ => {
                                // Masih pending — lanjut polling.
                                poll_once(charge_id, attempt + 1, on_outcome, set_charge, set_error_message);
                            }
                        }
                    }
                    Err(_) => {
                        // Network error saat polling — tetap lanjut retry,
                        // jangan langsung menyerah (koneksi kasir mungkin putus-sambung).
                        poll_once(charge_id, attempt + 1, on_outcome, set_charge, set_error_message);
                    }
                }
            });
        },
        std::time::Duration::from_millis(POLL_INTERVAL_MS as u64),
    );
}
