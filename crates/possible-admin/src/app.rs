use leptos::*;
use leptos_meta::*;
use leptos_router::*;

use crate::pages::dashboard::DashboardPage;
use crate::pages::login::AdminLoginPage;
use crate::pages::qris_upload::QrisUploadPage;
use crate::pages::stock_transfer::StockTransferPage;

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    view! {
        <Stylesheet id="admin-css" href="/style/admin.css" />
        <Meta name="viewport" content="width=device-width, initial-scale=1" />
        <Title text="POSsible — Dashboard" />
        <Router>
            <main>
                <Routes>
                    <Route path="/login" view=AdminLoginPage />
                    <Route path="/" view=DashboardPage />
                    <Route path="/qris-upload" view=QrisUploadPage />
                    <Route path="/stock-transfer" view=StockTransferPage />
                </Routes>
            </main>
        </Router>
    }
}
