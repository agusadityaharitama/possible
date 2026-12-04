use leptos::*;
use possible_shared::{
    CreateTransactionItemDto, CreateTransactionPaymentDto, CreateTransactionRequest, PaymentMethod,
    ProductDto, ReceiptDto, TransactionChannel, TransactionDto,
};
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::api_client::{get_authed, post_authed, ApiClientError};
use crate::auth_state::get_current_user;
use crate::offline_store::{cache_products, find_cached_product_by_barcode, queue_pending_transaction};
use crate::pages::qris_modal::{QrisPaymentModal, QrisPaymentOutcome};
use crate::pages::static_qris_modal::StaticQrisModal;
use crate::provisional_receipt::build_provisional_receipt;
use crate::receipt_print::print_receipt;

#[derive(Debug, Clone)]
struct CartLine {
    product: ProductDto,
    quantity: Decimal,
}

impl CartLine {
    fn line_total(&self) -> Decimal {
        self.product.sell_price * self.quantity
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectedPaymentMethod {
    Cash,
    Qris,
    /// QRIS statis yang diupload admin — konfirmasi pembayaran manual oleh kasir.
    QrisStatic,
}

/// Halaman utama kasir — cari produk by barcode, tambah ke cart, pilih metode
/// pembayaran, submit transaksi.
///
/// TODO Fase 2/7 (sisa):
/// - Pilihan outlet_id (saat ini hardcode dari user.outlet_id)
/// - Fallback QRIS offline: QRIS BUTUH koneksi internet (panggil gateway),
///   jadi kalau offline, hanya metode 'cash' yang bisa dipakai — perlu
///   disable opsi QRIS secara eksplisit saat is_browser_online() == false
///   (belum diterapkan, saat ini cuma akan gagal natural saat dicoba).
#[component]
pub fn CartPage() -> impl IntoView {
    let (cart, set_cart) = create_signal(Vec::<CartLine>::new());
    let (barcode_input, set_barcode_input) = create_signal(String::new());
    let (status_message, set_status_message) = create_signal(Option::<String>::None);
    let (is_submitting, set_is_submitting) = create_signal(false);
    let (payment_method, set_payment_method) = create_signal(SelectedPaymentMethod::Cash);
    let (show_qris_modal, set_show_qris_modal) = create_signal(false);
    let (show_static_qris_modal, set_show_static_qris_modal) = create_signal(false);
    /// Diisi setelah QRIS modal melaporkan sukses — dibawa ke submit_transaction
    /// sebagai reference_number pembayaran.
    let (qris_charge_id, set_qris_charge_id) = create_signal(Option::<String>::None);

    let cart_total = move || {
        cart.get()
            .iter()
            .map(|line| line.line_total())
            .sum::<Decimal>()
    };

    let on_scan_barcode = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        set_status_message.set(None);

        let code = barcode_input.get();
        if code.trim().is_empty() {
            return;
        }

        spawn_local(async move {
            match get_authed::<ProductDto>(&format!("/api/v1/products/barcode/{code}")).await {
                Ok(product) => {
                    let _ = cache_products(&[product.clone()]).await;
                    set_cart.update(|lines| {
                        if let Some(existing) = lines.iter_mut().find(|l| l.product.id == product.id) {
                            existing.quantity += Decimal::ONE;
                        } else {
                            lines.push(CartLine {
                                product,
                                quantity: Decimal::ONE,
                            });
                        }
                    });
                    set_barcode_input.set(String::new());
                }
                Err(ApiClientError::Api(e)) => {
                    set_status_message.set(Some(format!("Produk tidak ditemukan: {}", e.message)));
                }
                Err(ApiClientError::Network(_)) => {
                    match find_cached_product_by_barcode(&code).await {
                        Ok(Some(product)) => {
                            set_cart.update(|lines| {
                                if let Some(existing) = lines.iter_mut().find(|l| l.product.id == product.id) {
                                    existing.quantity += Decimal::ONE;
                                } else {
                                    lines.push(CartLine { product, quantity: Decimal::ONE });
                                }
                            });
                            set_barcode_input.set(String::new());
                            set_status_message.set(Some("Mode offline — produk dari cache lokal".to_string()));
                        }
                        _ => {
                            set_status_message.set(Some(
                                "Offline dan produk tidak ada di cache lokal — tidak bisa ditambahkan".to_string(),
                            ));
                        }
                    }
                }
                Err(e) => {
                    set_status_message.set(Some(e.to_string()));
                }
            }
        });
    };

    /// Submit transaksi ke backend — dipanggil langsung untuk cash, atau
    /// setelah QRIS modal melaporkan sukses (qris_charge_id sudah terisi).
    let submit_transaction = move || {
        let lines = cart.get();
        let cart_products: Vec<ProductDto> = lines.iter().map(|l| l.product.clone()).collect();

        let user = match get_current_user() {
            Some(u) => u,
            None => {
                set_status_message.set(Some("Sesi login tidak ditemukan — silakan login ulang".to_string()));
                return;
            }
        };

        let outlet_id = match user.outlet_id {
            Some(id) => id,
            None => {
                set_status_message.set(Some(
                    "Akun ini tidak terikat ke outlet tertentu — pilih outlet dulu sebelum transaksi (belum diimplementasi)".to_string(),
                ));
                return;
            }
        };

        set_is_submitting.set(true);
        set_status_message.set(None);

        let method = payment_method.get();
        let charge_id_for_payment = qris_charge_id.get();

        spawn_local(async move {
            let user_for_receipt = user.clone();
            let grand_total: Decimal = lines.iter().map(|l| l.line_total()).sum();

            let payment = match method {
                SelectedPaymentMethod::Cash => CreateTransactionPaymentDto {
                    payment_method: PaymentMethod::Cash,
                    amount: grand_total,
                    reference_number: None,
                },
                SelectedPaymentMethod::Qris => CreateTransactionPaymentDto {
                    payment_method: PaymentMethod::Qris,
                    amount: grand_total,
                    // reference_number = gateway_charge_id, dipakai backend untuk
                    // link payment_charges ke transaction (lihat routes/transactions.rs).
                    reference_number: charge_id_for_payment,
                },
                SelectedPaymentMethod::QrisStatic => CreateTransactionPaymentDto {
                    payment_method: PaymentMethod::Qris,
                    amount: grand_total,
                    // TIDAK ada reference_number dari gateway (karena tidak ada
                    // gateway yang terlibat) — diberi marker teks jelas supaya
                    // saat audit/rekonsiliasi, pembayaran QRIS manual ini bisa
                    // dibedakan dari QRIS dinamis yang terverifikasi otomatis.
                    reference_number: Some("MANUAL_STATIC_QRIS".to_string()),
                },
            };

            let req = CreateTransactionRequest {
                client_generated_id: Uuid::new_v4(),
                outlet_id,
                customer_id: None,
                channel: TransactionChannel::Offline,
                items: lines
                    .iter()
                    .map(|l| CreateTransactionItemDto {
                        product_id: l.product.id,
                        variant_id: None,
                        quantity: l.quantity,
                        unit_price: l.product.sell_price,
                        discount_amount: Decimal::ZERO,
                    })
                    .collect(),
                payments: vec![payment],
                created_at_client: chrono::Utc::now(),
            };

            match post_authed::<_, TransactionDto>("/api/v1/transactions", &req).await {
                Ok(tx) => {
                    set_status_message.set(Some(format!(
                        "Transaksi berhasil — Invoice {}",
                        tx.invoice_number
                    )));
                    set_cart.set(Vec::new());
                    trigger_print_receipt(tx.id).await;
                }
                Err(ApiClientError::Api(e)) => {
                    set_status_message.set(Some(format!("Gagal: {}", e.message)));
                }
                Err(ApiClientError::Network(_)) => {
                    // Catatan: untuk QRIS, pembayaran SUDAH terjadi di sisi gateway
                    // (modal QRIS sudah konfirmasi sukses sebelum titik ini) —
                    // kalau submit transaction gagal karena network SETELAH itu,
                    // tetap disimpan offline untuk sync nanti supaya uang yang
                    // sudah diterima tidak hilang jejak transaksinya.
                    let req_for_receipt = req.clone();
                    match queue_pending_transaction(req).await {
                        Ok(()) => {
                            set_status_message.set(Some(
                                "Mode offline — transaksi disimpan lokal, akan tersinkron otomatis saat online kembali".to_string(),
                            ));
                            set_cart.set(Vec::new());

                            let receipt = build_provisional_receipt(&req_for_receipt, &cart_products, &user_for_receipt);
                            if let Err(e) = print_receipt(&receipt) {
                                leptos::logging::warn!("Gagal membuka jendela print struk provisional: {e}");
                            }
                        }
                        Err(e) => {
                            set_status_message.set(Some(format!(
                                "Gagal menyimpan transaksi secara offline: {e} — transaksi TIDAK tersimpan, coba lagi"
                            )));
                        }
                    }
                }
                Err(e) => {
                    set_status_message.set(Some(e.to_string()));
                }
            }

            set_is_submitting.set(false);
        });
    };

    let on_checkout = move |_| {
        if cart.get().is_empty() {
            set_status_message.set(Some("Keranjang masih kosong".to_string()));
            return;
        }

        match payment_method.get() {
            SelectedPaymentMethod::Cash => submit_transaction(),
            SelectedPaymentMethod::Qris => {
                // Jangan submit langsung — tampilkan modal QRIS dulu, submit_transaction
                // dipanggil dari on_qris_outcome setelah pembayaran dikonfirmasi sukses.
                set_show_qris_modal.set(true);
            }
            SelectedPaymentMethod::QrisStatic => {
                set_show_static_qris_modal.set(true);
            }
        }
    };

    let on_qris_outcome = move |outcome: QrisPaymentOutcome| {
        set_show_qris_modal.set(false);

        match outcome {
            QrisPaymentOutcome::Succeeded { gateway_charge_id } => {
                set_qris_charge_id.set(Some(gateway_charge_id));
                submit_transaction();
            }
            QrisPaymentOutcome::Cancelled => {
                set_status_message.set(Some("Pembayaran QRIS dibatalkan".to_string()));
            }
            QrisPaymentOutcome::TimedOut => {
                set_status_message.set(Some(
                    "Pembayaran QRIS tidak terdeteksi dalam waktu yang wajar — silakan coba lagi".to_string(),
                ));
            }
        }
    };

    let on_static_qris_confirm = move |_| {
        set_show_static_qris_modal.set(false);
        submit_transaction();
    };

    let on_static_qris_cancel = move |_| {
        set_show_static_qris_modal.set(false);
        set_status_message.set(Some("Pembayaran QRIS statis dibatalkan".to_string()));
    };

    let user_outlet_id = move || get_current_user().and_then(|u| u.outlet_id);

    view! {
        <div class="cart-page">
            <h1>"POSsible — Kasir"</h1>
            <a href="/history">"Lihat Riwayat Transaksi"</a>
            " | "
            <a href="/shift">"Shift Kasir"</a>

            <form on:submit=on_scan_barcode class="barcode-form">
                <input
                    type="text"
                    placeholder="Scan atau ketik barcode..."
                    prop:value=barcode_input
                    on:input=move |ev| set_barcode_input.set(event_target_value(&ev))
                    autofocus
                />
                <button type="submit">"Tambah"</button>
            </form>

            <ul class="cart-lines">
                <For
                    each=move || cart.get()
                    key=|line| line.product.id
                    children=move |line: CartLine| {
                        view! {
                            <li>
                                {line.product.name.clone()} " x " {line.quantity.to_string()}
                                " = Rp " {line.line_total().to_string()}
                            </li>
                        }
                    }
                />
            </ul>

            <p class="cart-total">"Total: Rp " {move || cart_total().to_string()}</p>

            <div class="payment-method-selector">
                <label>
                    <input
                        type="radio"
                        name="payment_method"
                        checked=move || payment_method.get() == SelectedPaymentMethod::Cash
                        on:change=move |_| set_payment_method.set(SelectedPaymentMethod::Cash)
                    />
                    " Tunai"
                </label>
                <label>
                    <input
                        type="radio"
                        name="payment_method"
                        checked=move || payment_method.get() == SelectedPaymentMethod::Qris
                        on:change=move |_| set_payment_method.set(SelectedPaymentMethod::Qris)
                    />
                    " QRIS"
                </label>
                <label>
                    <input
                        type="radio"
                        name="payment_method"
                        checked=move || payment_method.get() == SelectedPaymentMethod::QrisStatic
                        on:change=move |_| set_payment_method.set(SelectedPaymentMethod::QrisStatic)
                    />
                    " QRIS Statis (gambar diupload)"
                </label>
            </div>

            {move || status_message.get().map(|msg| view! { <p class="status-message">{msg}</p> })}

            <button on:click=on_checkout disabled=is_submitting>
                {move || if is_submitting.get() { "Memproses..." } else { "Checkout" }}
            </button>

            {move || {
                if show_qris_modal.get() {
                    match user_outlet_id() {
                        Some(outlet_id) => view! {
                            <QrisPaymentModal
                                outlet_id=outlet_id
                                amount=cart_total()
                                on_outcome=Callback::new(on_qris_outcome)
                            />
                        }.into_view(),
                        None => {
                            set_show_qris_modal.set(false);
                            view! {}.into_view()
                        }
                    }
                } else {
                    view! {}.into_view()
                }
            }}

            {move || {
                if show_static_qris_modal.get() {
                    match user_outlet_id() {
                        Some(outlet_id) => view! {
                            <StaticQrisModal
                                outlet_id=outlet_id
                                amount=cart_total()
                                on_confirm=Callback::new(on_static_qris_confirm)
                                on_cancel=Callback::new(on_static_qris_cancel)
                            />
                        }.into_view(),
                        None => {
                            set_show_static_qris_modal.set(false);
                            view! {}.into_view()
                        }
                    }
                } else {
                    view! {}.into_view()
                }
            }}
        </div>
    }
}

/// Ambil data struk lengkap dari backend lalu trigger window print.
/// Dipanggil setelah create_transaction sukses. Kegagalan di sini TIDAK
/// membatalkan transaksi yang sudah tersimpan — transaksi tetap sah walau
/// cetak struk gagal (misal popup diblokir browser); kasir bisa cetak ulang
/// manual nanti (TODO: tombol "cetak ulang struk" di riwayat transaksi,
/// belum ada halamannya).
async fn trigger_print_receipt(transaction_id: Uuid) {
    match get_authed::<ReceiptDto>(&format!("/api/v1/transactions/{transaction_id}/receipt")).await {
        Ok(receipt_dto) => {
            let receipt = possible_core::Receipt {
                invoice_number: receipt_dto.invoice_number,
                company_name: receipt_dto.company_name,
                outlet_name: receipt_dto.outlet_name,
                outlet_address: receipt_dto.outlet_address,
                cashier_name: receipt_dto.cashier_name,
                transaction_id: receipt_dto.transaction_id,
                created_at: receipt_dto.created_at,
                lines: receipt_dto
                    .lines
                    .into_iter()
                    .map(|l| possible_core::ReceiptLine {
                        product_name: l.product_name,
                        quantity: l.quantity,
                        unit_price: l.unit_price,
                        discount_amount: l.discount_amount,
                        line_total: l.line_total,
                    })
                    .collect(),
                subtotal: receipt_dto.subtotal,
                discount_total: receipt_dto.discount_total,
                tax_total: receipt_dto.tax_total,
                grand_total: receipt_dto.grand_total,
                payments: receipt_dto
                    .payments
                    .into_iter()
                    .map(|p| possible_core::ReceiptPayment {
                        method_label: p.method_label,
                        amount: p.amount,
                    })
                    .collect(),
                change_amount: receipt_dto.change_amount,
                footer_note: receipt_dto.footer_note,
            };

            if let Err(e) = print_receipt(&receipt) {
                leptos::logging::warn!("Gagal membuka jendela print struk: {e}");
            }
        }
        Err(e) => {
            leptos::logging::warn!("Gagal mengambil data struk: {e}");
        }
    }
}
