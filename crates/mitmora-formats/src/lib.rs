//! File formats for Mitmora (layer L1).
//!
//! mitmproxy flow files (tnetstring), HAR 1.2, and exports such as cURL and raw HTTP.
//! Pure data transformation; callers do the file IO.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
