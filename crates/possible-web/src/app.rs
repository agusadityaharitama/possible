use leptos::*;
use leptos_meta::*;
use leptos_router::*;

use crate::auth_state::{clear_session, get_current_user, is_logged_in};
use crate::pages::{cart::CartPage, cashier_shift::CashierShiftPage, login::LoginPage, onboarding::OnboardingWizard, transaction_history::TransactionHistoryPage};
use crate::sync_manager::{on_connection_restored, sync_pending_transactions};

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    // Pasang listener sekali di root — begitu koneksi kembali ('online' event),
    // coba sync semua transaksi yang tertunda di IndexedDB. Ini jalan di
    // background, tidak terikat ke halaman cart secara spesifik, supaya tetap
    // berjalan walau kasir sedang di halaman lain saat koneksi kembali.
    on_connection_restored(|| {
        spawn_local(async {
            let result = sync_pending_transactions().await;
            if result.synced_count > 0 || result.failed_count > 0 {
                leptos::logging::log!(
                    "Sync offline: {} berhasil, {} gagal",
                    result.synced_count,
                    result.failed_count
                );
            }
        });
    });

    view! {
        <Title text="POSsible — Kasir" />
        <Router>
            <main>
                <Routes>
                    <Route path="/" view=ProtectedCartPage />
                    <Route path="/login" view=LoginPage />
                    <Route path="/onboarding" view=OnboardingWizard />
                    <Route path="/history" view=ProtectedHistoryPage />
                    <Route path="/shift" view=ProtectedShiftPage />
                </Routes>
            </main>
        </Router>
    }
}

/// Wrapper yang redirect ke /login jika belum ada access token tersimpan.
/// Cek di sini HANYA "ada token tersimpan atau tidak" — TIDAK verifikasi
/// token itu masih valid/belum expired (butuh decode exp client-side atau
/// panggilan API, tidak dilakukan di sini). Access token yang SUDAH expired
/// tertangani di request pertama lewat interceptor api_client.rs (retry+refresh,
/// lalu redirect via window.location kalau refresh_token juga invalid) — BUKAN
/// di titik ini, yang hanya jalan sekali saat komponen halaman pertama kali dimuat.
#[component]
fn ProtectedCartPage() -> impl IntoView {
    let navigate = leptos_router::use_navigate();

    if !is_logged_in() {
        navigate("/login", Default::default());
        return view! { <p class="redirect-note">"Mengalihkan ke halaman login..."</p> }.into_view();
    }

    view! { <CashierNav /> <CartPage /> }.into_view()
}

#[component]
fn ProtectedHistoryPage() -> impl IntoView {
    let navigate = leptos_router::use_navigate();

    if !is_logged_in() {
        navigate("/login", Default::default());
        return view! { <p class="redirect-note">"Mengalihkan ke halaman login..."</p> }.into_view();
    }

    view! { <CashierNav /> <TransactionHistoryPage /> }.into_view()
}

#[component]
fn ProtectedShiftPage() -> impl IntoView {
    let navigate = leptos_router::use_navigate();

    if !is_logged_in() {
        navigate("/login", Default::default());
        return view! { <p class="redirect-note">"Mengalihkan ke halaman login..."</p> }.into_view();
    }

    view! { <CashierNav /> <CashierShiftPage /> }.into_view()
}

/// Bar navigasi atas untuk halaman yang butuh login: pindah antar halaman
/// kasir, nama kasir yang sedang login, dan tombol Keluar.
#[component]
fn CashierNav() -> impl IntoView {
    let user = get_current_user();
    let navigate = leptos_router::use_navigate();
    let on_logout = move |_| {
        clear_session();
        navigate("/login", Default::default());
    };

    view! {
        <header class="app-header">
            <div class="app-brand">
                <span class="brand-mark">"P"</span>
                <span class="brand-name">"POSsible"</span>
                <span class="brand-tag">"Kasir"</span>
            </div>
            <nav class="app-nav">
                <A href="/" exact=true>"Kasir"</A>
                <A href="/history">"Riwayat"</A>
                <A href="/shift">"Shift"</A>
            </nav>
            <div class="app-user">
                {user.map(|u| view! { <span class="user-name">{u.full_name}</span> })}
                <button type="button" class="btn-ghost" on:click=on_logout>"Keluar"</button>
            </div>
        </header>
    }
}
