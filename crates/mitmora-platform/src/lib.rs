//! Operating system integration for Mitmora (layer L2).
//!
//! System proxy settings, certificate trust store, LAN address discovery, elevation and
//! single-instance handling, all exposed as traits with Windows and `Unsupported`
//! implementations. Depends on no other Mitmora crate.
//!
//! Unsafe code is permitted here only inside small, documented modules with `// SAFETY:`
//! comments (see `CLAUDE.md`).
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![warn(missing_docs)]
