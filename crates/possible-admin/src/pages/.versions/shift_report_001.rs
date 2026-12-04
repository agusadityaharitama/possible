//! Halaman admin: laporan riwayat shift kasir per outlet — supaya owner/admin
//! bisa lihat pola selisih kas dari waktu ke waktu per outlet, bukan cuma
//! investigasi satu-satu lewat audit log (yang hanya catat shift dengan
//! selisih SIGNIFIKAN > Rp 10.000 — laporan ini menampilkan SEMUA shift,
//! termasuk yang selisihnya kecil/nol, untuk gambaran lengkap).

use leptos::*;
use possible_shared::{CashierShiftReportItemDto, OutletDto};

#[cfg(feature = "ssr")]
use crate::session::authed_request_with_refresh;

#[cfg(feature = "ssr")]
fn api_base_url() -> String {
    std::env::var("POSSIBLE_API_URL").unwrap_or_else(|_| "http://localhost:3000".to_string())
}

#[server]
pub async fn list_outlets_for_shift_report() -> Result<Vec<OutletDto>, ServerFnError> {
    let url = format!("{}/api/v1/outlets", api_base_url());
    let response = authed_request_with_refresh(|token| {
        reqwest::Client::new().get(&url).header("Authorization", format!("Bearer {token}"))
    })
    .await
    .map_err(ServerFnError::new)?;

    response.json::<Vec<OutletDto>>().await.map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")))
}

/// Server function laporan shift — `outlet_id` kosong/None berarti belum ada
/// outlet dipilih (dropdown belum diisi), balas list kosong tanpa error
/// (bukan panggil API dengan outlet_id invalid).
#[server]
pub async fn list_shift_report(outlet_id: Option<String>) -> Result<Vec<CashierShiftReportItemDto>, ServerFnError> {
    let Some(outlet_id) = outlet_id.filter(|s| !s.is_empty()) else {
        return Ok(vec![]);
    };

    let url = format!("{}/api/v1/cashier-shifts?outlet_id={outlet_id}&limit=200", api_base_url());
    let response = authed_request_with_refresh(|token| {
        reqwest::Client::new().get(&url).header("Authorization", format!("Bearer {token}"))
    })
    .await
    .map_err(ServerFnError::new)?;

    if !response.status().is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(ServerFnError::new(format!("Gagal mengambil laporan shift: {text}")));
    }

    response
        .json::<Vec<CashierShiftReportItemDto>>()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")))
}

#[component]
pub fn ShiftReportPage() -> impl IntoView {
    let outlets = create_resource(|| (), |_| list_outlets_for_shift_report());
    let (selected_outlet, set_selected_outlet) = create_signal(String::new());

    let shifts = create_resource(
        move || selected_outlet.get(),
        |outlet_id| async move {
            let param = if outlet_id.is_empty() { None } else { Some(outlet_id) };
            list_shift_report(param).await
        },
    );

    view! {
        <div class="dashboard-page">
            <h1>"Laporan Shift Kasir"</h1>
            <p>
                "Riwayat buka/tutup shift per outlet, termasuk selisih kas (uang fisik "
                "dibanding perkiraan dari penjualan tunai). Selisih di luar toleransi kecil "
                "sudah otomatis tercatat di Audit Log; laporan ini menampilkan SEMUA shift."
            </p>

            <div class="dashboard-card">
                <h2>"Pilih Outlet"</h2>
                <Suspense fallback=move || view! { <p>"Memuat outlet..."</p> }>
                    {move || outlets.get().map(|result| match result {
                        Ok(outlet_list) => view! {
                            <select
                                on:change=move |ev| set_selected_outlet.set(event_target_value(&ev))
                            >
                                <option value="">"-- pilih outlet --"</option>
                                {outlet_list.into_iter().map(|o| view! {
                                    <option value=o.id.to_string()>{o.name}</option>
                                }).collect_view()}
                            </select>
                        }.into_view(),
                        Err(e) => view! { <p class="error-message">{format!("Gagal memuat outlet: {e}")}</p> }.into_view(),
                    })}
                </Suspense>
            </div>

            <div class="dashboard-card">
                <h2>"Riwayat Shift"</h2>
                <Suspense fallback=move || view! { <p>"Memuat..."</p> }>
                    {move || shifts.get().map(|result| match result {
                        Ok(shift_list) => {
                            if shift_list.is_empty() {
                                view! { <p>"Pilih outlet di atas untuk melihat riwayat shift, atau belum ada shift tercatat."</p> }.into_view()
                            } else {
                                view! {
                                    <div class="report-table-wrapper">
                                        <table class="report-table">
                                            <thead>
                                                <tr>
                                                    <th>"Kasir"</th>
                                                    <th>"Dibuka"</th>
                                                    <th>"Ditutup"</th>
                                                    <th>"Modal Awal"</th>
                                                    <th>"Uang Fisik"</th>
                                                    <th>"Perkiraan"</th>
                                                    <th>"Selisih"</th>
                                                    <th>"Status"</th>
                                                </tr>
                                            </thead>
                                            <tbody>
                                                {shift_list.into_iter().map(|s| {
                                                    let diff_class = match s.cash_difference {
                                                        Some(d) if d.abs() > rust_decimal::Decimal::new(10_000, 0) => "error-message",
                                                        _ => "",
                                                    };
                                                    view! {
                                                        <tr>
                                                            <td>{s.cashier_name}</td>
                                                            <td>{s.opened_at.format("%d/%m/%Y %H:%M").to_string()}</td>
                                                            <td>{s.closed_at.map(|t| t.format("%d/%m/%Y %H:%M").to_string()).unwrap_or_else(|| "— (masih terbuka)".to_string())}</td>
                                                            <td>{format!("Rp {}", s.opening_cash)}</td>
                                                            <td>{s.closing_cash.map(|c| format!("Rp {c}")).unwrap_or_else(|| "—".to_string())}</td>
                                                            <td>{s.expected_cash.map(|c| format!("Rp {c}")).unwrap_or_else(|| "—".to_string())}</td>
                                                            <td class=diff_class>{s.cash_difference.map(|d| format!("Rp {d}")).unwrap_or_else(|| "—".to_string())}</td>
                                                            <td>{s.status}</td>
                                                        </tr>
                                                    }
                                                }).collect_view()}
                                            </tbody>
                                        </table>
                                    </div>
                                }.into_view()
                            }
                        },
                        Err(e) => view! { <p class="error-message">{format!("Gagal memuat laporan: {e}")}</p> }.into_view(),
                    })}
                </Suspense>
            </div>
        </div>
    }
}
