use leptos::*;
use leptos_router::A;

/// Dashboard owner/admin — ringkasan penjualan harian, stock rendah, laporan pajak.
/// Layout responsif: mobile (stack), tablet (2 kolom), desktop (sidebar + 4 kolom) —
/// lihat style/admin.css untuk breakpoint lengkap.
///
/// TODO Fase 5: hubungkan ke endpoint laporan nyata (saat ini data contoh statis
/// untuk menunjukkan struktur layout — bukan data asli dari API).
#[component]
pub fn DashboardPage() -> impl IntoView {
    view! {
        <div class="dashboard-layout">
            <aside class="dashboard-sidebar">
                <h2>"POSsible"</h2>
                <nav>
                    <p>"Dashboard"</p>
                    <p>"Produk & Kategori"</p>
                    <p>"Stock"</p>
                    <p><A href="/stock-transfer">"Transfer Stock"</A></p>
                    <p>"Laporan Pajak"</p>
                    <p><A href="/qris-upload">"Upload QRIS Statis"</A></p>
                </nav>
            </aside>

            <div class="dashboard-page">
                <h1>"Dashboard"</h1>

                <div class="dashboard-grid">
                    <div class="dashboard-card">
                        <h2>"Omzet Hari Ini"</h2>
                        <p class="metric-value">"Rp —"</p>
                    </div>
                    <div class="dashboard-card">
                        <h2>"Transaksi Hari Ini"</h2>
                        <p class="metric-value">"—"</p>
                    </div>
                    <div class="dashboard-card">
                        <h2>"Stock Menipis"</h2>
                        <p class="metric-value">"—"</p>
                    </div>
                    <div class="dashboard-card">
                        <h2>"PPN Terkumpul (Bulan Ini)"</h2>
                        <p class="metric-value">"Rp —"</p>
                    </div>
                </div>
            </div>
        </div>
    }
}
