//! Render struk ke HTML untuk dicetak lewat window.print() browser —
//! jalur utama cetak struk di PWA (fitur #8), karena mendukung printer
//! apa pun yang sudah terpasang driver-nya di OS (thermal, dot-matrix,
//! atau biasa), tanpa butuh Web Bluetooth/USB API yang tidak didukung
//! semua browser (terutama Safari/iOS — lihat catatan strategi hardware
//! yang sudah disepakati di awal desain).
//!
//! CSS di sini menggunakan @media print untuk memformat lebar struk
//! standar printer thermal (58mm/80mm) — ukuran default 80mm.

use possible_core::Receipt;

pub fn render_receipt_html(receipt: &Receipt) -> String {
    let lines_html: String = receipt
        .lines
        .iter()
        .map(|line| {
            format!(
                r#"<tr>
                    <td colspan="2">{name}</td>
                </tr>
                <tr>
                    <td>{qty} x {price}</td>
                    <td class="right">{total}</td>
                </tr>"#,
                name = html_escape(&line.product_name),
                qty = line.quantity,
                price = format_currency(line.unit_price),
                total = format_currency(line.line_total),
            )
        })
        .collect();

    let payments_html: String = receipt
        .payments
        .iter()
        .map(|p| {
            format!(
                r#"<tr><td>{label}</td><td class="right">{amount}</td></tr>"#,
                label = html_escape(&p.method_label),
                amount = format_currency(p.amount),
            )
        })
        .collect();

    let change_html = receipt
        .change_amount
        .map(|c| {
            format!(
                r#"<tr><td>Kembalian</td><td class="right">{}</td></tr>"#,
                format_currency(c)
            )
        })
        .unwrap_or_default();

    let footer_html = receipt
        .footer_note
        .as_ref()
        .map(|note| format!(r#"<p class="footer-note">{}</p>"#, html_escape(note)))
        .unwrap_or_default();

    format!(
        r#"<!DOCTYPE html>
<html lang="id">
<head>
<meta charset="utf-8" />
<title>Struk {invoice}</title>
<style>
  @media print {{
    @page {{ size: 80mm auto; margin: 0; }}
    body {{ margin: 0; }}
  }}
  body {{
    font-family: 'Courier New', monospace;
    font-size: 12px;
    width: 80mm;
    margin: 0 auto;
    padding: 8px;
  }}
  h1 {{ font-size: 14px; text-align: center; margin: 4px 0; }}
  .center {{ text-align: center; }}
  .right {{ text-align: right; }}
  table {{ width: 100%; border-collapse: collapse; }}
  td {{ padding: 1px 0; }}
  hr {{ border: none; border-top: 1px dashed #000; margin: 6px 0; }}
  .footer-note {{ text-align: center; margin-top: 8px; font-size: 11px; }}
</style>
</head>
<body>
  <h1>{company_name}</h1>
  <p class="center">{outlet_name}{outlet_address}</p>
  <hr />
  <p>Invoice: {invoice}<br/>
     Kasir: {cashier}<br/>
     {created_at}</p>
  <hr />
  <table>{lines_html}</table>
  <hr />
  <table>
    <tr><td>Subtotal</td><td class="right">{subtotal}</td></tr>
    <tr><td>Diskon</td><td class="right">-{discount}</td></tr>
    <tr><td>Pajak</td><td class="right">{tax}</td></tr>
    <tr><td><b>Total</b></td><td class="right"><b>{grand_total}</b></td></tr>
  </table>
  <hr />
  <table>{payments_html}{change_html}</table>
  {footer_html}
  <script>window.onload = () => window.print();</script>
</body>
</html>"#,
        invoice = html_escape(&receipt.invoice_number),
        company_name = html_escape(&receipt.company_name),
        outlet_name = html_escape(&receipt.outlet_name),
        outlet_address = receipt
            .outlet_address
            .as_ref()
            .map(|a| format!("<br/>{}", html_escape(a)))
            .unwrap_or_default(),
        cashier = html_escape(&receipt.cashier_name),
        created_at = receipt.created_at.format("%d/%m/%Y %H:%M"),
        lines_html = lines_html,
        subtotal = format_currency(receipt.subtotal),
        discount = format_currency(receipt.discount_total),
        tax = format_currency(receipt.tax_total),
        grand_total = format_currency(receipt.grand_total),
        payments_html = payments_html,
        change_html = change_html,
        footer_html = footer_html,
    )
}

fn format_currency(amount: rust_decimal::Decimal) -> String {
    format!("Rp {}", amount.round())
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Buka jendela baru berisi HTML struk (lewat Blob URL — lebih type-safe dan
/// portable antar browser daripada document.write) dan trigger print dialog
/// (script window.print() sudah disisipkan di render_receipt_html, jalan
/// otomatis saat halaman blob itu dimuat).
/// Dipanggil dari pages/cart.rs setelah transaksi berhasil.
pub fn print_receipt(receipt: &Receipt) -> Result<(), String> {
    let html = render_receipt_html(receipt);

    let window = web_sys::window().ok_or("window tidak tersedia")?;

    let blob_parts = js_sys::Array::new();
    blob_parts.push(&wasm_bindgen::JsValue::from_str(&html));

    let mut blob_options = web_sys::BlobPropertyBag::new();
    blob_options.type_("text/html");
    let blob = web_sys::Blob::new_with_str_sequence_and_options(&blob_parts, &blob_options)
        .map_err(|e| format!("Gagal membuat Blob struk: {e:?}"))?;

    let url = web_sys::Url::create_object_url_with_blob(&blob)
        .map_err(|e| format!("Gagal membuat URL Blob: {e:?}"))?;

    window
        .open_with_url_and_target_and_features(&url, "_blank", "width=400,height=600")
        .map_err(|e| format!("Gagal membuka jendela print: {e:?}"))?;

    // Catatan: URL blob sengaja TIDAK di-revoke segera — jendela print butuh
    // waktu untuk memuat & mencetak. Browser akan membersihkan blob URL saat
    // dokumen yang memegangnya (jendela print) ditutup atau pada navigasi berikutnya.
    Ok(())
}
