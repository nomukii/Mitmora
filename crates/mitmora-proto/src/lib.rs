//! Protocol codecs for Mitmora (layer L1).
//!
//! Sans-IO parsers and serializers: bytes in, events and bytes out. Never owns a socket.
//! Modules: [`http1`], [`encoding`]; planned: `http2` (h2 adapters), `websocket`, `dns`.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod encoding;
mod error;
pub mod http1;

pub use error::Error;
