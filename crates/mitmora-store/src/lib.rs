//! Flow storage for Mitmora (layer L2).
//!
//! Keeps flow snapshots with secondary indexes, capacity-based eviction, spills large bodies
//! to disk and broadcasts change events to subscribers.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
