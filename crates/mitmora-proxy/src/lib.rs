//! The Mitmora proxy engine (layer L2).
//!
//! Proxy modes, per-connection layers (mode, TLS, next-layer, HTTP/1, HTTP/2, WebSocket, TCP),
//! the [`Addon`] hook trait, options and interception control. Knows nothing about storage,
//! user interfaces or the operating system.
//!
//! M1 scope: regular-mode plain HTTP/1 proxying with keep-alive and upstream connection reuse.
//! Each client connection runs in its own tokio task; protocol parsing is delegated to the
//! sans-IO codecs in `mitmora-proto`.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod clock;
mod error;
mod hooks;
mod http1;
mod options;
mod server;

pub use error::Error;
pub use hooks::{Addon, AddonChain};
pub use options::{Options, parse_size};
pub use server::{Proxy, RunningProxy};
