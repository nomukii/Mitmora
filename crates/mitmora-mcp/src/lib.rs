//! MCP server for Mitmora (layer L5).
//!
//! Exposes flow tools compatible with mitmproxy-MCP to AI clients over Streamable HTTP,
//! with a read-only mode and a deny list of high-risk options.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
