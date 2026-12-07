//! Local HTTP/WebSocket API for Mitmora (layer L5).
//!
//! Serves `/api/v1` and the embedded web UI on loopback only, guarded by an access token and
//! `Host`/`Origin` checks.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
