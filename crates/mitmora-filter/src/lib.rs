//! mitmproxy flow filter expressions for Mitmora (layer L1).
//!
//! Parses expressions such as `~d example.com & !~c 200` into an AST and matches flows.
//! Syntax errors carry their position.
//!
//! Behaviour ported from mitmproxy `flowfilter.py` (v12.2.x, MIT).
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
