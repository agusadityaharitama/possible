//! Halaman admin untuk upload/ganti QRIS statis per outlet.
//! Pakai server function Leptos (#[server]) — form submit memicu request POST
//! biasa ke server Rust (SSR), yang lalu proxy ke possible-api via reqwest.
//! TIDAK butuh WASM/hydration di client — konsisten dengan possible-admin
//! yang SSR murni.

use leptos::*;
use leptos_router::ActionForm;
use possible_shared::{OutletDto, OutletQrisAssetDto};

/// Server function: list outlet milik company — dipanggil saat halaman load
/// (SSR) untuk isi dropdown pilihan outlet.
///
/// TODO: company_id & JWT admin seharusnya diambil dari session/cookie admin
/// yang login (belum ada auth session di possible-admin — saat ini pakai
/// API key/token statis dari env var sebagai placeholder, TIDAK aman untuk
/// production multi-admin). Lihat catatan keamanan di README.
#[server]
pub async fn list_outlets_for_admin() -> Result<Vec<OutletDto>, ServerFnError> {
    let api_base = std::env::var("POSSIBLE_API_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let admin_token = std::env::var("ADMIN_SESSION_TOKEN").unwrap_or_default();

    let client = reqwest::Client::new();
    let response = client
        .get(format!("{api_base}/api/v1/outlets"))
        .header("Authorization", format!("Bearer {admin_token}"))
        .send()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal menghubungi API: {e}")))?;

    response
        .json::<Vec<OutletDto>>()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")))
}

#[server]
pub async fn get_qris_asset_for_outlet(outlet_id: String) -> Result<Option<OutletQrisAssetDto>, ServerFnError> {
    let api_base = std::env::var("POSSIBLE_API_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let admin_token = std::env::var("ADMIN_SESSION_TOKEN").unwrap_or_default();

    let client = reqwest::Client::new();
    let response = client
        .get(format!("{api_base}/api/v1/outlets/{outlet_id}/qris-asset"))
        .header("Authorization", format!("Bearer {admin_token}"))
        .send()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal menghubungi API: {e}")))?;

    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }

    let asset = response
        .json::<OutletQrisAssetDto>()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")))?;

    Ok(Some(asset))
}

/// Server function untuk upload — menerima bytes file dari ActionForm
/// (multipart/form-data native HTML form, leptos_router handle parsing-nya),
/// proxy ke possible-api sebagai multipart request juga.
#[server(input = leptos::server_fn::codec::MultipartFormData)]
pub async fn upload_qris_image(data: leptos::server_fn::codec::MultipartData) -> Result<(), ServerFnError> {
    let mut multipart = data.into_inner().ok_or_else(|| ServerFnError::new("Data multipart tidak ada"))?;

    let api_base = std::env::var("POSSIBLE_API_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let admin_token = std::env::var("ADMIN_SESSION_TOKEN").unwrap_or_default();

    let mut outlet_id = String::new();
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut file_name = "qris.png".to_string();
    let mut content_type = "image/png".to_string();

    while let Ok(Some(mut field)) = multipart.next_field().await {
        let name = field.name().unwrap_or_default().to_string();

        if name == "outlet_id" {
            let mut buf = Vec::new();
            while let Ok(Some(chunk)) = field.chunk().await {
                buf.extend_from_slice(&chunk);
            }
            outlet_id = String::from_utf8_lossy(&buf).to_string();
        } else if name == "file" {
            file_name = field.file_name().unwrap_or("qris.png").to_string();
            content_type = field.content_type().unwrap_or("image/png").to_string();
            let mut buf = Vec::new();
            while let Ok(Some(chunk)) = field.chunk().await {
                buf.extend_from_slice(&chunk);
            }
            file_bytes = Some(buf);
        }
    }

    let bytes = file_bytes.ok_or_else(|| ServerFnError::new("File tidak ditemukan di form"))?;

    if outlet_id.is_empty() {
        return Err(ServerFnError::new("outlet_id wajib diisi"));
    }

    // Proxy ke possible-api sebagai multipart request baru — server function
    // ini hanya jadi perantara, validasi sesungguhnya (tipe file, ukuran,
    // role) tetap dilakukan di possible-api (lihat routes/outlets.rs), BUKAN
    // di sini, supaya tidak ada duplikasi logic validasi yang bisa out-of-sync.
    let client = reqwest::Client::new();
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name(file_name)
        .mime_str(&content_type)
        .map_err(|e| ServerFnError::new(format!("Content-type tidak valid: {e}")))?;
    let form = reqwest::multipart::Form::new().part("file", part);

    let response = client
        .post(format!("{api_base}/api/v1/outlets/{outlet_id}/qris-asset"))
        .header("Authorization", format!("Bearer {admin_token}"))
        .multipart(form)
        .send()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal menghubungi API: {e}")))?;

    if !response.status().is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(ServerFnError::new(format!("Upload ditolak API: {body}")));
    }

    Ok(())
}

/// Halaman upload QRIS — pilih outlet, lihat gambar aktif saat ini, upload baru.
#[component]
pub fn QrisUploadPage() -> impl IntoView {
    let outlets = create_resource(|| (), |_| list_outlets_for_admin());
    let upload_action = create_server_action::<UploadQrisImage>();
    let (selected_outlet, set_selected_outlet) = create_signal(String::new());

    let current_asset = create_resource(
        move || (selected_outlet.get(), upload_action.version().get()),
        |(outlet_id, _)| async move {
            if outlet_id.is_empty() {
                Ok(None)
            } else {
                get_qris_asset_for_outlet(outlet_id).await
            }
        },
    );

    view! {
        <div class="dashboard-page">
            <h1>"Upload QRIS Statis"</h1>
            <p>
                "Upload gambar QRIS yang sudah Anda dapatkan dari bank/EDC fisik. "
                "Gambar ini akan ditampilkan apa adanya ke pelanggan saat kasir pilih "
                "metode \"QRIS Statis\" — pembayaran dikonfirmasi MANUAL oleh kasir, "
                "bukan diverifikasi otomatis oleh sistem."
            </p>

            <Suspense fallback=move || view! { <p>"Memuat daftar outlet..."</p> }>
                {move || outlets.get().map(|result| match result {
                    Ok(outlet_list) => view! {
                        <div class="dashboard-card">
                            <label for="outlet-select">"Pilih Outlet"</label>
                            <select
                                id="outlet-select"
                                on:change=move |ev| set_selected_outlet.set(event_target_value(&ev))
                            >
                                <option value="">"-- pilih outlet --"</option>
                                {outlet_list.into_iter().map(|o| view! {
                                    <option value=o.id.to_string()>{o.name}</option>
                                }).collect_view()}
                            </select>
                        </div>
                    }.into_view(),
                    Err(e) => view! { <p class="error-message">{format!("Gagal memuat outlet: {e}")}</p> }.into_view(),
                })}
            </Suspense>

            {move || {
                if selected_outlet.get().is_empty() {
                    view! {}.into_view()
                } else {
                    view! {
                        <div class="dashboard-card">
                            <h2>"QRIS Aktif Saat Ini"</h2>
                            <Suspense fallback=move || view! { <p>"Memuat..."</p> }>
                                {move || current_asset.get().map(|result| match result {
                                    Ok(Some(asset)) => view! {
                                        <img src=asset.image_url alt="QRIS aktif" style="max-width: 240px;" />
                                        <p>{format!("File: {}", asset.original_filename)}</p>
                                    }.into_view(),
                                    Ok(None) => view! { <p>"Belum ada QRIS statis untuk outlet ini."</p> }.into_view(),
                                    Err(e) => view! { <p class="error-message">{format!("Error: {e}")}</p> }.into_view(),
                                })}
                            </Suspense>
                        </div>

                        <div class="dashboard-card">
                            <h2>"Upload Gambar Baru"</h2>
                            <ActionForm action=upload_action enctype="multipart/form-data".to_string()>
                                <input type="hidden" name="outlet_id" value=selected_outlet />
                                <input type="file" name="file" accept="image/png,image/jpeg" required />
                                <button type="submit">"Upload"</button>
                            </ActionForm>
                            {move || upload_action.value().get().map(|result| match result {
                                Ok(()) => view! { <p>"Upload berhasil."</p> }.into_view(),
                                Err(e) => view! { <p class="error-message">{format!("Gagal: {e}")}</p> }.into_view(),
                            })}
                        </div>
                    }.into_view()
                }
            }}
        </div>
    }
}
