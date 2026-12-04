//! Data Transfer Objects (DTO) untuk request/response API.
//! Struct di sini dipakai langsung oleh frontend Leptos (via WASM) dan backend Axum,
//! supaya validasi tipe konsisten di kedua sisi.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::enums::{LegalEntityType, PaymentMethod, TransactionChannel, TransactionStatus, UserRole};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub user: UserDto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserDto {
    pub id: Uuid,
    pub company_id: Uuid,
    pub outlet_id: Option<Uuid>,
    pub full_name: String,
    pub email: String,
    pub role: UserRole,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductDto {
    pub id: Uuid,
    pub category_id: Option<Uuid>,
    pub sku: String,
    pub barcode: Option<String>,
    pub name: String,
    pub unit: String,
    pub sell_price: Decimal,
    pub tax_inclusive: bool,
    pub track_stock: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTransactionRequest {
    /// Dibuat di client saat transaksi terjadi (termasuk saat offline) — kunci idempotency sync.
    pub client_generated_id: Uuid,
    pub outlet_id: Uuid,
    pub customer_id: Option<Uuid>,
    pub channel: TransactionChannel,
    pub items: Vec<CreateTransactionItemDto>,
    pub payments: Vec<CreateTransactionPaymentDto>,
    pub created_at_client: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTransactionItemDto {
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub quantity: Decimal,
    pub unit_price: Decimal,
    pub discount_amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTransactionPaymentDto {
    pub payment_method: PaymentMethod,
    pub amount: Decimal,
    pub reference_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionDto {
    pub id: Uuid,
    pub invoice_number: String,
    pub status: TransactionStatus,
    pub subtotal: Decimal,
    pub discount_total: Decimal,
    pub tax_total: Decimal,
    pub grand_total: Decimal,
    pub created_at_client: DateTime<Utc>,
}

/// Response generik untuk error API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
}

// --- Onboarding ---

/// Step 1: Info dasar perusahaan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnboardingBasicInfoRequest {
    pub company_name: String,
    pub address: Option<String>,
    pub phone: Option<String>,
    /// Email + password untuk akun owner pertama — dibuat bersamaan di step ini
    /// supaya company tidak pernah ada tanpa owner (hindari state "orphan company").
    pub owner_email: String,
    pub owner_full_name: String,
    pub owner_password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnboardingBasicInfoResponse {
    pub company_id: Uuid,
    pub owner_user_id: Uuid,
}

/// Step 2: Bentuk badan usaha & profil pajak.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnboardingTaxProfileRequest {
    pub company_id: Uuid,
    pub legal_entity_type: LegalEntityType,
    /// Wajib untuk PT/CV/Firma/BUMDes/Koperasi — opsional untuk individu.
    pub registered_at: Option<chrono::NaiveDate>,
    pub npwp: Option<String>,
    pub is_pkp: bool,
}

/// Hasil kalkulasi otomatis eligibility PPh Final — ditampilkan ke user untuk
/// dikonfirmasi sebelum disimpan sebagai snapshot permanen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxEligibilityPreview {
    pub eligibility: String, // "eligible_unlimited" | "eligible_until_year" | "not_eligible"
    pub eligible_until_year: Option<i32>,
    pub reason: Option<String>,
    pub recommended_tax_type: String, // "umkm_final" | "general_profit_based" | "ppn_pkp"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnboardingConfirmTaxProfileRequest {
    pub company_id: Uuid,
}

/// Step 4: Setup outlet pertama.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnboardingOutletRequest {
    pub company_id: Uuid,
    pub outlet_name: String,
    pub address: Option<String>,
}

// --- Public API ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncTransactionsRequest {
    pub transactions: Vec<CreateTransactionRequest>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncItemStatus {
    Created,
    Duplicate,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncTransactionResult {
    pub client_generated_id: Uuid,
    pub status: SyncItemStatus,
    pub transaction_id: Option<Uuid>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncTransactionsResponse {
    pub results: Vec<SyncTransactionResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockMovementDto {
    pub product_id: Uuid,
    pub outlet_id: Uuid,
    pub movement_type: String,
    pub quantity: Decimal,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockSyncResponse {
    pub movements: Vec<StockMovementDto>,
    pub next_cursor: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookRegistrationRequest {
    pub url: String,
    pub event_types: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookDto {
    pub id: Uuid,
    pub url: String,
    pub event_types: Vec<String>,
    pub is_active: bool,
}

// --- Master Data: Kategori & Produk (Fase 1) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryDto {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateCategoryRequest {
    pub name: String,
    pub parent_id: Option<Uuid>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCategoryRequest {
    pub name: String,
    pub parent_id: Option<Uuid>,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateProductRequest {
    pub category_id: Option<Uuid>,
    pub sku: String,
    pub barcode: Option<String>,
    pub name: String,
    pub unit: String,
    pub cost_price: Decimal,
    pub sell_price: Decimal,
    pub tax_inclusive: bool,
    pub track_stock: bool,
}

// --- Stock Input (Fase 1 — fitur #3) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockLevelDto {
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub product_name: String,
    pub quantity: Decimal,
    pub min_stock_alert: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockAdjustmentRequest {
    pub outlet_id: Uuid,
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    /// Boleh negatif (mengurangi, misal barang rusak) atau positif (menambah, misal ketemu lebih saat opname).
    pub quantity_delta: Decimal,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurchaseOrderItemRequest {
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub quantity: Decimal,
    pub unit_cost: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatePurchaseOrderRequest {
    pub outlet_id: Uuid,
    pub supplier_name: Option<String>,
    pub items: Vec<PurchaseOrderItemRequest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurchaseOrderDto {
    pub id: Uuid,
    pub outlet_id: Uuid,
    pub supplier_name: Option<String>,
    pub status: String,
    pub total_cost: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockTransferItemRequest {
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub quantity: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateStockTransferRequest {
    pub from_outlet_id: Uuid,
    pub to_outlet_id: Uuid,
    pub items: Vec<StockTransferItemRequest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockTransferDto {
    pub id: Uuid,
    pub from_outlet_id: Uuid,
    pub to_outlet_id: Uuid,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockTransferListItemDto {
    pub id: Uuid,
    pub from_outlet_name: String,
    pub to_outlet_name: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockTransferItemDto {
    pub product_name: String,
    pub quantity: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionHistoryItemDto {
    pub id: Uuid,
    pub invoice_number: String,
    pub status: TransactionStatus,
    pub grand_total: Decimal,
    pub channel: TransactionChannel,
    pub created_at_client: DateTime<Utc>,
    /// true jika transaksi ini tersinkron dalam 24 jam terakhir — dipakai
    /// frontend untuk highlight "baru sync dari offline, cetak ulang struk resmi?".
    pub recently_synced: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoidTransactionRequest {
    pub reason: String,
}

// --- Shift Kasir (Cash Drawer) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CashierShiftDto {
    pub id: Uuid,
    pub outlet_id: Uuid,
    pub cashier_id: Uuid,
    pub opening_cash: Decimal,
    pub closing_cash: Option<Decimal>,
    pub expected_cash: Option<Decimal>,
    pub cash_difference: Option<Decimal>,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardSummaryDto {
    pub today_revenue: Decimal,
    pub today_transaction_count: i64,
    pub low_stock_count: i64,
    pub ppn_collected_this_month: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenShiftRequest {
    pub outlet_id: Uuid,
    pub opening_cash: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloseShiftRequest {
    pub closing_cash: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpectedCashPreviewDto {
    pub opening_cash: Decimal,
    pub cash_sales_so_far: Decimal,
    pub expected_cash: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CashierShiftReportItemDto {
    pub id: Uuid,
    pub outlet_id: Uuid,
    pub cashier_name: String,
    pub opening_cash: Decimal,
    pub closing_cash: Option<Decimal>,
    pub expected_cash: Option<Decimal>,
    pub cash_difference: Option<Decimal>,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub status: String,
}

// --- Audit Log (dipakai bersama possible-api dan possible-admin) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogDto {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub old_value: Option<serde_json::Value>,
    pub new_value: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
}

// --- Struk (Fase 2/3 — fitur #8) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReceiptLineDto {
    pub product_name: String,
    pub quantity: Decimal,
    pub unit_price: Decimal,
    pub discount_amount: Decimal,
    pub line_total: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReceiptPaymentDto {
    pub method_label: String,
    pub amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReceiptDto {
    pub invoice_number: String,
    pub company_name: String,
    pub outlet_name: String,
    pub outlet_address: Option<String>,
    pub cashier_name: String,
    pub transaction_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub lines: Vec<ReceiptLineDto>,
    pub subtotal: Decimal,
    pub discount_total: Decimal,
    pub tax_total: Decimal,
    pub grand_total: Decimal,
    pub payments: Vec<ReceiptPaymentDto>,
    pub change_amount: Option<Decimal>,
    pub footer_note: Option<String>,
}

// --- Laporan Pajak Harian/Bulanan (Fase 5 — fitur #6) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxPeriodDto {
    pub id: Uuid,
    pub period_type: String, // "daily" | "monthly"
    pub period_start: chrono::NaiveDate,
    pub period_end: chrono::NaiveDate,
    pub gross_revenue: Decimal,
    pub ppn_collected: Decimal,
    pub pph_final_amount: Decimal,
    pub status: String, // "open" | "locked" | "reported"
    pub gross_profit: Option<Decimal>,
    pub corporate_tax_amount: Option<Decimal>,
    pub article_31e_applied: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerateTaxReportRequest {
    pub period_type: String, // "daily" | "monthly"
    pub period_start: chrono::NaiveDate,
    /// Untuk "daily": sama dengan period_start. Untuk "monthly": akhir bulan.
    /// Diminta eksplisit (bukan dihitung otomatis) supaya caller punya kontrol
    /// jelas, terutama untuk bulan dengan jumlah hari berbeda.
    pub period_end: chrono::NaiveDate,
}

// --- Payment Gateway / EDC (Fase 3 — fitur #9) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateChargeApiRequest {
    pub outlet_id: Uuid,
    pub method: String, // "qris" | "virtual_account" | "edc"
    pub amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChargeDto {
    pub id: Uuid,
    pub gateway_charge_id: String,
    pub charge_method: String,
    pub amount: Decimal,
    pub status: String,
    pub payment_instruction: Option<String>,
}

// --- QRIS Statis per Outlet (upload manual) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutletQrisAssetDto {
    pub id: Uuid,
    pub outlet_id: Uuid,
    /// URL relatif untuk ambil gambar — lihat GET /api/v1/outlets/:outlet_id/qris-image
    pub image_url: String,
    pub original_filename: String,
}

// --- Outlet (list sederhana, dipakai untuk dropdown di UI admin) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutletDto {
    pub id: Uuid,
    pub name: String,
    pub address: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    /// Default `true`: GET /outlets (tanpa include_inactive) hanya berisi outlet aktif.
    #[serde(default = "default_true")]
    pub is_active: bool,
}

fn default_true() -> bool {
    true
}

/// POST /api/v1/outlets — master data outlet (owner/admin/supervisor).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateOutletRequest {
    pub name: String,
    pub address: Option<String>,
    pub phone: Option<String>,
}

/// PUT /api/v1/outlets/:id — ubah data outlet. Nonaktifkan outlet lewat
/// `is_active = false` (soft delete): outlet dirujuk transaksi, stock dan
/// user, jadi tidak pernah dihapus permanen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateOutletRequest {
    pub name: String,
    pub address: Option<String>,
    pub phone: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProductRequest {
    pub category_id: Option<Uuid>,
    pub name: String,
    pub barcode: Option<String>,
    pub unit: String,
    pub cost_price: Decimal,
    pub sell_price: Decimal,
    pub tax_inclusive: bool,
    pub track_stock: bool,
}
