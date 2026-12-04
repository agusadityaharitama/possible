//! Halaman login admin — form email/password, server function panggil
//! POST /api/v1/auth/login di possible-api, simpan hasil di cookie HttpOnly
//! (lihat session.rs) — GANTI dari ADMIN_SESSION_TOKEN env var statis.

use leptos::*;
use leptos_router::{use_navigate, ActionForm};
#[cfg(feature = "ssr")]
use possible_shared::LoginRequest;

#[cfg(feature = "ssr")]
use crate::session::set_session_cookies;

#[cfg(feature = "ssr")]
fn api_base_url() -> String {
    std::env::var("POSSIBLE_API_URL").unwrap_or_else(|_| "http://localhost:3000".to_string())
}

#[server]
pub async fn login_admin(email: String, password: String) -> Result<(), ServerFnError> {
    let client = reqwest::Client::new();
    let req = LoginRequest { email, password };

    let response = client
        .post(format!("{}/api/v1/auth/login", api_base_url()))
        .json(&req)
        .send()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal menghubungi API: {e}")))?;

    if !response.status().is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(ServerFnError::new(format!("Login gagal: {body}")));
    }

    let login_response: possible_shared::LoginResponse = response
        .json()
        .await
        .map_err(|e| ServerFnError::new(format!("Gagal parse respons login: {e}")))?;

    // TODO: tolak login di sini jika login_response.user.role bukan
    // owner/admin/supervisor — saat ini cashier juga bisa "login" ke dashboard
    // admin selama kredensialnya valid, padahal dashboard ini seharusnya
    // khusus untuk role manajerial. Perlu ditambahkan setelah UserRole
    // dipastikan ikut diserialisasi lengkap di LoginResponse (sudah ada,
    // tinggal cek di sini).
    if !matches!(
        login_response.user.role,
        possible_shared::UserRole::Owner | possible_shared::UserRole::Admin | possible_shared::UserRole::Supervisor
    ) {
        return Err(ServerFnError::new(
            "Akun ini tidak memiliki akses ke dashboard admin (hanya owner/admin/supervisor)",
        ));
    }

    set_session_cookies(&login_response.access_token, &login_response.refresh_token);

    Ok(())
}

#[component]
pub fn AdminLoginPage() -> impl IntoView {
    let login_action = create_server_action::<LoginAdmin>();
    let navigate = use_navigate();

    // Setelah login server function sukses, redirect ke dashboard.
    // create_effect dipakai karena ini efek samping client-visible (navigasi)
    // yang bereaksi terhadap hasil action, bukan bagian dari render langsung.
    create_effect(move |_| {
        if let Some(Ok(())) = login_action.value().get() {
            navigate("/", Default::default());
        }
    });

    view! {
        <div class="auth-page">
            <div class="auth-card">
                <div class="sidebar-brand auth-brand">
                    <span class="brand-mark">"P"</span>
                    <span class="brand-name">"POSsible"</span>
                    <span class="brand-tag">"Admin"</span>
                </div>
                <h1>"Masuk ke dashboard"</h1>
                <p class="page-subtitle">"Khusus owner, admin dan supervisor."</p>
                <ActionForm action=login_action class="auth-form">
                    <div class="field">
                        <label for="email">"Email"</label>
                        <input id="email" type="email" name="email" autocomplete="username" required />
                    </div>
                    <div class="field">
                        <label for="password">"Password"</label>
                        <input id="password" type="password" name="password" autocomplete="current-password" required />
                    </div>
                    <button type="submit" class="btn-block" disabled=move || login_action.pending().get()>
                        {move || if login_action.pending().get() { "Memproses..." } else { "Masuk" }}
                    </button>
                </ActionForm>

                {move || login_action.value().get().map(|result| match result {
                    Ok(()) => view! { <p class="success-message">"Berhasil, mengalihkan..."</p> }.into_view(),
                    Err(ServerFnError::ServerError(msg)) => view! { <p class="error-message">{msg}</p> }.into_view(),
                    Err(e) => view! { <p class="error-message">{e.to_string()}</p> }.into_view(),
                })}
            </div>
        </div>
    }
}
