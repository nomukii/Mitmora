//! The Mitmora proxy engine (layer L2).
//!
//! Proxy modes, per-connection layers (mode, TLS, next-layer, HTTP/1, HTTP/2, WebSocket, TCP),
//! the `Addon` hook trait, options and interception control. Knows nothing about storage,
//! user interfaces or the operating system.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
