//! Kerangka halaman admin: sidebar navigasi + area konten (`<Outlet/>`).
//! Dipasang sebagai parent route di app.rs, jadi SEMUA halaman admin
//! (kecuali /login) otomatis punya navigasi yang sama — sebelumnya sidebar
//! hanya ada di halaman dashboard, dan halaman lain tidak punya jalan kembali.

use leptos::*;
use leptos_router::{ActionForm, Outlet, A};

#[cfg(feature = "ssr")]
use crate::session::clear_session_cookies;

/// Logout: hapus cookie sesi lalu arahkan ke /login. Refresh token di server
/// tidak dicabut (possible-api belum punya endpoint revoke) — cookie-nya
/// saja yang dihapus dari browser.
#[server]
pub async fn logout_admin() -> Result<(), ServerFnError> {
    clear_session_cookies();
    leptos_axum::redirect("/login");
    Ok(())
}

#[component]
pub fn AdminShell() -> impl IntoView {
    let logout_action = create_server_action::<LogoutAdmin>();

    view! {
        <div class="app-shell">
            <aside class="sidebar">
                <div class="sidebar-brand">
                    <span class="brand-mark">"P"</span>
                    <span class="brand-name">"POSsible"</span>
                    <span class="brand-tag">"Admin"</span>
                </div>
                <nav class="sidebar-nav">
                    <p class="nav-section">"Ringkasan"</p>
                    <A href="/" exact=true>"Dashboard"</A>
                    <p class="nav-section">"Master Data"</p>
                    <A href="/outlets">"Outlet"</A>
                    <A href="/qris-upload">"QRIS Statis"</A>
                    <p class="nav-section">"Inventori"</p>
                    <A href="/stock-levels">"Stock Saat Ini"</A>
                    <A href="/stock-transfer">"Transfer Stock"</A>
                    <p class="nav-section">"Laporan"</p>
                    <A href="/shift-report">"Shift Kasir"</A>
                    <A href="/audit-logs">"Audit Log"</A>
                </nav>
                <ActionForm action=logout_action class="sidebar-footer">
                    <button type="submit" class="btn-ghost logout-btn">"Keluar"</button>
                </ActionForm>
            </aside>
            <div class="main-content">
                <Outlet />
            </div>
        </div>
    }
}
