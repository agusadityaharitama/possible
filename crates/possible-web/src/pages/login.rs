use leptos::*;
use leptos_router::use_navigate;
use possible_shared::LoginRequest;

use crate::api_client::{post_public, ApiClientError};
use crate::auth_state::{save_session, StoredSession};

/// Halaman login — form email/password, panggil POST /api/v1/auth/login,
/// simpan token ke localStorage via auth_state, redirect ke halaman kasir.
#[component]
pub fn LoginPage() -> impl IntoView {
    let (email, set_email) = create_signal(String::new());
    let (password, set_password) = create_signal(String::new());
    let (error_message, set_error_message) = create_signal(Option::<String>::None);
    let (is_loading, set_is_loading) = create_signal(false);

    let navigate = use_navigate();

    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        set_error_message.set(None);
        set_is_loading.set(true);

        let email_val = email.get();
        let password_val = password.get();
        let navigate = navigate.clone();

        spawn_local(async move {
            let req = LoginRequest {
                email: email_val,
                password: password_val,
            };

            match post_public::<_, possible_shared::LoginResponse>("/api/v1/auth/login", &req).await {
                Ok(resp) => {
                    save_session(&StoredSession {
                        access_token: resp.access_token,
                        refresh_token: resp.refresh_token,
                        user: resp.user,
                    });
                    set_is_loading.set(false);
                    navigate("/", Default::default());
                }
                Err(ApiClientError::Api(api_err)) => {
                    set_is_loading.set(false);
                    set_error_message.set(Some(api_err.message));
                }
                Err(e) => {
                    set_is_loading.set(false);
                    set_error_message.set(Some(e.to_string()));
                }
            }
        });
    };

    view! {
        <div class="login-page">
            <div class="login-card">
                <div class="app-brand login-brand">
                    <span class="brand-mark">"P"</span>
                    <span class="brand-name">"POSsible"</span>
                    <span class="brand-tag">"Kasir"</span>
                </div>
                <h1>"Masuk untuk mulai berjualan"</h1>
                <form on:submit=on_submit>
                    <div class="field">
                        <label for="email">"Email"</label>
                        <input
                            id="email"
                            type="email"
                            required
                            prop:value=email
                            on:input=move |ev| set_email.set(event_target_value(&ev))
                        />
                    </div>
                    <div class="field">
                        <label for="password">"Password"</label>
                        <input
                            id="password"
                            type="password"
                            required
                            prop:value=password
                            on:input=move |ev| set_password.set(event_target_value(&ev))
                        />
                    </div>

                    {move || error_message.get().map(|msg| view! {
                        <p class="error-message">{msg}</p>
                    })}

                    <button type="submit" disabled=is_loading>
                        {move || if is_loading.get() { "Memproses..." } else { "Masuk" }}
                    </button>
                </form>
            </div>
        </div>
    }
}
