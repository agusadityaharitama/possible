use leptos::*;

/// Halaman utama kasir — keranjang belanja & input transaksi.
/// TODO Fase 2: hubungkan ke state cart nyata (possible-core::Cart) +
/// panggilan ke offline_store untuk simpan transaksi lokal saat offline.
#[component]
pub fn CartPage() -> impl IntoView {
    let (cart_total, _set_cart_total) = create_signal(0.0_f64);

    view! {
        <div class="cart-page">
            <h1>"POSsible — Kasir"</h1>
            <p>"Total: Rp " {move || cart_total.get()}</p>
            // TODO: daftar item, tombol tambah produk, pilihan metode pembayaran
        </div>
    }
}
