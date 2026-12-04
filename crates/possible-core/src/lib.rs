//! Domain models & business logic murni — tidak tergantung pada framework
//! (tidak ada sqlx, axum, atau leptos di sini). Mudah di-unit-test.

pub mod domain;
pub mod errors;
pub mod pricing;
pub mod receipt;

pub use domain::*;
pub use errors::*;
pub use receipt::*;
