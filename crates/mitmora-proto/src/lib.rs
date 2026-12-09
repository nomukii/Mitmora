//! Protocol codecs for Mitmora (layer L1).
//!
//! Sans-IO parsers and serializers: bytes in, events and bytes out. Never owns a socket.
//! Modules: [`http1`], [`encoding`], [`websocket`]; planned: `http2` (h2 adapters), `dns`.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod encoding;
mod error;
pub mod http1;
pub mod websocket;

pub use error::Error;
