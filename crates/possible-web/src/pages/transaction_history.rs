use leptos::*;
use possible_shared::{ReceiptDto, TransactionHistoryItemDto};
use uuid::Uuid;

use crate::api_client::{get_authed, ApiClientError};
use crate::auth_state::get_current_user;
use crate::receipt_print::print_receipt;

/// Halaman riwayat transaksi kasir — list transaksi outlet, tombol cetak
/// ulang struk RESMI (bukan provisional) untuk transaksi yang sudah
/// tersinkron ke server. Transaksi yang baru sync dalam 24 jam terakhir
/// (recently_synced) ditandai, supaya kasir mudah temukan transaksi yang
/// tadinya tercetak sebagai "SALINAN SEMENTARA" saat offline dan sekarang
/// sudah punya invoice_number resmi.
#[component]
pub fn TransactionHistoryPage() -> impl IntoView {
    let (status_message, set_status_message) = create_signal(Option::<String>::None);

    let history = create_resource(
        || (),
        |_| async move {
            let user = get_current_user();
            let outlet_id = user.and_then(|u| u.outlet_id);

            match outlet_id {
                Some(id) => {
                    get_authed::<Vec<TransactionHistoryItemDto>>(&format!(
                        "/api/v1/transactions?outlet_id={id}&limit=50"
                    ))
                    .await
                }
                None => Err(crate::api_client::ApiClientError::Network(
                    "Akun ini tidak terikat ke outlet tertentu".to_string(),
                )),
            }
        },
    );

    let on_reprint = move |transaction_id: Uuid| {
        set_status_message.set(None);
        spawn_local(async move {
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
                        // Struk cetak ulang dari sini SUDAH resmi (invoice_number
                        // asli dari server) — footer note TIDAK perlu label
                        // "SALINAN SEMENTARA" seperti struk provisional offline,
                        // tapi tetap ditandai "cetak ulang" untuk transparansi.
                        footer_note: Some("Cetak ulang struk".to_string()),
                    };

                    if let Err(e) = print_receipt(&receipt) {
                        set_status_message.set(Some(format!("Gagal membuka jendela print: {e}")));
                    }
                }
                Err(ApiClientError::Api(e)) => {
                    set_status_message.set(Some(format!("Gagal mengambil struk: {}", e.message)));
                }
                Err(e) => {
                    set_status_message.set(Some(e.to_string()));
                }
            }
        });
    };

    view! {
        <div class="page">
            <h1>"Riwayat Transaksi"</h1>

            {move || status_message.get().map(|msg| view! { <p class="status-message">{msg}</p> })}

            <Suspense fallback=move || view! { <p>"Memuat riwayat..."</p> }>
                {move || history.get().map(|result| match result {
                    Ok(items) => view! {
                        <ul class="cart-lines">
                            <For
                                each=move || items.clone()
                                key=|item| item.id
                                children=move |item: TransactionHistoryItemDto| {
                                    let transaction_id = item.id;
                                    let sync_badge = if item.recently_synced {
                                        view! { <span class="badge badge-info">"Baru sync"</span> }.into_view()
                                    } else {
                                        view! {}.into_view()
                                    };
                                    view! {
                                        <li class="history-item">
                                            <div class="history-main">
                                                <div>
                                                    <b>{item.invoice_number}</b> " " {sync_badge}
                                                </div>
                                                <div class="muted">{item.created_at_client.format("%d/%m/%Y %H:%M").to_string()}</div>
                                            </div>
                                            <div class="history-side">
                                                <span class="history-total">"Rp " {item.grand_total.to_string()}</span>
                                                <button class="btn-secondary btn-sm" on:click=move |_| on_reprint(transaction_id)>
                                                    "Cetak Ulang"
                                                </button>
                                            </div>
                                        </li>
                                    }
                                }
                            />
                        </ul>
                    }.into_view(),
                    Err(e) => view! { <p class="error-message">{format!("Gagal memuat riwayat: {e}")}</p> }.into_view(),
                })}
            </Suspense>
        </div>
    }
}
