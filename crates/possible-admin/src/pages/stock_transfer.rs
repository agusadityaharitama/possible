//! Halaman admin untuk mengelola transfer stock antar outlet.
//! Server function Leptos, proxy ke possible-api via reqwest (hanya berjalan
//! di sisi server — lihat guard `#[cfg(feature = "ssr")]` pada body function
//! dan helper-nya). Komponen `StockTransferPage` di bawah berjalan di DUA
//! target (SSR untuk render awal, hydrate/WASM untuk interaktivitas seperti
//! filter produk per outlet asal) — pakai `authed_request_with_refresh`
//! (session.rs) supaya sesi admin tidak terputus saat access token 15 menit
//! expired di tengah kerja.

use leptos::*;
use leptos_router::ActionForm;
use possible_shared::{OutletDto, ProductDto, StockTransferItemDto, StockTransferListItemDto};
#[cfg(feature = "ssr")]
use possible_shared::{CreateStockTransferRequest, StockTransferItemRequest};

#[cfg(feature = "ssr")]
use crate::session::authed_request_with_refresh;

#[cfg(feature = "ssr")]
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

/// List produk — dipakai untuk dropdown pencarian produk di form transfer.
/// Dipanggil dari client (WASM, setelah hydration) setiap kali dropdown
/// outlet asal berubah — server function Leptos otomatis bisa dipanggil
/// dari browser lewat endpoint internal, TANPA WASM perlu tahu/menyimpan
/// token auth sendiri (token tetap di cookie HttpOnly, hanya server yang
/// membacanya — lihat session.rs).
///
/// `outlet_id`: jika diisi, filter ke produk yang punya stock > 0 di outlet
/// itu (lewat GET /api/v1/stock/levels). Jika kosong/None, balas semua produk
/// aktif perusahaan (dipakai saat halaman baru dimuat, sebelum outlet dipilih).
#[server]
pub async fn list_products_for_transfer(outlet_id: Option<String>) -> Result<Vec<ProductDto>, ServerFnError> {
    let all_products_url = format!("{}/api/v1/products", api_base_url());

    let Some(outlet_id) = outlet_id.filter(|s| !s.is_empty()) else {
        let response = authed_request_with_refresh(|token| {
            reqwest::Client::new().get(&all_products_url).header("Authorization", format!("Bearer {token}"))
        })
        .await
        .map_err(ServerFnError::new)?;
        return response
            .json::<Vec<ProductDto>>()
            .await
            .map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")));
    };

    // Ambil stock_levels outlet ini, lalu ambil detail produk lengkap dari
    // /products dan filter ke yang quantity > 0 saja di outlet tersebut.
    let stock_url = format!("{}/api/v1/stock/levels?outlet_id={outlet_id}", api_base_url());
    let stock_response = authed_request_with_refresh(|token| {
        reqwest::Client::new().get(&stock_url).header("Authorization", format!("Bearer {token}"))
    })
    .await
    .map_err(ServerFnError::new)?;

    let stock_levels: Vec<possible_shared::StockLevelDto> = stock_response
        .json()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal parse stock levels: {e}")))?;

    let available_product_ids: std::collections::HashSet<uuid::Uuid> = stock_levels
        .into_iter()
        .filter(|s| s.quantity > rust_decimal::Decimal::ZERO)
        .map(|s| s.product_id)
        .collect();

    let products_response = authed_request_with_refresh(|token| {
        reqwest::Client::new().get(&all_products_url).header("Authorization", format!("Bearer {token}"))
    })
    .await
    .map_err(ServerFnError::new)?;

    let all_products: Vec<ProductDto> = products_response
        .json()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")))?;

    Ok(all_products.into_iter().filter(|p| available_product_ids.contains(&p.id)).collect())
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

    // Signal terpisah untuk outlet asal yang SEDANG dipilih — ini yang membuat
    // dropdown produk reaktif. Berubah lewat on:change di <select> (butuh
    // hydration/WASM supaya event handler ini benar-benar jalan di browser).
    let (selected_from_outlet, set_selected_from_outlet) = create_signal(String::new());

    // Transfer yang sedang di-expand untuk lihat detail item — None berarti
    // tidak ada baris yang di-expand. Simpan sebagai String (id) bukan Option<Uuid>
    // supaya mudah dibandingkan di view! tanpa parsing berulang.
    let (expanded_transfer_id, set_expanded_transfer_id) = create_signal(String::new());

    // Reload daftar produk setiap kali selected_from_outlet berubah.
    let products = create_resource(
        move || selected_from_outlet.get(),
        |outlet_id| async move {
            let outlet_param = if outlet_id.is_empty() { None } else { Some(outlet_id) };
            list_products_for_transfer(outlet_param).await
        },
    );

    // Reload daftar transfer setiap kali create ATAU transition action
    // menyelesaikan sebuah request — supaya status di tabel selalu terkini
    // tanpa user perlu refresh manual.
    let transfers = create_resource(
        move || (create_action.version().get(), transition_action.version().get()),
        |_| list_transfers(),
    );

    // Satu resource tunggal yang bergantung pada expanded_transfer_id — sama
    // seperti pola `products` di atas, bukan satu resource per baris tabel.
    // Saat expanded_transfer_id kosong (belum ada baris di-expand / baru
    // ditutup), balas list kosong tanpa memanggil API sama sekali.
    //
    // AMAN karena HANYA SATU baris yang bisa di-expand bersamaan (expanded_transfer_id
    // adalah String tunggal, bukan Set/Vec) — kalau nanti diubah untuk mendukung
    // multi-expand, resource ini WAJIB diubah jadi per-baris (keyed by transfer id),
    // kalau tidak semua baris yang terbuka akan menampilkan data yang sama.
    let transfer_items = create_resource(
        move || expanded_transfer_id.get(),
        |transfer_id| async move {
            if transfer_id.is_empty() { Ok(vec![]) } else { get_transfer_items(transfer_id).await }
        },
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
                                    <select
                                        id="from_outlet_id"
                                        name="from_outlet_id"
                                        required
                                        on:change=move |ev| set_selected_from_outlet.set(event_target_value(&ev))
                                    >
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

                                    <label for="product_id">"Produk"</label>
                                    <p class="qris-status">
                                        "Pilih outlet asal dulu untuk melihat produk yang stoknya tersedia di sana."
                                    </p>
                                    <Suspense fallback=move || view! { <p>"Memuat produk..."</p> }>
                                        {move || products.get().map(|result| match result {
                                            Ok(product_list) => view! {
                                                <select id="product_id" name="product_id" required>
                                                    <option value="">"-- pilih produk --"</option>
                                                    {product_list.into_iter().map(|p| view! {
                                                        <option value=p.id.to_string()>
                                                            {format!("{} ({})", p.name, p.sku)}
                                                        </option>
                                                    }).collect_view()}
                                                </select>
                                            }.into_view(),
                                            Err(e) => view! { <p class="error-message">{format!("Gagal memuat produk: {e}")}</p> }.into_view(),
                                        })}
                                    </Suspense>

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
                                            let transfer_id_toggle = transfer_id.clone();
                                            let transfer_id_check = transfer_id.clone();
                                            let status = t.status.clone();
                                            // Satu salinan per ActionForm: children tiap form
                                            // adalah closure `move` yang mengambil alih nilainya.
                                            let transfer_id_dispatch = transfer_id.clone();
                                            let transfer_id_cancel = transfer_id.clone();
                                            view! {
                                                <tr>
                                                    <td>{t.from_outlet_name}</td>
                                                    <td>{t.to_outlet_name}</td>
                                                    <td>{t.status}</td>
                                                    <td>{t.created_at.format("%d/%m/%Y %H:%M").to_string()}</td>
                                                    <td>
                                                        <button
                                                            type="button"
                                                            on:click=move |_| {
                                                                let current = expanded_transfer_id.get();
                                                                if current == transfer_id_toggle {
                                                                    // Klik lagi baris yang sudah terbuka -> tutup.
                                                                    set_expanded_transfer_id.set(String::new());
                                                                } else {
                                                                    set_expanded_transfer_id.set(transfer_id_toggle.clone());
                                                                }
                                                            }
                                                        >
                                                            "Lihat Item"
                                                        </button>
                                                        {match status.as_str() {
                                                            "pending" => view! {
                                                                <>
                                                                    <ActionForm action=transition_action>
                                                                        <input type="hidden" name="transfer_id" value=transfer_id_dispatch />
                                                                        <input type="hidden" name="action" value="dispatch" />
                                                                        <button type="submit">"Kirim"</button>
                                                                    </ActionForm>
                                                                    <ActionForm action=transition_action>
                                                                        <input type="hidden" name="transfer_id" value=transfer_id_cancel />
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
                                                <Show when=move || expanded_transfer_id.get() == transfer_id_check>
                                                    <tr>
                                                        <td colspan="5">
                                                            <Suspense fallback=move || view! { <p>"Memuat item..."</p> }>
                                                                {move || transfer_items.get().map(|result| match result {
                                                                    Ok(items) if items.is_empty() => view! {
                                                                        <p>"Tidak ada item (atau masih memuat)."</p>
                                                                    }.into_view(),
                                                                    Ok(items) => view! {
                                                                        <ul>
                                                                            {items.into_iter().map(|i| view! {
                                                                                <li>{format!("{} — {} unit", i.product_name, i.quantity)}</li>
                                                                            }).collect_view()}
                                                                        </ul>
                                                                    }.into_view(),
                                                                    Err(e) => view! {
                                                                        <p class="error-message">{format!("Gagal memuat item: {e}")}</p>
                                                                    }.into_view(),
                                                                })}
                                                            </Suspense>
                                                        </td>
                                                    </tr>
                                                </Show>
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
