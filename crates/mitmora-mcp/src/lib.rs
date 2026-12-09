//! MCP server for Mitmora (layer L5).
//!
//! The external interface of Mitmora for AI agents: flow tools compatible with mitmproxy-MCP
//! over Streamable HTTP on loopback, guarded by an access token and `Host`/`Origin` checks,
//! with a read-only mode and a deny list of high-risk options (ADR-0009).
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
