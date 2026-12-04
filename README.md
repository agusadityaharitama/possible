
## Refresh Token Otomatis Kasir — Diselesaikan

`possible-web` (`api_client.rs`) sekarang retry otomatis SEKALI saat respons
pertama HTTP 401 (access token 15 menit expired di tengah shift kasir) —
sebelumnya kasir harus logout manual lalu login lagi.

- **Varian error baru** `ApiClientError::SessionExpired` — dipakai saat
  refresh_token SENDIRI juga expired/invalid (bukan cuma access_token).
  Session langsung dihapus (`clear_session()`) di titik ini; caller yang
  menerima error ini perlu redirect ke `/login` (belum semua caller
  eksplisit menangani redirect — TODO lanjutan, untuk sekarang pesan error
  "Sesi berakhir, silakan login kembali" tampil ke kasir).
- **Diverifikasi SEBELUM mengubah enum**: semua titik panggil `match` pada
  `ApiClientError` di seluruh `possible-web` (cart.rs 2x, cashier_shift.rs,
  qris_modal.rs, dll) sudah punya cabang `Err(e) => ...` catch-all —
  menambah varian baru TIDAK memicu non-exhaustive match di manapun.
- **Pola BEDA dari admin**: `authed_request_with_refresh` di possible-admin
  (server-side, reqwest, closure bisa bangun ulang request) tidak dicontek
  persis — di WASM/gloo-net, request baru dibangun dari PARAMETER ASLI
  (path/body) lewat referensi, bukan dari builder lama yang sudah terkonsumsi.
- **Keamanan localStorage TIDAK berubah** (TODO lama, masih tercatat di
  `auth_state.rs`): token kasir tetap di localStorage, rentan XSS — berbeda
  dari admin yang pakai cookie HttpOnly. Refresh otomatis ini TIDAK
  menyelesaikan isu itu, hanya memperbaiki UX (kasir tidak perlu login ulang
  setiap 15 menit).

## Redirect Otomatis Saat Sesi Habis — Diselesaikan

Kelanjutan langsung dari refresh token otomatis: saat refresh_token SENDIRI
juga invalid/expired (`ApiClientError::SessionExpired`), `possible-web`
sekarang redirect otomatis ke `/login`, bukan cuma menampilkan pesan error.

- Redirect dipakai `web_sys::window().location().set_href("/login")` —
  **FULL PAGE RELOAD**, BUKAN `leptos_router::use_navigate()` (SPA, tanpa
  reload) seperti redirect lain di `app.rs`. Sengaja berbeda: fungsi ini
  dipanggil dari `api_client.rs` yang murni (di luar konteks komponen
  reaktif Leptos, hook router tidak tersedia), DAN full reload memang lebih
  aman untuk kasus ini — memastikan semua state in-memory (keranjang
  belanja dkk) benar-benar bersih.
- **Perlu `web-sys` feature baru**: `"Location"` ditambahkan ke
  `possible-web/Cargo.toml` (sebelumnya tidak ada di daftar fitur).
- TODO lama di `app.rs::ProtectedCartPage` soal ini sudah diperbarui —
  dicatat jelas bahwa verifikasi "token masih valid" tetap TIDAK dilakukan
  di titik render awal, hanya di request pertama via interceptor.

## Virtual Account Xendit — Diselesaikan; EDC Fisik — TETAP Tidak Didukung (bukan keterbatasan sementara)

**Virtual Account**: `XenditGateway::create_virtual_account_charge` sekarang
nyata memanggil `POST /callback_virtual_accounts` (produk Fixed VA Xendit),
bukan lagi `ConfigError` placeholder.

- Field request (`external_id`, `bank_code`, `name`, `is_closed`,
  `expected_amount`) dan response (`id`, `bank_code`, `account_number`,
  `status`) **diverifikasi dari dokumentasi SDK resmi Xendit** (xendit-go),
  BUKAN ditebak — field VA Xendit tidak ikut pola camelCase/snake_case yang
  sama dengan QR Code API yang sudah ada.
- VA dibuat sebagai **"closed"** (`is_closed: true`) — harus dibayar PERSIS
  sebesar `expected_amount`, cocok untuk pembayaran POS yang nominalnya
  sudah pasti sebelum charge dibuat.
- **Webhook VA punya struktur BEDA dari webhook QRIS** — flat (bukan nested
  `{event, data}`), dan TIDAK ada field `status` eksplisit (webhook ini
  HANYA dikirim Xendit untuk event "paid", jadi begitu payload valid,
  statusnya pasti `Succeeded`). `verify_and_parse_webhook` sekarang coba
  parse sebagai QRIS dulu, fallback ke VA jika gagal — SATU endpoint
  callback menerima KEDUA jenis webhook.
- Bank default **BCA**, dikonfigurasi via env var `XENDIT_VA_BANK_CODE` —
  HANYA bank yang sudah diaktifkan di akun Xendit merchant yang akan
  berhasil, bank lain ditolak gateway.
- Tidak perlu migration baru — kolom `charge_method`/`payment_instruction`
  di `payment_charges` sudah `TEXT` generik sejak desain awal (komentar
  kolom sudah menyebut 'qris' | 'virtual_account' | 'edc' sejak awal).

**EDC fisik tetap TIDAK diimplementasikan** — ini BUKAN TODO yang belum
sempat dikerjakan, tapi keterbatasan STRUKTURAL: Xendit tidak punya produk
API standar untuk terminal EDC fisik (beda dari QRIS/VA yang murni API).
EDC fisik biasanya terintegrasi langsung ke bank/vendor mesin EDC itu
sendiri, di luar payment gateway online seperti Xendit. Pesan error
`ConfigError` untuk `ChargeMethod::Edc` diperjelas untuk menyebutkan dua opsi
jika tetap dibutuhkan: (1) terima EDC di luar sistem lalu catat manual
sebagai metode "cash-equivalent", atau (2) integrasi langsung ke API
bank/vendor EDC spesifik (evaluasi terpisah per vendor, di luar scope
`XenditGateway` generik ini).



Halaman baru `/stock-levels` di `possible-admin` — dropdown pilih outlet lalu
tabel semua produk dengan quantity, ambang minimal, dan status (Menipis/Aman).

**Tidak ada perubahan backend** — reuse `GET /api/v1/stock/levels` dan
`StockLevelDto` yang sudah ada sejak fitur kasir. Logika "menipis"
(`quantity <= min_stock_alert`) sengaja disamakan persis dengan query SQL
di `possible-db::repo::dashboard::get_dashboard_summary` (kartu "Stock
Menipis" di dashboard utama) — termasuk cara memperlakukan
`min_stock_alert` NULL (PostgreSQL: `quantity <= NULL` otomatis `false` di
WHERE; Rust: `.unwrap_or(false)` pada `Option::map`), supaya jumlah yang
ditampilkan di kedua halaman tidak pernah berbeda satu sama lain.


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

## Keamanan Public API (fitur #5) — Diselesaikan

Tiga TODO keamanan prioritas tinggi berikut sudah diimplementasikan:

1. **CORS whitelist** — `CorsLayer::permissive()` diganti whitelist origin dari
   env var `CORS_ALLOWED_ORIGINS` (comma-separated). Di `ENVIRONMENT=production`,
   server **menolak start** (`panic!`) kalau env var ini tidak diset — mencegah
   lupa konfigurasi yang diam-diam jadi permissive di production.
2. **API key auth nyata** — `middleware/api_key_auth.rs` sekarang lookup hash
   API key ke tabel `api_keys` (aktif + belum expired), bukan placeholder.
   `last_used_at` diupdate fire-and-forget (tidak blocking response).
3. **Rate limiting in-memory** — `middleware/rate_limiter.rs` pakai token bucket
   per `api_key_id` (DashMap), 100 req/menit + burst 20 req/detik. **KETERBATASAN
   DISADARI**: in-memory TIDAK konsisten kalau backend di-scale multi-instance
   (tiap instance punya counter sendiri) — untuk itu perlu migrasi ke Redis,
   belum diimplementasikan karena menambah dependency infrastruktur yang belum
   perlu di skala awal.

**Env var baru yang dibutuhkan**:
- `CORS_ALLOWED_ORIGINS` — wajib di production, contoh:
  `https://kasir.possible.id,https://admin.possible.id`

Public API sync (`routes/public.rs` — sync transaksi/stock dari partner
eksternal) sendiri **masih belum diimplementasikan penuh** (masih stub
`not_implemented`) — yang baru diselesaikan di sini hanya LAPISAN KEAMANANNYA
(auth + rate limit), bukan logic bisnisnya.

## Audit Logger — Diselesaikan

Mencatat 3 mutasi paling sensitif ke tabel `audit_logs` (bukan middleware
pasif — helper function `record_audit_log_tx`/`record_audit_log` dipanggil
EKSPLISIT di titik mutasi, lihat `middleware/audit_logger.rs` untuk alasan):

1. **price_change** (`routes/products.rs::update_product`) — hanya dicatat
   kalau `sell_price` benar-benar berubah. Gagal log = WARNING saja, tidak
   membatalkan perubahan harga yang sah.
2. **stock_adjustment** (`routes/stock.rs::create_adjustment`) — WAJIB
   berhasil (dalam DB transaction yang sama), gagal log = seluruh adjustment
   di-rollback. Adjustment manual rawan dipakai menutupi kehilangan/pencurian.
3. **void_transaction** (`routes/transactions.rs::void_transaction`, endpoint
   BARU) — void mengembalikan stock (movement_type `return_in`) DAN mencatat
   audit log dalam satu transaction. Alasan void WAJIB diisi, tidak opsional.

Baca log via `GET /api/v1/audit-logs?entity_type=...` — **HANYA owner/admin**
(bukan supervisor) yang boleh akses, karena supervisor bisa jadi subjek
investigasi itu sendiri.

## Public API Sync — Logic Bisnis Diselesaikan (fitur #5)

`sync_transactions` dan `get_stock_sync` (sebelumnya stub `not_implemented`)
sekarang berfungsi penuh:

- **Logic transaksi diekstrak** ke `possible-api/src/transaction_service.rs`
  (`process_single_transaction`) — dipakai ULANG oleh endpoint internal
  (`routes/transactions.rs::create_transaction`, JWT) DAN Public API
  (`routes/public.rs::sync_transactions`, API key), supaya kedua jalur punya
  perilaku identik (idempotency, validasi stock, kalkulasi pajak server-side).
- **Batch sequential, bukan paralel** — tiap item dalam `transactions.sync`
  diproses satu per satu (DB transaction sendiri per item), supaya 1 item
  gagal tidak mempengaruhi item lain, dan menghindari row-lock contention
  kalau beberapa item dalam batch yang sama menyentuh stock produk yang sama.
- **`get_stock_sync`** delta-based dari `stock_movements`, LIMIT 1000/request —
  **KETERBATASAN DISADARI**: kalau ada >1000 movement baru sejak polling
  terakhir, partner butuh beberapa kali polling tambahan untuk catch up
  (tidak ada data yang hilang permanen, lihat komentar di `repo/stock_sync.rs`).

**KETERBATASAN DISADARI PENTING**: transaksi dari Public API dicatat dengan
`cashier_id` = user **owner** perusahaan (representatif), karena kolom
`transactions.cashier_id` adalah `NOT NULL` dan Public API tidak punya
identitas user individual (hanya API key atas nama perusahaan). Ini kurang
presisi dibanding transaksi dari kasir sungguhan — migrasi skema (cashier_id
jadi nullable) diperlukan jika butuh presisi lebih, belum dilakukan di sini.

## Shift Kasir (Cash Drawer Reconciliation) — Diselesaikan

Tabel `cashier_shifts` (ada sejak Fase 0) sekarang punya endpoint & UI penuh:

- **Buka shift** (`POST /api/v1/cashier-shifts`) — input modal awal kas,
  DITOLAK jika kasir sudah punya shift 'open' lain (cegah ambiguitas reconciliation).
- **Preview** (`GET /.../:id/preview`) — lihat perkiraan uang tunai saat ini
  TANPA menutup shift, berguna sebelum kasir menghitung uang fisik di laci.
- **Tutup shift** (`POST /.../:id/close`) — input hasil hitung fisik, sistem
  hitung `expected_cash` (modal + penjualan tunai sejak shift dibuka) DI DALAM
  DB transaction dengan row lock (cegah double-close), simpan `cash_difference`.
- **Audit log otomatis** untuk selisih kas > Rp 10.000 — memakai pola yang
  sama dengan price_change/stock_adjustment/void_transaction.

**Migration tambahan**: `0014_cashier_shifts_rls.sql` — tabel ini SEBELUMNYA
tidak punya `company_id`/RLS (terlewat dari migration RLS awal di 0006),
baru ditambahkan sekarang.

UI kasir: halaman baru `/shift` di `possible-web` (link dari halaman kasir
utama) — form buka/tutup shift dengan tampilan selisih kas yang jelas.

## UI Audit Log Admin — Diselesaikan

Halaman `/audit-logs` di `possible-admin` — tabel read-only semua mutasi
sensitif (price_change, stock_adjustment, void_transaction,
cashier_shift_discrepancy), dengan filter by entity_type lewat navigasi link
(bukan dropdown reaktif — cukup untuk kebutuhan read-only ini).

**Perubahan struktural**: `AuditLogDto` dipindah dari `possible-api` ke
`possible-shared` (sebelumnya didefinisikan lokal, hanya bisa dipakai di
satu crate) — supaya bisa dipakai bersama oleh `possible-api` (sumber data)
dan `possible-admin` (konsumen UI), konsisten dengan pola semua DTO lain di
codebase ini. `possible-shared` juga baru ditambahkan dependency `serde_json`
untuk field `old_value`/`new_value` (tipe `serde_json::Value`).

## Laporan Shift Admin — Diselesaikan

Halaman `/shift-report` di `possible-admin` — dropdown pilih outlet (reaktif,
pola sama seperti stock_transfer.rs) lalu tabel SEMUA riwayat shift kasir di
outlet itu (bukan cuma yang selisihnya signifikan seperti di Audit Log).

**Perubahan backend**:
- `possible-db::repo::cashier_shifts::list_shifts_with_cashier_name` (baru) —
  versi `list_shifts_for_outlet` dengan JOIN ke `users.full_name`, supaya UI
  tidak menampilkan UUID kasir mentah. Fungsi lama tetap dipertahankan untuk
  caller yang hanya butuh data shift murni.
- Endpoint baru `GET /api/v1/cashier-shifts?outlet_id=...&limit=...` —
  dibatasi `can_manage_master_data()` (owner/admin/supervisor), beda dari
  `/current` yang untuk kasir lihat shift sendiri.

## Dashboard Admin — Dihubungkan ke Data Nyata

4 kartu metrik (`Omzet Hari Ini`, `Transaksi Hari Ini`, `Stock Menipis`,
`PPN Terkumpul Bulan Ini`) di `/` (possible-admin) sekarang menarik data
nyata, bukan placeholder statis lagi.

- **Agregasi real-time**, bukan dari `tax_periods` — tabel itu perlu
  di-generate manual (lihat tax_reports.rs), sedangkan dashboard harus
  selalu tampilkan angka terkini tanpa user generate laporan dulu.
- `possible-db::repo::dashboard::get_dashboard_summary` (baru) — 3 query:
  omzet+jumlah transaksi hari ini (`status != 'void'`), hitung stock_levels
  dengan `quantity <= min_stock_alert` lintas semua outlet perusahaan (JOIN
  ke `outlets` karena `stock_levels` tidak punya `company_id` langsung), dan
  SUM(tax_total) bulan ini.
- **Keterbatasan dicatat (konsisten dengan invoice counter)**: rentang
  "hari ini"/"bulan ini" dihitung dari UTC, BELUM per-timezone outlet —
  untuk outlet WIB, pergantian hari versi UTC meleset ±7 jam dari tengah
  malam WIB sebenarnya.
- **Keterbatasan lain**: `ppn_collected_this_month` sebenarnya SUM(tax_total)
  mentah dari transaksi — untuk perusahaan skema umum (PT pasca PP 20/2026),
  ini BUKAN murni PPN (tax_total bisa representasi pajak lain tergantung
  tax_type). Estimasi kasar untuk visibilitas dashboard saja.

## Detail Item Stock Transfer — Diselesaikan (TODO lama)

Tabel "Daftar Transfer" di `/stock-transfer` sekarang punya tombol "Lihat
Item" per baris — klik untuk expand baris di bawahnya menampilkan daftar
produk+jumlah dalam transfer itu (server function `get_transfer_items` yang
sudah ada sejak awal, tapi belum pernah dipanggil dari UI).

**Desain**: satu resource `transfer_items` dipakai BERSAMA oleh semua baris
(bergantung pada `expanded_transfer_id`), bukan satu resource per baris —
aman HANYA karena cuma satu baris yang bisa di-expand bersamaan
(`expanded_transfer_id` adalah `String` tunggal, bukan Set/Vec). Dicatat
jelas di komentar kode: kalau nanti mau dukung multi-expand, resource ini
wajib diubah jadi keyed per-transfer-id, bukan dipakai apa adanya.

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
