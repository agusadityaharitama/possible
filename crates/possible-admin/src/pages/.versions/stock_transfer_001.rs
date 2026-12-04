//! Halaman admin untuk mengelola transfer stock antar outlet.
//! Server function Leptos (SSR, proxy ke possible-api via reqwest), konsisten
//! dengan pola di qris_upload.rs — pakai authed_request_with_refresh supaya
//! sesi admin tidak terputus saat access token 15 menit expired di tengah kerja.

use leptos::*;
use leptos_router::ActionForm;
use possible_shared::{
    CreateStockTransferRequest, OutletDto, StockTransferItemDto, StockTransferItemRequest,
    StockTransferListItemDto,
};

use crate::session::authed_request_with_refresh;

fn api_base_url() -> String {
    std::env::var("POSSIBLE_API_URL").unwrap_or_else(|_| "http://localhost:3000".to_string())
}

#[server]
pub async fn list_outlets_for_transfer() -> Result<Vec<OutletDto>, ServerFnError> {
    let url = format!("{}/api/v1/outlets", api_base_url());
    let response = authed_request_with_refresh(|token| {
        reqwest::Client::new().get(&url).header("Authorization", format!("Bearer {token}"))
    })
    .await
    .map_err(ServerFnError::new)?;

    response.json::<Vec<OutletDto>>().await.map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")))
}

#[server]
pub async fn list_transfers() -> Result<Vec<StockTransferListItemDto>, ServerFnError> {
    let url = format!("{}/api/v1/stock/transfers", api_base_url());
    let response = authed_request_with_refresh(|token| {
        reqwest::Client::new().get(&url).header("Authorization", format!("Bearer {token}"))
    })
    .await
    .map_err(ServerFnError::new)?;

    response
        .json::<Vec<StockTransferListItemDto>>()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")))
}

#[server]
pub async fn get_transfer_items(transfer_id: String) -> Result<Vec<StockTransferItemDto>, ServerFnError> {
    let url = format!("{}/api/v1/stock/transfers/{transfer_id}/items", api_base_url());
    let response = authed_request_with_refresh(|token| {
        reqwest::Client::new().get(&url).header("Authorization", format!("Bearer {token}"))
    })
    .await
    .map_err(ServerFnError::new)?;

    response
        .json::<Vec<StockTransferItemDto>>()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")))
}

/// Dipakai sekali untuk 3 skenario berbeda di form "buat transfer" — hanya
/// mendukung SATU item per transfer dari UI ini (keputusan sengaja untuk
/// menyederhanakan form; transfer multi-item bisa dibuat lewat API langsung
/// atau lewat perbaikan form di iterasi berikutnya).
#[server]
pub async fn create_transfer(
    from_outlet_id: String,
    to_outlet_id: String,
    product_id: String,
    quantity: String,
) -> Result<(), ServerFnError> {
    let url = format!("{}/api/v1/stock/transfers", api_base_url());

    let qty: rust_decimal::Decimal = quantity
        .parse()
        .map_err(|_| ServerFnError::new("Jumlah harus berupa angka yang valid"))?;
    let from_outlet: uuid::Uuid = from_outlet_id.parse().map_err(|_| ServerFnError::new("Outlet asal tidak valid"))?;
    let to_outlet: uuid::Uuid = to_outlet_id.parse().map_err(|_| ServerFnError::new("Outlet tujuan tidak valid"))?;
    let product: uuid::Uuid = product_id.parse().map_err(|_| ServerFnError::new("Produk tidak valid"))?;

    let body = CreateStockTransferRequest {
        from_outlet_id: from_outlet,
        to_outlet_id: to_outlet,
        items: vec![StockTransferItemRequest {
            product_id: product,
            variant_id: None,
            quantity: qty,
        }],
    };

    let response = authed_request_with_refresh(move |token| {
        reqwest::Client::new()
            .post(&url)
            .header("Authorization", format!("Bearer {token}"))
            .json(&body)
    })
    .await
    .map_err(ServerFnError::new)?;

    if !response.status().is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(ServerFnError::new(format!("Gagal membuat transfer: {text}")));
    }

    Ok(())
}

/// Satu server function generik untuk 3 aksi status (dispatch/complete/cancel)
/// — dibedakan lewat parameter `action`, supaya tidak menulis 3 fungsi proxy
/// yang isinya identik kecuali path URL-nya.
#[server]
pub async fn transition_transfer(transfer_id: String, action: String) -> Result<(), ServerFnError> {
    if !matches!(action.as_str(), "dispatch" | "complete" | "cancel") {
        return Err(ServerFnError::new("Aksi tidak dikenal"));
    }

    let url = format!("{}/api/v1/stock/transfers/{transfer_id}/{action}", api_base_url());

    let response = authed_request_with_refresh(|token| {
        reqwest::Client::new().post(&url).header("Authorization", format!("Bearer {token}"))
    })
    .await
    .map_err(ServerFnError::new)?;

    if !response.status().is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(ServerFnError::new(format!("Aksi gagal: {text}")));
    }

    Ok(())
}

#[component]
pub fn StockTransferPage() -> impl IntoView {
    let outlets = create_resource(|| (), |_| list_outlets_for_transfer());
    let create_action = create_server_action::<CreateTransfer>();
    let transition_action = create_server_action::<TransitionTransfer>();

    // Reload daftar transfer setiap kali create ATAU transition action
    // menyelesaikan sebuah request — supaya status di tabel selalu terkini
    // tanpa user perlu refresh manual.
    let transfers = create_resource(
        move || (create_action.version().get(), transition_action.version().get()),
        |_| list_transfers(),
    );

    view! {
        <div class="dashboard-page">
            <h1>"Transfer Stock Antar Outlet"</h1>

            <div class="dashboard-card">
                <h2>"Buat Transfer Baru"</h2>
                <Suspense fallback=move || view! { <p>"Memuat outlet..."</p> }>
                    {move || outlets.get().map(|result| match result {
                        Ok(outlet_list) => {
                            let outlet_list_2 = outlet_list.clone();
                            view! {
                                <ActionForm action=create_action>
                                    <label for="from_outlet_id">"Outlet Asal"</label>
                                    <select id="from_outlet_id" name="from_outlet_id" required>
                                        <option value="">"-- pilih --"</option>
                                        {outlet_list.into_iter().map(|o| view! {
                                            <option value=o.id.to_string()>{o.name}</option>
                                        }).collect_view()}
                                    </select>

                                    <label for="to_outlet_id">"Outlet Tujuan"</label>
                                    <select id="to_outlet_id" name="to_outlet_id" required>
                                        <option value="">"-- pilih --"</option>
                                        {outlet_list_2.into_iter().map(|o| view! {
                                            <option value=o.id.to_string()>{o.name}</option>
                                        }).collect_view()}
                                    </select>

                                    <label for="product_id">"ID Produk"</label>
                                    <input
                                        id="product_id" type="text" name="product_id"
                                        placeholder="UUID produk — TODO: ganti jadi dropdown pencarian produk"
                                        required
                                    />

                                    <label for="quantity">"Jumlah"</label>
                                    <input id="quantity" type="number" name="quantity" step="0.001" min="0" required />

                                    <button type="submit">"Buat Transfer"</button>
                                </ActionForm>
                            }.into_view()
                        }
                        Err(e) => view! { <p class="error-message">{format!("Gagal memuat outlet: {e}")}</p> }.into_view(),
                    })}
                </Suspense>
                {move || create_action.value().get().map(|result| match result {
                    Ok(()) => view! { <p>"Transfer berhasil dibuat."</p> }.into_view(),
                    Err(e) => view! { <p class="error-message">{format!("{e}")}</p> }.into_view(),
                })}
            </div>

            <div class="dashboard-card">
                <h2>"Daftar Transfer"</h2>
                <Suspense fallback=move || view! { <p>"Memuat transfer..."</p> }>
                    {move || transfers.get().map(|result| match result {
                        Ok(transfer_list) => view! {
                            <div class="report-table-wrapper">
                                <table class="report-table">
                                    <thead>
                                        <tr>
                                            <th>"Asal"</th>
                                            <th>"Tujuan"</th>
                                            <th>"Status"</th>
                                            <th>"Dibuat"</th>
                                            <th>"Aksi"</th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {transfer_list.into_iter().map(|t| {
                                            let transfer_id = t.id.to_string();
                                            let status = t.status.clone();
                                            view! {
                                                <tr>
                                                    <td>{t.from_outlet_name}</td>
                                                    <td>{t.to_outlet_name}</td>
                                                    <td>{t.status}</td>
                                                    <td>{t.created_at.format("%d/%m/%Y %H:%M").to_string()}</td>
                                                    <td>
                                                        {match status.as_str() {
                                                            "pending" => view! {
                                                                <>
                                                                    <ActionForm action=transition_action>
                                                                        <input type="hidden" name="transfer_id" value=transfer_id.clone() />
                                                                        <input type="hidden" name="action" value="dispatch" />
                                                                        <button type="submit">"Kirim"</button>
                                                                    </ActionForm>
                                                                    <ActionForm action=transition_action>
                                                                        <input type="hidden" name="transfer_id" value=transfer_id.clone() />
                                                                        <input type="hidden" name="action" value="cancel" />
                                                                        <button type="submit">"Batalkan"</button>
                                                                    </ActionForm>
                                                                </>
                                                            }.into_view(),
                                                            "in_transit" => view! {
                                                                <ActionForm action=transition_action>
                                                                    <input type="hidden" name="transfer_id" value=transfer_id.clone() />
                                                                    <input type="hidden" name="action" value="complete" />
                                                                    <button type="submit">"Terima"</button>
                                                                </ActionForm>
                                                            }.into_view(),
                                                            _ => view! { <span>"—"</span> }.into_view(),
                                                        }}
                                                    </td>
                                                </tr>
                                            }
                                        }).collect_view()}
                                    </tbody>
                                </table>
                            </div>
                        }.into_view(),
                        Err(e) => view! { <p class="error-message">{format!("Gagal memuat transfer: {e}")}</p> }.into_view(),
                    })}
                </Suspense>
            </div>
        </div>
    }
}
