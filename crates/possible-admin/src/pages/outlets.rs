//! Master data outlet — tambah, ubah, nonaktifkan/aktifkan lagi outlet
//! (cabang/toko) milik company. Semua panggilan lewat server function yang
//! proxy ke possible-api (POST/PUT /api/v1/outlets), dengan token dari cookie
//! HttpOnly (session.rs) — sama seperti halaman admin lain.
//!
//! Outlet TIDAK pernah dihapus permanen (dirujuk transaksi, stock, user):
//! "hapus" di UI = nonaktifkan (is_active = false), dan bisa diaktifkan lagi.

use leptos::*;
use leptos_router::ActionForm;
use possible_shared::OutletDto;
use uuid::Uuid;

#[cfg(feature = "ssr")]
use crate::session::authed_request_with_refresh;

#[cfg(feature = "ssr")]
fn api_base_url() -> String {
    std::env::var("POSSIBLE_API_URL").unwrap_or_else(|_| "http://localhost:3000".to_string())
}

/// Ambil pesan error yang ramah dari respons gagal possible-api
/// (`{code, message}`), fallback ke body mentah kalau bukan JSON ApiError.
#[cfg(feature = "ssr")]
async fn api_error_message(response: reqwest::Response) -> String {
    let text = response.text().await.unwrap_or_default();
    serde_json::from_str::<possible_shared::ApiError>(&text)
        .map(|e| e.message)
        .unwrap_or(text)
}

#[cfg(feature = "ssr")]
fn blank_to_none(v: String) -> Option<String> {
    let v = v.trim().to_string();
    (!v.is_empty()).then_some(v)
}

#[server]
pub async fn list_outlets_master() -> Result<Vec<OutletDto>, ServerFnError> {
    let url = format!("{}/api/v1/outlets?include_inactive=true", api_base_url());
    let response = authed_request_with_refresh(|token| {
        reqwest::Client::new().get(&url).header("Authorization", format!("Bearer {token}"))
    })
    .await
    .map_err(ServerFnError::new)?;

    if !response.status().is_success() {
        return Err(ServerFnError::new(api_error_message(response).await));
    }
    response
        .json::<Vec<OutletDto>>()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")))
}

#[server]
pub async fn create_outlet_master(name: String, phone: String, address: String) -> Result<(), ServerFnError> {
    let url = format!("{}/api/v1/outlets", api_base_url());
    let body = possible_shared::CreateOutletRequest {
        name,
        address: blank_to_none(address),
        phone: blank_to_none(phone),
    };
    let response = authed_request_with_refresh(|token| {
        reqwest::Client::new()
            .post(&url)
            .header("Authorization", format!("Bearer {token}"))
            .json(&body)
    })
    .await
    .map_err(ServerFnError::new)?;

    if !response.status().is_success() {
        return Err(ServerFnError::new(api_error_message(response).await));
    }
    Ok(())
}

/// Dipakai form edit DAN tombol Nonaktifkan/Aktifkan (lewat hidden field).
/// `is_active` berupa string "true"/"false" karena datang dari form HTML.
#[server]
pub async fn update_outlet_master(
    id: String,
    name: String,
    phone: String,
    address: String,
    is_active: String,
) -> Result<(), ServerFnError> {
    let id: Uuid = id.parse().map_err(|_| ServerFnError::new("ID outlet tidak valid"))?;
    let url = format!("{}/api/v1/outlets/{id}", api_base_url());
    let body = possible_shared::UpdateOutletRequest {
        name,
        address: blank_to_none(address),
        phone: blank_to_none(phone),
        is_active: is_active == "true",
    };
    let response = authed_request_with_refresh(|token| {
        reqwest::Client::new()
            .put(&url)
            .header("Authorization", format!("Bearer {token}"))
            .json(&body)
    })
    .await
    .map_err(ServerFnError::new)?;

    if !response.status().is_success() {
        return Err(ServerFnError::new(api_error_message(response).await));
    }
    Ok(())
}

/// Pesan error dari ServerFnError tanpa prefix teknis
/// ("error running server function: ...").
fn friendly(e: &ServerFnError) -> String {
    match e {
        ServerFnError::ServerError(msg) => msg.clone(),
        other => other.to_string(),
    }
}

#[component]
pub fn OutletsPage() -> impl IntoView {
    let create_action = create_server_action::<CreateOutletMaster>();
    let update_action = create_server_action::<UpdateOutletMaster>();
    let (editing_id, set_editing_id) = create_signal(Option::<Uuid>::None);
    let create_form = create_node_ref::<html::Form>();

    // Muat ulang daftar setiap kali tambah/ubah selesai.
    let outlets = create_resource(
        move || (create_action.version().get(), update_action.version().get()),
        |_| list_outlets_master(),
    );

    // Setelah tambah berhasil: kosongkan form. Setelah ubah berhasil: tutup baris edit.
    create_effect(move |_| {
        if let Some(Ok(())) = create_action.value().get() {
            if let Some(form) = create_form.get() {
                form.reset();
            }
        }
    });
    create_effect(move |_| {
        if let Some(Ok(())) = update_action.value().get() {
            set_editing_id.set(None);
        }
    });

    view! {
        <div class="dashboard-page">
            <div class="page-header">
                <div>
                    <h1>"Outlet"</h1>
                    <p class="page-subtitle">
                        "Kelola cabang/toko usaha Anda. Outlet yang dinonaktifkan tidak muncul "
                        "di kasir dan dropdown lain, tapi riwayat transaksinya tetap tersimpan."
                    </p>
                </div>
            </div>

            <div class="dashboard-card">
                <h2 class="card-title">"Tambah Outlet"</h2>
                <ActionForm action=create_action node_ref=create_form class="form-grid">
                    <div class="field">
                        <label for="new-name">"Nama outlet"</label>
                        <input id="new-name" type="text" name="name" maxlength="100" placeholder="mis. Toko Pusat" required />
                    </div>
                    <div class="field">
                        <label for="new-phone">"Telepon"</label>
                        <input id="new-phone" type="tel" name="phone" placeholder="opsional" />
                    </div>
                    <div class="field field-wide">
                        <label for="new-address">"Alamat"</label>
                        <textarea id="new-address" name="address" rows="2" placeholder="opsional"></textarea>
                    </div>
                    <div class="form-actions field-wide">
                        <button type="submit" disabled=move || create_action.pending().get()>
                            {move || if create_action.pending().get() { "Menyimpan..." } else { "Simpan Outlet" }}
                        </button>
                        {move || create_action.value().get().map(|r| match r {
                            Ok(()) => view! { <span class="success-message">"Outlet ditambahkan."</span> }.into_view(),
                            Err(e) => view! { <span class="error-message">{friendly(&e)}</span> }.into_view(),
                        })}
                    </div>
                </ActionForm>
            </div>

            <div class="dashboard-card">
                <h2 class="card-title">"Daftar Outlet"</h2>
                {move || update_action.value().get().and_then(|r| r.err()).map(|e| view! {
                    <p class="error-message">{friendly(&e)}</p>
                })}
                <Suspense fallback=move || view! { <p class="muted">"Memuat outlet..."</p> }>
                    {move || outlets.get().map(|result| match result {
                        Err(e) => view! { <p class="error-message">{format!("Gagal memuat outlet: {}", friendly(&e))}</p> }.into_view(),
                        Ok(list) if list.is_empty() => view! {
                            <div class="empty-state">
                                <p>"Belum ada outlet."</p>
                                <p class="muted">"Tambahkan outlet pertama Anda lewat form di atas."</p>
                            </div>
                        }.into_view(),
                        Ok(list) => view! {
                            <div class="report-table-wrapper">
                                <table class="report-table">
                                    <thead>
                                        <tr>
                                            <th>"Nama"</th>
                                            <th>"Telepon"</th>
                                            <th>"Alamat"</th>
                                            <th>"Status"</th>
                                            <th class="col-actions">"Aksi"</th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {list.into_iter().map(|o| outlet_row(o, editing_id, set_editing_id, update_action)).collect_view()}
                                    </tbody>
                                </table>
                            </div>
                        }.into_view(),
                    })}
                </Suspense>
            </div>
        </div>
    }
}

/// Satu baris outlet: mode tampil (dengan tombol Ubah + Nonaktifkan/Aktifkan)
/// atau mode edit inline (form di dalam baris, colspan penuh).
fn outlet_row(
    o: OutletDto,
    editing_id: ReadSignal<Option<Uuid>>,
    set_editing_id: WriteSignal<Option<Uuid>>,
    update_action: Action<UpdateOutletMaster, Result<(), ServerFnError>>,
) -> impl IntoView {
    let id = o.id;
    let o = store_value(o);

    move || {
        let o = o.get_value();
        if editing_id.get() == Some(id) {
            view! {
                <tr class="row-editing">
                    <td colspan="5">
                        <ActionForm action=update_action class="form-grid">
                            <input type="hidden" name="id" value=id.to_string() />
                            <input type="hidden" name="is_active" value=o.is_active.to_string() />
                            <div class="field">
                                <label>"Nama outlet"</label>
                                <input type="text" name="name" maxlength="100" value=o.name.clone() required />
                            </div>
                            <div class="field">
                                <label>"Telepon"</label>
                                <input type="tel" name="phone" value=o.phone.clone().unwrap_or_default() />
                            </div>
                            <div class="field field-wide">
                                <label>"Alamat"</label>
                                <textarea name="address" rows="2">{o.address.clone().unwrap_or_default()}</textarea>
                            </div>
                            <div class="form-actions field-wide">
                                <button type="submit" disabled=move || update_action.pending().get()>"Simpan"</button>
                                <button type="button" class="btn-secondary" on:click=move |_| set_editing_id.set(None)>
                                    "Batal"
                                </button>
                            </div>
                        </ActionForm>
                    </td>
                </tr>
            }
            .into_view()
        } else {
            let toggle_label = if o.is_active { "Nonaktifkan" } else { "Aktifkan" };
            let toggle_class = if o.is_active { "btn-danger btn-sm" } else { "btn-secondary btn-sm" };
            view! {
                <tr class:row-inactive=!o.is_active>
                    <td class="cell-strong">{o.name.clone()}</td>
                    <td>{o.phone.clone().unwrap_or_else(|| "—".to_string())}</td>
                    <td class="cell-wrap">{o.address.clone().unwrap_or_else(|| "—".to_string())}</td>
                    <td>
                        {if o.is_active {
                            view! { <span class="badge badge-success">"Aktif"</span> }
                        } else {
                            view! { <span class="badge badge-muted">"Nonaktif"</span> }
                        }}
                    </td>
                    <td class="col-actions">
                        <div class="row-actions">
                            <button type="button" class="btn-secondary btn-sm" on:click=move |_| set_editing_id.set(Some(id))>
                                "Ubah"
                            </button>
                            <ActionForm action=update_action>
                                <input type="hidden" name="id" value=id.to_string() />
                                <input type="hidden" name="name" value=o.name.clone() />
                                <input type="hidden" name="phone" value=o.phone.clone().unwrap_or_default() />
                                <input type="hidden" name="address" value=o.address.clone().unwrap_or_default() />
                                <input type="hidden" name="is_active" value=(!o.is_active).to_string() />
                                <button type="submit" class=toggle_class>{toggle_label}</button>
                            </ActionForm>
                        </div>
                    </td>
                </tr>
            }
            .into_view()
        }
    }
}
