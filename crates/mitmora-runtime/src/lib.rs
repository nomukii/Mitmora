//! Runtime assembly and service layer for Mitmora (layer L4).
//!
//! Builds options, CA, store, addons, proxy and capture from configuration and exposes the
//! service traits used by the API, MCP server and desktop shell.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
