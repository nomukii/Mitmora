//! TLS building blocks for Mitmora (layer L1).
//!
//! mitmproxy-compatible certificate authority, per-host certificate issuing with caching,
//! ClientHello parsing and rustls configuration. Interception policy lives in the engine;
//! nothing here touches the network or the file system.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod authority;
mod cert_store;
mod client_hello;
mod error;

pub use authority::{AltName, CertificateAuthority, LeafSpec};
pub use cert_store::CertStore;
pub use client_hello::{
    ClientHello, InvalidClientHello, parse_client_hello, starts_like_tls_record,
};
pub use error::Error;
