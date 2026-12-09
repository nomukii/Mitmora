//! Plugin host for Mitmora (layer L3).
//!
//! Registry of built-in (Rust), resource and script (JavaScript) plugins, dependency resolution,
//! extension point registry, message bus, `match`-filtered flow hook dispatch wrapped as a
//! `mitmora-proxy` addon, the sandboxed QuickJS runtime and `.mitmora-plugin` package handling
//! (ADR-0010).
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
