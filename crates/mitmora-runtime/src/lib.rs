//! Runtime assembly and service layer for Mitmora (layer L4).
//!
//! Builds options, CA, store, addons, proxy and capture from configuration and exposes the
//! service traits used by the native UI, the MCP server and the CLI.
//!
//! M1 scope: assembles the proxy engine, the flow store (fed by a recorder addon, ADR-0006)
//! and the optional console dump. Service traits arrive with M5.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod recorder;

use std::io::Write;
use std::sync::Arc;

pub use mitmora_addons::DumpOptions;
use mitmora_proxy::{Addon, AddonChain, Proxy};
pub use mitmora_proxy::{Options, RunningProxy};
pub use mitmora_store::{FlowStore, StoreEvent, StoreLimits};

use crate::recorder::StoreRecorder;

/// An error building or starting the runtime.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The proxy engine rejected its configuration or could not start.
    #[error(transparent)]
    Proxy(#[from] mitmora_proxy::Error),
}

/// Where and how to print flows on the console (mitmdump-style output).
pub struct ConsoleConfig {
    /// Formatting options.
    pub options: DumpOptions,
    /// Destination, usually standard output.
    pub output: Box<dyn Write + Send>,
}

impl std::fmt::Debug for ConsoleConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConsoleConfig")
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

/// Everything needed to build a [`Runtime`].
#[derive(Debug, Default)]
pub struct RuntimeConfig {
    /// Proxy options.
    pub options: Options,
    /// Flow store capacity.
    pub store_limits: StoreLimits,
    /// Console output; `None` disables it.
    pub console: Option<ConsoleConfig>,
}

/// The assembled application backend.
#[derive(Debug)]
pub struct Runtime {
    proxy: Proxy,
    store: Arc<FlowStore>,
}

impl Runtime {
    /// Builds the engine, store and built-in addons.
    pub fn build(config: RuntimeConfig) -> Result<Self, Error> {
        let store = Arc::new(FlowStore::new(config.store_limits));
        let mut addons: Vec<Arc<dyn Addon>> = Vec::new();
        if let Some(console) = config.console {
            addons.push(Arc::new(mitmora_addons::ConsoleDump::new(
                console.options,
                console.output,
            )));
        }
        addons.push(Arc::new(StoreRecorder::new(Arc::clone(&store))));
        let proxy = Proxy::new(config.options, AddonChain::new(addons))?;
        Ok(Self { proxy, store })
    }

    /// The flow store.
    pub fn store(&self) -> &Arc<FlowStore> {
        &self.store
    }

    /// The proxy options in effect.
    pub fn options(&self) -> &Options {
        self.proxy.options()
    }

    /// Starts the proxy server.
    pub async fn start(&self) -> Result<RunningProxy, Error> {
        Ok(self.proxy.start().await?)
    }
}
