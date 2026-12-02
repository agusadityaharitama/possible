# POSsible

Sistem POS multi-tenant untuk pasar Indonesia — dibangun dengan Rust (Leptos + Axum).

## Struktur Workspace

```
possible/
├── crates/
│   ├── possible-core/     # Domain models & business logic murni (tidak tergantung framework)
│   ├── possible-db/       # Schema, migrations, query layer (sqlx)
│   ├── possible-api/      # Backend Axum — Public API + internal API
│   ├── possible-web/      # Leptos frontend (CSR) — aplikasi kasir, PWA
│   ├── possible-admin/    # Leptos frontend (SSR) — dashboard owner/admin
│   ├── possible-tax/      # Modul kalkulasi pajak Indonesia (PPN, PPh final UMKM)
│   ├── possible-sync/     # Logic offline-first sync & conflict resolution
│   └── possible-shared/   # Types yang dipakai bersama frontend & backend
└── migrations/            # SQL migrations (sqlx)
```

## Keputusan Arsitektur

| Aspek | Pilihan |
|---|---|
| Frontend framework | Leptos (Rust/WASM) |
| Backend framework | Axum |
| Database | PostgreSQL — shared schema + `tenant_id` + Row-Level Security |
| Deployment kasir | PWA (browser-based, offline-first via IndexedDB) |
| Dashboard admin | SSR untuk load time cepat |
| Auth | JWT + refresh token, RBAC (owner/admin/supervisor/cashier) |

## Menjalankan (setelah toolchain siap)

```bash
# Setup database
sqlx database create
sqlx migrate run --source migrations

# Jalankan backend API
cargo run -p possible-api

# Jalankan frontend kasir (dev, perlu `trunk`)
cd crates/possible-web && trunk serve

# Jalankan dashboard admin (SSR, perlu cargo-leptos)
cd crates/possible-admin && cargo leptos watch
```

## UI Multi-Platform (fitur #7)

Styling responsif dengan prioritas device berbeda per aplikasi:
- `possible-web` (kasir) — **tablet-first** (device utama di kasir fisik), grid 2 kolom
  mulai 600px, tetap fungsional di HP (stack vertikal) dan desktop (max-width dibatasi).
  Lihat `crates/possible-web/styles.css`.
- `possible-admin` (dashboard) — **desktop-first** (device utama owner/admin review
  laporan), sidebar + grid 4 kolom mulai 1024px, degradasi ke 2 kolom (tablet) dan
  stack (HP). Lihat `crates/possible-admin/style/admin.css` — perlu `cargo-leptos`
  men-serve folder `style/` sebagai static asset (default sudah didukung).

## Pembayaran QRIS — Dua Jenis (fitur #9)

1. **QRIS Dinamis** (via Xendit) — generate otomatis per transaksi dengan nominal
   terisi, konfirmasi otomatis lewat webhook. Lihat `crates/possible-payment`.
2. **QRIS Statis** (upload manual) — admin upload SEKALI gambar QRIS yang sudah
   didapat dari bank/EDC fisik mereka, ditampilkan apa adanya ke pelanggan.
   Pelanggan input nominal manual, **kasir konfirmasi pembayaran secara manual**
   (sistem TIDAK memverifikasi otomatis). Disimpan di **local disk server**
   (`QRIS_UPLOAD_DIR`, default `./uploads/qris`) — keputusan sederhana untuk
   awal, TIDAK scalable ke multi-server tanpa shared filesystem/volume (misal
   NFS) atau migrasi ke object storage (S3-compatible) di kemudian hari.
  Satu gambar aktif **per outlet** (bukan per perusahaan) — lihat migration
  `0013_outlet_qris_assets.sql`.

### Auth Session Admin & UI Upload QRIS Statis

`possible-admin` sekarang punya halaman `/login` sendiri — server function
`login_admin()` panggil `/api/v1/auth/login` di possible-api, lalu simpan
access+refresh token di **cookie HttpOnly** (lihat `src/session.rs`), BUKAN
lagi env var statis `ADMIN_SESSION_TOKEN` yang lama. Cookie HttpOnly dipilih
(bukan localStorage seperti possible-web) karena possible-admin adalah
aplikasi SSR — JavaScript di browser tidak pernah melihat token sama sekali.

Login ditolak untuk role `cashier` — hanya `owner`/`admin`/`supervisor` yang
boleh masuk ke dashboard admin.

**TODO keamanan yang masih tersisa** (bukan lagi token statis, tapi):
- Refresh token otomatis saat access token expired (saat ini request akan
  gagal dengan 401 dan user harus login ulang manual — belum ada retry).
- Flag `Secure` pada cookie hanya aktif saat `ENVIRONMENT=production` — WAJIB
  deploy di belakang HTTPS di production, jangan expose cookie ini lewat HTTP.

Halaman `/qris-upload` di `possible-admin` memakai **server function Leptos**
(`#[server]`) — form submit biasa (progressive enhancement, tanpa WASM
tambahan), server (SSR) yang proxy request ke `possible-api` lewat `reqwest`.
Konsisten dengan `possible-admin` yang SSR-murni (tidak perlu hydration).

## Catatan Regulasi Pajak (penting, bisa berubah)

Modul `possible-tax` mengimplementasikan aturan per Desember 2026, termasuk **PP 20/2026**
(efektif 22 April 2026) yang mengubah eligibility skema PPh Final UMKM 0.5%:
- Individu & perseroan perorangan: boleh pakai tanpa batas waktu.
- PT/CV/firma/BUMDes yang terdaftar **setelah** 22 April 2026: **tidak boleh** lagi pakai
  skema final — wajib skema umum berbasis laba (PPh Badan 22%, atau 11% efektif untuk
  porsi omzet <= Rp 4,8 M lewat fasilitas Pasal 31E).
- Lihat `crates/possible-tax/src/eligibility.rs` untuk detail dan TODO pengecualian yang
  belum dimodelkan. **Ini bukan nasihat pajak** — verifikasi ke konsultan pajak/KPP.

## Fase Pembangunan

Lihat dokumen perencanaan fase di percakapan — ringkasnya:
0. Fondasi (auth, multi-tenant, RBAC)
1. Master data (produk, kategori, stock)
2. Transaksi inti (POS, struk)
3. Pembayaran & hardware (EDC, QRIS, printer)
4. Online & sync (Public API)
5. Keuangan & pajak
6. Multi-platform UI polish
7. Hardening & skalabilitas
