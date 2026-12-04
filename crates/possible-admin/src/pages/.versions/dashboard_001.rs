use leptos::*;

/// Dashboard owner/admin — ringkasan penjualan harian, stock rendah, dll.
/// TODO Fase 5: hubungkan ke endpoint laporan (laba-rugi, pajak harian/bulanan).
#[component]
pub fn DashboardPage() -> impl IntoView {
    view! {
        <div class="dashboard-page">
            <h1>"POSsible — Dashboard"</h1>
            <p>"Ringkasan penjualan akan tampil di sini."</p>
        </div>
    }
}
