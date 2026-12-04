use leptos::*;
use leptos_router::A;
use possible_shared::DashboardSummaryDto;

#[cfg(feature = "ssr")]
use crate::session::authed_request_with_refresh;

#[cfg(feature = "ssr")]
fn api_base_url() -> String {
    std::env::var("POSSIBLE_API_URL").unwrap_or_else(|_| "http://localhost:3000".to_string())
}

#[server]
pub async fn get_dashboard_summary() -> Result<DashboardSummaryDto, ServerFnError> {
    let url = format!("{}/api/v1/dashboard/summary", api_base_url());
    let response = authed_request_with_refresh(|token| {
        reqwest::Client::new().get(&url).header("Authorization", format!("Bearer {token}"))
    })
    .await
    .map_err(ServerFnError::new)?;

    if !response.status().is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(ServerFnError::new(format!("Gagal mengambil ringkasan dashboard: {text}")));
    }

    response
        .json::<DashboardSummaryDto>()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal parse respons: {e}")))
}

/// Dashboard owner/admin — ringkasan penjualan harian, stock rendah, laporan pajak.
/// Layout responsif: mobile (stack), tablet (2 kolom), desktop (sidebar + 4 kolom) —
/// lihat style/admin.css untuk breakpoint lengkap.
///
/// Data metrik sekarang NYATA (dari GET /api/v1/dashboard/summary), bukan lagi
/// placeholder statis — lihat possible-api/src/routes/dashboard.rs untuk
/// catatan keterbatasan timezone (asumsi UTC seragam, belum per-outlet).
#[component]
pub fn DashboardPage() -> impl IntoView {
    let summary = create_resource(|| (), |_| get_dashboard_summary());

    view! {
        <div class="dashboard-layout">
            <aside class="dashboard-sidebar">
                <h2>"POSsible"</h2>
                <nav>
                    <p>"Dashboard"</p>
                    <p>"Produk & Kategori"</p>
                    <p><A href="/stock-levels">"Stock Saat Ini"</A></p>
                    <p><A href="/stock-transfer">"Transfer Stock"</A></p>
                    <p>"Laporan Pajak"</p>
                    <p><A href="/qris-upload">"Upload QRIS Statis"</A></p>
                    <p><A href="/shift-report">"Laporan Shift Kasir"</A></p>
                    <p><A href="/audit-logs">"Audit Log"</A></p>
                </nav>
            </aside>

            <div class="dashboard-page">
                <h1>"Dashboard"</h1>

                <Suspense fallback=move || view! {
                    <div class="dashboard-grid">
                        <div class="dashboard-card"><h2>"Omzet Hari Ini"</h2><p class="metric-value">"Memuat..."</p></div>
                        <div class="dashboard-card"><h2>"Transaksi Hari Ini"</h2><p class="metric-value">"Memuat..."</p></div>
                        <div class="dashboard-card"><h2>"Stock Menipis"</h2><p class="metric-value">"Memuat..."</p></div>
                        <div class="dashboard-card"><h2>"PPN Terkumpul (Bulan Ini)"</h2><p class="metric-value">"Memuat..."</p></div>
                    </div>
                }>
                    {move || summary.get().map(|result| match result {
                        Ok(s) => view! {
                            <div class="dashboard-grid">
                                <div class="dashboard-card">
                                    <h2>"Omzet Hari Ini"</h2>
                                    <p class="metric-value">{format!("Rp {}", s.today_revenue)}</p>
                                </div>
                                <div class="dashboard-card">
                                    <h2>"Transaksi Hari Ini"</h2>
                                    <p class="metric-value">{s.today_transaction_count.to_string()}</p>
                                </div>
                                <div class="dashboard-card">
                                    <h2>"Stock Menipis"</h2>
                                    <p class="metric-value">{s.low_stock_count.to_string()}</p>
                                </div>
                                <div class="dashboard-card">
                                    <h2>"PPN Terkumpul (Bulan Ini)"</h2>
                                    <p class="metric-value">{format!("Rp {}", s.ppn_collected_this_month)}</p>
                                </div>
                            </div>
                        }.into_view(),
                        Err(e) => view! {
                            <p class="error-message">{format!("Gagal memuat ringkasan dashboard: {e}")}</p>
                        }.into_view(),
                    })}
                </Suspense>
            </div>
        </div>
    }
}
