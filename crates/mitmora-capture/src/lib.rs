//! Packet sources for Mitmora (layer L2).
//!
//! The only crate allowed to depend on mitmproxy_rs. Adapts its WireGuard and local process
//! capture sources into plain async streams with Mitmora-owned types.
//!
//! Unsafe code is permitted here only inside small, documented modules with `// SAFETY:`
//! comments (see `CLAUDE.md`).
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![warn(missing_docs)]
