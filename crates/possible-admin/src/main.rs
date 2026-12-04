#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() {
    use axum::Router;
    use leptos::*;
    use leptos_axum::{generate_route_list, LeptosRoutes};
    use possible_admin::app::App;

    let conf = get_configuration(None).await.unwrap();
    let leptos_options = conf.leptos_options;
    let addr = leptos_options.site_addr;
    let routes = generate_route_list(App);

    // Sajikan file hasil build cargo-leptos dari site_root (default target/site):
    // /pkg/possible-admin.{js,wasm,css} untuk hydration + styling. Tanpa ini
    // semua file tersebut 404 dan halaman tidak interaktif (tidak ter-hydrate).
    let site_root = leptos_options.site_root.clone();
    let app = Router::new()
        .leptos_routes(&leptos_options, routes, App)
        .fallback_service(tower_http::services::ServeDir::new(&*site_root))
        .with_state(leptos_options);

    tracing::info!("POSsible Admin dashboard listening on {addr}");
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app.into_make_service())
        .await
        .unwrap();
}

#[cfg(not(feature = "ssr"))]
fn main() {
    // no-op — target WASM (hydrate) dimasuki lewat lib.rs::hydrate(),
    // bukan fn main() biasa. Binary ini hanya ada supaya `cargo build`
    // tanpa feature flag tidak error karena [[bin]] butuh fn main().
}
