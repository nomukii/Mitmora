//! Shared data model for Mitmora (layer L0).
//!
//! Flows, requests, responses, order- and case-preserving headers, bodies and connection
//! metadata. This crate performs no IO and does not depend on tokio.
//!
//! Behaviour ported from mitmproxy `flow.py`, `http.py`, `connection.py` (v12.2.x, MIT).
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
