use leptos::*;

/// Wizard onboarding perusahaan baru — 4 step:
/// 1. Info dasar (nama perusahaan, owner)
/// 2. Bentuk badan usaha & profil pajak (+ preview eligibility PPh Final)
/// 3. Konfirmasi skema pajak yang ditampilkan sistem
/// 4. Setup outlet pertama
///
/// TODO Fase 0: hubungkan ke endpoint /api/v1/onboarding/* secara berurutan,
/// simpan company_id di state antar step (lewat signal atau query param).
#[component]
pub fn OnboardingWizard() -> impl IntoView {
    let (step, set_step) = create_signal(1_u8);

    view! {
        <div class="onboarding-wizard">
            <h1>"Setup Perusahaan Baru — POSsible"</h1>
            <p>"Step " {move || step.get()} " dari 4"</p>

            {move || match step.get() {
                1 => view! { <div>"Step 1: Info dasar perusahaan"</div> }.into_view(),
                2 => view! { <div>"Step 2: Bentuk badan usaha & profil pajak"</div> }.into_view(),
                3 => view! { <div>"Step 3: Konfirmasi skema pajak"</div> }.into_view(),
                _ => view! { <div>"Step 4: Setup outlet pertama"</div> }.into_view(),
            }}

            <button on:click=move |_| set_step.update(|s| *s = (*s + 1).min(4))>
                "Lanjut"
            </button>
        </div>
    }
}
