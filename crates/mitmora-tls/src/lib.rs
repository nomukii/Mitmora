//! TLS building blocks for Mitmora (layer L1).
//!
//! mitmproxy-compatible certificate authority, per-host certificate issuing with caching,
//! ClientHello peeking and rustls configuration. Interception policy lives in the engine.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
