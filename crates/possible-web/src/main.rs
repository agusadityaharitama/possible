mod api_client;
mod app;
mod auth_state;
mod offline_store;
mod pages;
mod qr_render;
mod provisional_receipt;
mod receipt_print;
mod sync_manager;

use app::App;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount_to_body(App);
}
