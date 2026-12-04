use leptos::*;
use leptos_meta::*;
use leptos_router::*;

use crate::pages::{cart::CartPage, login::LoginPage};

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    view! {
        <Title text="POSsible — Kasir" />
        <Router>
            <main>
                <Routes>
                    <Route path="/" view=CartPage />
                    <Route path="/login" view=LoginPage />
                </Routes>
            </main>
        </Router>
    }
}
