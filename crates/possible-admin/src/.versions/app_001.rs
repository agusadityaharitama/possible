use leptos::*;
use leptos_meta::*;
use leptos_router::*;

use crate::pages::dashboard::DashboardPage;

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    view! {
        <Title text="POSsible — Dashboard" />
        <Router>
            <main>
                <Routes>
                    <Route path="/" view=DashboardPage />
                </Routes>
            </main>
        </Router>
    }
}
