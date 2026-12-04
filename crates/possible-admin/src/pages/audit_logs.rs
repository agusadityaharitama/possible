//! Halaman admin untuk melihat audit log investigasi — read-only, SSR murni
//! untuk render awal. Filter entity_type dilakukan lewat NAVIGASI LINK biasa
//! (bukan dropdown dengan on:change seperti stock_transfer.rs) — `use_query_map`
//! + `create_resource` tetap bereaksi terhadap perubahan query string saat
//! `possible-admin` berjalan hybrid (hydrate aktif, sejak fitur stock_transfer),
//! TANPA perlu event handler tambahan di halaman ini. Server function proxy
//! ke possible-api via reqwest, dibatasi feature "ssr" seperti pola lain.

use leptos::*;
use leptos_router::{use_query_map, A};
use possible_shared::AuditLogDto;

#[cfg(feature = "ssr")]
use crate::session::authed_request_with_refresh;

#[cfg(feature = "ssr")]
fn api_base_url() -> String {
    std::env::var("POSSIBLE_API_URL").unwrap_or_else(|_| "http://localhost:3000".to_string())
}

/// Server function: list audit log, filter opsional by entity_type.
/// HANYA owner/admin yang bisa akses (dicek ulang di possible-api — filter
/// role di sini hanya mencegah request sia-sia, BUKAN satu-satunya lapis
/// otorisasi, karena possible-api sendiri yang jadi sumber kebenaran akhir).
#[server]
pub async fn list_audit_logs_for_admin(entity_type: Option<String>) -> Result<Vec<AuditLogDto>, ServerFnError> {
    let mut url = format!("{}/api/v1/audit-logs?limit=200", api_base_url());
    if let Some(et) = entity_type.filter(|s| !s.is_empty()) {
        url.push_str(&format!("&entity_type={et}"));
    }

    let response = authed_request_with_refresh(|token| {
        reqwest::Client::new().get(&url).header("Authorization", format!("Bearer {token}"))
    })
    .await
    .map_err(ServerFnError::new)?;

    if !response.status().is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(ServerFnError::new(format!("Gagal mengambil audit log: {text}")));
    }

    response
        .json::<Vec<AuditLogDto>>()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")))
}

const ENTITY_TYPES: &[(&str, &str)] = &[
    ("", "Semua"),
    ("product", "Produk (perubahan harga)"),
    ("stock_level", "Stock (adjustment manual)"),
    ("transaction", "Transaksi (void)"),
    ("cashier_shift", "Shift Kasir (selisih kas)"),
];

#[component]
pub fn AuditLogPage() -> impl IntoView {
    let query = use_query_map();
    let selected_entity_type = move || query.get().get("entity_type").cloned().unwrap_or_default();

    let logs = create_resource(selected_entity_type, |entity_type| async move {
        let param = if entity_type.is_empty() { None } else { Some(entity_type) };
        list_audit_logs_for_admin(param).await
    });

    view! {
        <div class="dashboard-page">
            <h1>"Audit Log"</h1>
            <p>
                "Riwayat mutasi sensitif: perubahan harga produk, adjustment stock manual, "
                "void transaksi, dan selisih kas signifikan saat tutup shift. "
                "Hanya owner/admin yang bisa melihat halaman ini."
            </p>

            <div class="dashboard-card">
                <h2>"Filter"</h2>
                <nav>
                    {ENTITY_TYPES.iter().map(|(value, label)| {
                        let href = if value.is_empty() { "/audit-logs".to_string() } else { format!("/audit-logs?entity_type={value}") };
                        view! { <span><A href=href>{*label}</A>" | "</span> }
                    }).collect_view()}
                </nav>
            </div>

            <div class="dashboard-card">
                <Suspense fallback=move || view! { <p>"Memuat audit log..."</p> }>
                    {move || logs.get().map(|result| match result {
                        Ok(log_list) => view! {
                            <div class="report-table-wrapper">
                                <table class="report-table">
                                    <thead>
                                        <tr>
                                            <th>"Waktu"</th>
                                            <th>"Aksi"</th>
                                            <th>"Entitas"</th>
                                            <th>"Nilai Lama"</th>
                                            <th>"Nilai Baru"</th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {log_list.into_iter().map(|log| view! {
                                            <tr>
                                                <td>{log.created_at.format("%d/%m/%Y %H:%M").to_string()}</td>
                                                <td>{log.action}</td>
                                                <td>{log.entity_type}" "{log.entity_id.map(|id| id.to_string()).unwrap_or_default()}</td>
                                                <td><code>{log.old_value.map(|v| v.to_string()).unwrap_or_else(|| "—".to_string())}</code></td>
                                                <td><code>{log.new_value.map(|v| v.to_string()).unwrap_or_else(|| "—".to_string())}</code></td>
                                            </tr>
                                        }).collect_view()}
                                    </tbody>
                                </table>
                            </div>
                        }.into_view(),
                        Err(e) => view! { <p class="error-message">{format!("Gagal memuat: {e}")}</p> }.into_view(),
                    })}
                </Suspense>
            </div>
        </div>
    }
}
