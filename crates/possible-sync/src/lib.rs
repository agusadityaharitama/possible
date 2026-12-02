//! Logic offline-first sync & conflict resolution.
//! Dipakai bersama oleh client (possible-web, lewat WASM) dan server (possible-api)
//! supaya aturan resolusi konflik konsisten di kedua sisi.

pub mod conflict;
pub mod queue;

pub use conflict::*;
pub use queue::*;
