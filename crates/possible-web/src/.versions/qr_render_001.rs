//! Render QR code dari string QRIS (payment_instruction dari backend) jadi
//! SVG inline — tidak perlu canvas/image generation eksternal, cukup
//! crate `qrcode` (pure Rust, compile ke WASM tanpa masalah) + render manual
//! ke SVG string yang bisa langsung dipasang di DOM lewat view! macro.

use qrcode::QrCode;

/// Render QR code jadi SVG string (siap di-inject sebagai inner_html).
/// Ukuran modul (per-kotak) tetap kecil karena ini ditampilkan di layar,
/// bukan dicetak — beda dari resolusi yang dibutuhkan untuk print.
pub fn render_qr_svg(data: &str) -> Result<String, String> {
    let code = QrCode::new(data.as_bytes()).map_err(|e| format!("Gagal generate QR code: {e}"))?;

    let svg = code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .dark_color(qrcode::render::svg::Color("#000000"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .build();

    Ok(svg)
}
