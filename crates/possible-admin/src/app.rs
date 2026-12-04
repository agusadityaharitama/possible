use leptos::*;
use leptos_meta::*;
use leptos_router::*;

use crate::pages::audit_logs::AuditLogPage;
use crate::pages::dashboard::DashboardPage;
use crate::pages::layout::AdminShell;
use crate::pages::login::AdminLoginPage;
use crate::pages::outlets::OutletsPage;
use crate::pages::qris_upload::QrisUploadPage;
use crate::pages::shift_report::ShiftReportPage;
use crate::pages::stock_levels::StockLevelsPage;
use crate::pages::stock_transfer::StockTransferPage;

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    view! {
        // cargo-leptos mengompilasi style-file (style/admin.css) ke /pkg/<output-name>.css.
        <Stylesheet id="admin-css" href="/pkg/possible-admin.css" />
        <Meta name="viewport" content="width=device-width, initial-scale=1" />
        <Title text="POSsible — Dashboard" />
        <Router>
            <main>
                <Routes>
                    <Route path="/login" view=AdminLoginPage />
                    // Semua halaman lain di dalam AdminShell (sidebar + konten).
                    <Route path="/" view=AdminShell>
                        <Route path="" view=DashboardPage />
                        <Route path="outlets" view=OutletsPage />
                        <Route path="qris-upload" view=QrisUploadPage />
                        <Route path="stock-transfer" view=StockTransferPage />
                        <Route path="stock-levels" view=StockLevelsPage />
                        <Route path="audit-logs" view=AuditLogPage />
                        <Route path="shift-report" view=ShiftReportPage />
                    </Route>
                </Routes>
            </main>
        </Router>
    }
}
