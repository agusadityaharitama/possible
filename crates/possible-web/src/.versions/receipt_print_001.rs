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

/// Buka jendela baru berisi HTML struk dan trigger print dialog browser.
/// Dipanggil dari pages/cart.rs setelah transaksi berhasil.
pub fn print_receipt(receipt: &Receipt) {
    let html = render_receipt_html(receipt);

    if let Some(window) = web_sys::window() {
        if let Ok(Some(print_window)) = window.open_with_url_and_target_and_features(
            "about:blank",
            "_blank",
            "width=400,height=600",
        ) {
            if let Some(doc) = print_window.document() {
                doc.open().ok();
                // write() butuh &[JsValue] via js_sys — disederhanakan dengan set_body atau
                // document.write via wasm-bindgen. TODO: ganti ke pendekatan yang lebih
                // type-safe (misal Blob URL) jika document.write terbukti tidak stabil
                // di semua browser target (terutama mobile Safari).
                let _ = js_sys::eval(&format!(
                    "document.write({})",
                    serde_json::to_string(&html).unwrap_or_default()
                ));
                doc.close().ok();
            }
        }
    }
}
