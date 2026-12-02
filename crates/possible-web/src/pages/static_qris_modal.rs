use leptos::*;
use possible_shared::OutletQrisAssetDto;
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::api_client::{get_authed, ApiClientError};

/// Modal QRIS STATIS — menampilkan gambar yang diupload admin apa adanya,
/// TANPA generate charge baru dan TANPA polling otomatis. Pelanggan input
/// nominal sendiri di app e-wallet mereka (karena QR ini statis, tidak
/// membawa nominal), dan KASIR yang mengonfirmasi manual setelah melihat
/// notifikasi pembayaran masuk di app bank/EDC mereka.
///
/// Berbeda signifikan dari QrisPaymentModal (dinamis via gateway) — dicatat
/// jelas di komentar supaya tidak tertukar saat maintenance nanti.
#[component]
pub fn StaticQrisModal(
    outlet_id: Uuid,
    amount: Decimal,
    on_confirm: Callback<()>,
    on_cancel: Callback<()>,
) -> impl IntoView {
    let (asset, set_asset) = create_signal(Option::<OutletQrisAssetDto>::None);
    let (error_message, set_error_message) = create_signal(Option::<String>::None);
    let (is_loading, set_is_loading) = create_signal(true);

    spawn_local(async move {
        match get_authed::<OutletQrisAssetDto>(&format!("/api/v1/outlets/{outlet_id}/qris-asset")).await {
            Ok(asset_dto) => {
                set_asset.set(Some(asset_dto));
                set_is_loading.set(false);
            }
            Err(ApiClientError::Api(e)) => {
                set_is_loading.set(false);
                set_error_message.set(Some(format!("QRIS statis belum diupload untuk outlet ini: {}", e.message)));
            }
            Err(e) => {
                set_is_loading.set(false);
                set_error_message.set(Some(e.to_string()));
            }
        }
    });

    view! {
        <div class="qris-modal-overlay">
            <div class="qris-modal">
                <h2>"Pembayaran QRIS"</h2>
                <p>"Total: Rp " {amount.to_string()}</p>

                {move || if is_loading.get() {
                    view! { <p>"Memuat QRIS..."</p> }.into_view()
                } else if let Some(msg) = error_message.get() {
                    view! { <p class="error-message">{msg}</p> }.into_view()
                } else if let Some(asset_dto) = asset.get() {
                    view! {
                        <div class="qr-container">
                            <img src=asset_dto.image_url alt="QRIS" style="max-width: 100%; height: auto;" />
                        </div>
                        <p class="qris-status">
                            "Pelanggan scan QR ini dan input nominal Rp " {amount.to_string()}
                            " secara manual di app pembayaran mereka."
                        </p>
                        <p class="qris-status">
                            <b>"PENTING: "</b>
                            "pastikan sudah menerima notifikasi pembayaran sukses di app/EDC Anda "
                            "SEBELUM menekan tombol konfirmasi di bawah — sistem TIDAK memverifikasi "
                            "pembayaran ini secara otomatis."
                        </p>
                    }.into_view()
                } else {
                    view! {}.into_view()
                }}

                <div style="display: flex; gap: 8px;">
                    <button
                        on:click=move |_| on_cancel.call(())
                        class="qris-cancel-btn"
                        style="flex: 1;"
                    >
                        "Batalkan"
                    </button>
                    <button
                        on:click=move |_| on_confirm.call(())
                        disabled=move || asset.get().is_none()
                        style="flex: 1;"
                    >
                        "Sudah Dibayar — Konfirmasi"
                    </button>
                </div>
            </div>
        </div>
    }
}
