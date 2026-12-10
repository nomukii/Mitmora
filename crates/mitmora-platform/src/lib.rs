//! Operating system integration for Mitmora (layer L2).
//!
//! System proxy settings, certificate trust store, LAN address discovery, elevation,
//! single-instance handling and system font discovery, all exposed as traits with OS and
//! `Unsupported` implementations. Depends on no other Mitmora crate.
//!
//! Unsafe code is permitted here only inside small, documented modules with `// SAFETY:`
//! comments (see `CLAUDE.md`).
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![warn(missing_docs)]

pub mod fonts;

pub use fonts::{FontDiscovery, SystemFonts};
