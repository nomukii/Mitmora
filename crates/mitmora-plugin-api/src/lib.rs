//! Plugin API data types for Mitmora (layer L1).
//!
//! The `plugin.json` descriptor, extension points and extensions, actions and action groups,
//! permissions, compatibility ranges, declarative UI component schema, theme tokens and keymaps,
//! plus descriptor parsing and validation. Pure data, no IO (ADR-0010).
//!
//! The model follows the IntelliJ Platform plugin system: the core defines extension points and
//! nearly every feature, built-in or third-party, is an extension.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
