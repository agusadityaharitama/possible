use leptos::*;
use possible_shared::{CashierShiftDto, CloseShiftRequest, ExpectedCashPreviewDto, OpenShiftRequest};
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::api_client::{get_authed, post_authed, ApiClientError};
use crate::auth_state::get_current_user;

/// Halaman shift kasir — buka shift (input modal awal), tutup shift (input
/// hasil hitung fisik uang, lihat selisih vs expected_cash). Sengaja halaman
/// TERPISAH dari cart.rs (bukan ditambahkan ke flow checkout) karena buka/tutup
/// shift adalah aktivitas SEKALI per hari (awal/akhir kerja), bukan per transaksi.
#[component]
pub fn CashierShiftPage() -> impl IntoView {
    let (status_message, set_status_message) = create_signal(Option::<String>::None);
    let (opening_cash_input, set_opening_cash_input) = create_signal(String::new());
    let (closing_cash_input, set_closing_cash_input) = create_signal(String::new());

    let current_shift = create_resource(
        || (),
        |_| async move { get_authed::<Option<CashierShiftDto>>("/api/v1/cashier-shifts/current").await },
    );

    let preview = create_resource(
        move || current_shift.get().and_then(|r| r.ok()).flatten().map(|s| s.id),
        |shift_id: Option<Uuid>| async move {
            match shift_id {
                Some(id) => get_authed::<ExpectedCashPreviewDto>(&format!("/api/v1/cashier-shifts/{id}/preview")).await.ok(),
                None => None,
            }
        },
    );

    let on_open_shift = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        set_status_message.set(None);

        let outlet_id = match get_current_user().and_then(|u| u.outlet_id) {
            Some(id) => id,
            None => {
                set_status_message.set(Some("Akun ini tidak terikat ke outlet tertentu".to_string()));
                return;
            }
        };

        let opening_cash: Decimal = match opening_cash_input.get().parse() {
            Ok(v) => v,
            Err(_) => {
                set_status_message.set(Some("Modal awal harus berupa angka yang valid".to_string()));
                return;
            }
        };

        spawn_local(async move {
            let req = OpenShiftRequest { outlet_id, opening_cash };
            match post_authed::<_, CashierShiftDto>("/api/v1/cashier-shifts", &req).await {
                Ok(_) => {
                    set_status_message.set(Some("Shift dibuka.".to_string()));
                    current_shift.refetch();
                }
                Err(ApiClientError::Api(e)) => set_status_message.set(Some(format!("Gagal: {}", e.message))),
                Err(e) => set_status_message.set(Some(e.to_string())),
            }
        });
    };

    let on_close_shift = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        set_status_message.set(None);

        let shift_id = match current_shift.get().and_then(|r| r.ok()).flatten() {
            Some(s) => s.id,
            None => return,
        };

        let closing_cash: Decimal = match closing_cash_input.get().parse() {
            Ok(v) => v,
            Err(_) => {
                set_status_message.set(Some("Jumlah uang fisik harus berupa angka yang valid".to_string()));
                return;
            }
        };

        spawn_local(async move {
            let req = CloseShiftRequest { closing_cash };
            match post_authed::<_, CashierShiftDto>(&format!("/api/v1/cashier-shifts/{shift_id}/close"), &req).await {
                Ok(dto) => {
                    let diff_msg = dto.cash_difference.map(|d| {
                        if d == Decimal::ZERO {
                            "Uang pas, tidak ada selisih.".to_string()
                        } else if d > Decimal::ZERO {
                            format!("Lebih Rp {d} dari yang seharusnya.")
                        } else {
                            format!("Kurang Rp {} dari yang seharusnya — mohon ditinjau.", d.abs())
                        }
                    }).unwrap_or_default();
                    set_status_message.set(Some(format!("Shift ditutup. {diff_msg}")));
                    current_shift.refetch();
                }
                Err(ApiClientError::Api(e)) => set_status_message.set(Some(format!("Gagal: {}", e.message))),
                Err(e) => set_status_message.set(Some(e.to_string())),
            }
        });
    };

    view! {
        <div class="cart-page">
            <h1>"Shift Kasir"</h1>
            <a href="/">"Kembali ke Kasir"</a>

            {move || status_message.get().map(|msg| view! { <p class="status-message">{msg}</p> })}

            <Suspense fallback=move || view! { <p>"Memuat..."</p> }>
                {move || current_shift.get().map(|result| match result {
                    Ok(Some(shift)) => view! {
                        <div class="dashboard-card">
                            <h2>"Shift Sedang Berjalan"</h2>
                            <p>"Modal awal: Rp " {shift.opening_cash.to_string()}</p>
                            <p>"Dibuka: " {shift.opened_at.format("%d/%m/%Y %H:%M").to_string()}</p>

                            {move || preview.get().flatten().map(|p| view! {
                                <p>"Perkiraan uang tunai saat ini: Rp " {p.expected_cash.to_string()}
                                   " (modal Rp " {p.opening_cash.to_string()} " + penjualan tunai Rp " {p.cash_sales_so_far.to_string()} ")"</p>
                            })}

                            <form on:submit=on_close_shift>
                                <label for="closing_cash">"Hasil hitung uang fisik di laci (Rp)"</label>
                                <input
                                    id="closing_cash" type="number" step="0.01" min="0" required
                                    prop:value=closing_cash_input
                                    on:input=move |ev| set_closing_cash_input.set(event_target_value(&ev))
                                />
                                <button type="submit">"Tutup Shift"</button>
                            </form>
                        </div>
                    }.into_view(),
                    Ok(None) => view! {
                        <div class="dashboard-card">
                            <h2>"Buka Shift Baru"</h2>
                            <form on:submit=on_open_shift>
                                <label for="opening_cash">"Modal awal kas (Rp)"</label>
                                <input
                                    id="opening_cash" type="number" step="0.01" min="0" required
                                    prop:value=opening_cash_input
                                    on:input=move |ev| set_opening_cash_input.set(event_target_value(&ev))
                                />
                                <button type="submit">"Buka Shift"</button>
                            </form>
                        </div>
                    }.into_view(),
                    Err(e) => view! { <p class="error-message">{format!("Gagal memuat status shift: {e}")}</p> }.into_view(),
                })}
            </Suspense>
        </div>
    }
}
