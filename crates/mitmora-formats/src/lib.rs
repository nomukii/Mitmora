//! File formats and code exporters for Mitmora (layer L1).
//!
//! Pure data transformations without file IO: "Copy as …" request/response exporters (cURL,
//! raw HTTP, JS `fetch`, Python `requests`) live here now (M5, FR-VIEW-010); mitmproxy
//! tnetstring flow files and HAR 1.2 arrive in M9.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod export;

pub use export::{ExportFormat, export};

/// Errors produced by format encoders and decoders.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A flow could not be exported in the requested format.
    #[error("{0}")]
    Export(String),
}
