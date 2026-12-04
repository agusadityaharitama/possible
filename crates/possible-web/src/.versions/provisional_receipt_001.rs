//! Generate Receipt langsung dari data lokal (CreateTransactionRequest + cart),
//! TANPA panggil server — dipakai saat transaksi disimpan offline dan server
//! tidak terjangkau sama sekali untuk ambil data struk resmi (lihat
//! api_client.rs::get_authed yang butuh network).
//!
//! PENTING: struk ini PROVISIONAL (sementara). invoice_number resmi belum ada
//! sampai transaksi tersinkron ke server — di sini kita pakai client_generated_id
//! sebagai referensi sementara, dan label jelas di struk supaya kasir/pelanggan
//! tidak mengira ini dokumen pajak resmi (terutama relevan untuk company yang
//! PKP dan butuh invoice resmi untuk PPN).

use possible_core::{Receipt, ReceiptLine, ReceiptPayment};
use possible_shared::{CreateTransactionRequest, PaymentMethod, ProductDto, UserDto};
use rust_decimal::Decimal;

fn payment_method_label(method: PaymentMethod) -> String {
    match method {
        PaymentMethod::Cash => "Tunai",
        PaymentMethod::Qris => "QRIS",
        PaymentMethod::Debit => "Debit",
        PaymentMethod::Credit => "Kredit",
        PaymentMethod::EwalletGopay => "GoPay",
        PaymentMethod::EwalletOvo => "OVO",
        PaymentMethod::EwalletDana => "DANA",
        PaymentMethod::EwalletShopeepay => "ShopeePay",
        PaymentMethod::Transfer => "Transfer Bank",
    }
    .to_string()
}

/// Bangun Receipt provisional dari request + daftar produk yang dipakai di cart
/// (untuk ambil nama produk, karena CreateTransactionItemDto hanya punya product_id).
///
/// `cashier_name` dan outlet info diambil dari UserDto yang tersimpan di
/// auth_state — TIDAK selengkap data dari server (misal tidak ada nama outlet
/// asli, hanya ID), jadi beberapa field di Receipt hasilnya lebih sederhana
/// dibanding receipt resmi dari get_receipt_from_server.
pub fn build_provisional_receipt(
    req: &CreateTransactionRequest,
    cart_products: &[ProductDto],
    user: &UserDto,
) -> Receipt {
    let lines: Vec<ReceiptLine> = req
        .items
        .iter()
        .map(|item| {
            let product_name = cart_products
                .iter()
                .find(|p| p.id == item.product_id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "Produk".to_string());

            let line_total = (item.unit_price * item.quantity) - item.discount_amount;

            ReceiptLine {
                product_name,
                quantity: item.quantity,
                unit_price: item.unit_price,
                discount_amount: item.discount_amount,
                line_total,
            }
        })
        .collect();

    let subtotal: Decimal = lines.iter().map(|l| l.line_total).sum();
    let discount_total: Decimal = req.items.iter().map(|i| i.discount_amount).sum();

    // TIDAK menghitung pajak di client — server yang punya otoritas kalkulasi
    // pajak (lihat create_transaction di possible-api). Struk provisional ini
    // sengaja menampilkan tax_total = 0 dan catatan bahwa nominal final akan
    // dikonfirmasi setelah sync, supaya tidak ada klaim pajak yang salah
    // tercetak di tangan pelanggan.
    let tax_total = Decimal::ZERO;
    let grand_total = subtotal;

    let payments: Vec<ReceiptPayment> = req
        .payments
        .iter()
        .map(|p| ReceiptPayment {
            method_label: payment_method_label(p.payment_method),
            amount: p.amount,
        })
        .collect();

    let total_paid: Decimal = payments.iter().map(|p| p.amount).sum();
    let change_amount = if total_paid > grand_total {
        Some(total_paid - grand_total)
    } else {
        None
    };

    Receipt {
        // Referensi sementara — BUKAN invoice_number resmi. Diberi prefix jelas
        // supaya tidak bisa ketukar dengan format invoice resmi (INV-xxx-yyyymmdd-nnnn).
        invoice_number: format!("SEMENTARA-{}", req.client_generated_id),
        company_name: "—".to_string(), // tidak tersedia offline, lihat TODO di bawah
        outlet_name: "—".to_string(),
        outlet_address: None,
        cashier_name: user.full_name.clone(),
        transaction_id: req.client_generated_id,
        created_at: req.created_at_client,
        lines,
        subtotal,
        discount_total,
        tax_total,
        grand_total,
        payments,
        change_amount,
        footer_note: Some(
            "SALINAN SEMENTARA — belum tersinkron ke server. \
             Struk resmi dengan nomor invoice akan tersedia setelah transaksi \
             berhasil disinkronkan (otomatis saat koneksi internet kembali)."
                .to_string(),
        ),
    }
}

// TODO: company_name dan outlet_name sengaja "—" karena UserDto tidak membawa
// data itu (hanya company_id/outlet_id berupa UUID). Perbaikan: cache data
// company+outlet di IndexedDB juga (mirip product_cache) saat online, supaya
// struk provisional bisa tampil lebih lengkap tanpa perlu field tambahan di JWT.
