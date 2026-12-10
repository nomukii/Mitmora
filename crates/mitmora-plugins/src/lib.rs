//! Plugin host for Mitmora (layer L3).
//!
//! Registry of built-in (Rust), resource and script (JavaScript) plugins, dependency resolution,
//! extension point registry, message bus, `match`-filtered flow hook dispatch wrapped as a
//! `mitmora-proxy` addon, the sandboxed QuickJS runtime and `.mitmora-plugin` package handling
//! (ADR-0010).
//!
//! Built so far: bundled plugins ([`BuiltinPlugin`]) loaded by a [`PluginHost`] in dependency
//! order, with every plugin that cannot load explained ([`LoadFailure`]); the extension point
//! registry ([`PluginHost::extensions`]); and [`FlowHookAddon`], which runs `mitmora.flowHook`
//! extensions for the flows their `match` selects. The message bus, resource and script
//! plugins and packages arrive with the milestones that use them (M5, M6).
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod builtin;
mod bus;
mod dispatch;
mod host;
mod resolve;

pub use builtin::{AddonHandler, BuiltinPlugin, EncodingDecoder, FlowHookHandler};
pub use bus::{BusEvent, MessageBus};
pub use dispatch::FlowHookAddon;
pub use host::{LoadedRule, Plugin, PluginHost, PluginHostBuilder, Rejected};
pub use resolve::{LoadFailure, PluginStatus};
