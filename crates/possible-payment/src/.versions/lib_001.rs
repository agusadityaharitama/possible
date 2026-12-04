//! Abstraksi payment gateway — tidak terkunci ke satu provider. Implementasi
//! pertama: Xendit (lihat `xendit` module). Menambah provider lain (Midtrans,
//! dll) di kemudian hari berarti implement trait `PaymentGateway` yang sama,
//! TANPA mengubah kode caller di possible-api.

pub mod error;
pub mod gateway;
pub mod xendit;

pub use error::*;
pub use gateway::*;
