//! Query layer (repository pattern) — satu modul per domain entity.
//! Semua query WAJIB lewat sini (jangan raw sqlx query di layer API), supaya
//! mudah di-test dan konsisten.

pub mod audit_logs;
pub mod cashier_shifts;
pub mod api_keys;
pub mod categories;
pub mod dashboard;
pub mod invoice;
pub mod products;
pub mod purchase_orders;
pub mod outlets;
pub mod payment_charges;
pub mod receipt;
pub mod stock;
pub mod qris_assets;
pub mod stock_adjustments;
pub mod stock_transfers;
pub mod stock_sync;
pub mod tax_reports;
pub mod tenant;
pub mod transaction_items;
pub mod transactions;
pub mod users;

pub use audit_logs::*;
pub use cashier_shifts::*;
pub use api_keys::*;
pub use categories::*;
pub use dashboard::*;
pub use invoice::*;
pub use products::*;
pub use purchase_orders::*;
pub use outlets::*;
pub use payment_charges::*;
pub use receipt::*;
pub use stock::*;
pub use qris_assets::*;
pub use stock_adjustments::*;
pub use stock_transfers::*;
pub use stock_sync::*;
pub use tax_reports::*;
pub use tenant::*;
pub use transaction_items::*;
pub use transactions::*;
pub use users::*;
