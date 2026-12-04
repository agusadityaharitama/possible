//! Halaman admin: tabel stock saat ini per outlet — dropdown pilih outlet
//! (pola reaktif sama seperti shift_report.rs), lalu tabel semua produk di
//! outlet itu dengan quantity dan status (baris "Menipis" disorot jika
//! quantity <= min_stock_alert — threshold yang sama dipakai di
//! possible-db::repo::dashboard::get_dashboard_summary untuk kartu metrik
//! "Stock Menipis" di dashboard utama, jadi angka di dua halaman ini WAJIB
//! konsisten).
//!
//! TIDAK perlu endpoint/DTO baru — reuse GET /api/v1/stock/levels dan
//! StockLevelDto yang sudah ada sejak fitur kasir (dipakai juga di
//! possible-web untuk cek stock sebelum jual).

use leptos::*;
use possible_shared::{OutletDto, StockLevelDto};

#[cfg(feature = "ssr")]
use crate::session::authed_request_with_refresh;

#[cfg(feature = "ssr")]
fn api_base_url() -> String {
    std::env::var("POSSIBLE_API_URL").unwrap_or_else(|_| "http://localhost:3000".to_string())
}

#[server]
pub async fn list_outlets_for_stock_view() -> Result<Vec<OutletDto>, ServerFnError> {
    let url = format!("{}/api/v1/outlets", api_base_url());
    let response = authed_request_with_refresh(|token| {
        reqwest::Client::new().get(&url).header("Authorization", format!("Bearer {token}"))
    })
    .await
    .map_err(ServerFnError::new)?;

    response.json::<Vec<OutletDto>>().await.map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")))
}

/// `outlet_id` kosong/None → belum ada outlet dipilih, balas list kosong
/// tanpa panggil API (sama seperti pola di shift_report.rs/stock_transfer.rs).
#[server]
pub async fn list_stock_for_outlet_view(outlet_id: Option<String>) -> Result<Vec<StockLevelDto>, ServerFnError> {
    let Some(outlet_id) = outlet_id.filter(|s| !s.is_empty()) else {
        return Ok(vec![]);
    };

    let url = format!("{}/api/v1/stock/levels?outlet_id={outlet_id}", api_base_url());
    let response = authed_request_with_refresh(|token| {
        reqwest::Client::new().get(&url).header("Authorization", format!("Bearer {token}"))
    })
    .await
    .map_err(ServerFnError::new)?;

    if !response.status().is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(ServerFnError::new(format!("Gagal mengambil stock: {text}")));
    }

    response
        .json::<Vec<StockLevelDto>>()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")))
}

#[component]
pub fn StockLevelsPage() -> impl IntoView {
    let outlets = create_resource(|| (), |_| list_outlets_for_stock_view());
    let (selected_outlet, set_selected_outlet) = create_signal(String::new());

    let stock = create_resource(
        move || selected_outlet.get(),
        |outlet_id| async move {
            let param = if outlet_id.is_empty() { None } else { Some(outlet_id) };
            list_stock_for_outlet_view(param).await
        },
    );

    view! {
        <div class="dashboard-page">
            <h1>"Stock Saat Ini"</h1>
            <p>"Jumlah stock terkini per produk di satu outlet, berdasarkan cache stock_levels (sumber kebenaran tetap stock_movements, lihat README)."</p>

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
                <h2>"Daftar Stock"</h2>
                <Suspense fallback=move || view! { <p>"Memuat..."</p> }>
                    {move || stock.get().map(|result| match result {
                        Ok(stock_list) => {
                            if stock_list.is_empty() {
                                view! { <p>"Pilih outlet di atas, atau outlet ini belum punya produk dengan stock tercatat."</p> }.into_view()
                            } else {
                                view! {
                                    <div class="report-table-wrapper">
                                        <table class="report-table">
                                            <thead>
                                                <tr>
                                                    <th>"Produk"</th>
                                                    <th>"Quantity"</th>
                                                    <th>"Ambang Minimal"</th>
                                                    <th>"Status"</th>
                                                </tr>
                                            </thead>
                                            <tbody>
                                                {stock_list.into_iter().map(|s| {
                                                    // Sama seperti query SQL dashboard (quantity <= min_stock_alert) —
                                                    // min_stock_alert None diperlakukan seolah 0 (tidak pernah menipis),
                                                    // konsisten dengan default kolom DB (DEFAULT 0, bukan NULL).
                                                    let is_low = s.min_stock_alert.map(|min| s.quantity <= min).unwrap_or(false);
                                                    let row_class = if is_low { "error-message" } else { "" };
                                                    view! {
                                                        <tr class=row_class>
                                                            <td>{s.product_name}</td>
                                                            <td>{s.quantity.to_string()}</td>
                                                            <td>{s.min_stock_alert.map(|m| m.to_string()).unwrap_or_else(|| "—".to_string())}</td>
                                                            <td>{if is_low { "Menipis" } else { "Aman" }}</td>
                                                        </tr>
                                                    }
                                                }).collect_view()}
                                            </tbody>
                                        </table>
                                    </div>
                                }.into_view()
                            }
                        },
                        Err(e) => view! { <p class="error-message">{format!("Gagal memuat stock: {e}")}</p> }.into_view(),
                    })}
                </Suspense>
            </div>
        </div>
    }
}
