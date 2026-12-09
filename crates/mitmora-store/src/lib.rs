//! Flow storage for Mitmora (layer L2).
//!
//! An in-memory store of flow snapshots (`Arc<Flow>`) in creation order, with capacity-based
//! eviction of the oldest flows (NFR-PERF-006) and a broadcast of change events to subscribers
//! (user interface, MCP). Spilling large bodies to disk follows with streaming in M3.
//! Design: ADR-0006. Plays the role of mitmproxy `addons/view.py`.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod store;

pub use store::{FlowStore, StoreEvent, StoreLimits};
