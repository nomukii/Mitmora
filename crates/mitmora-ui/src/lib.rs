//! Native user interface for Mitmora (layer L5).
//!
//! Flow list, details, filters, interception editing, rules and settings, drawn with egui.
//! Talks to the backend only through the `mitmora-runtime` service traits, in process; there is
//! no web UI and no local REST API (ADR-0009). UI state lives in plain view-model types that can
//! be unit-tested without a window.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
