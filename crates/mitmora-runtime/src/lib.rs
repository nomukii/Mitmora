//! Runtime assembly and service layer for Mitmora (layer L4).
//!
//! Builds options, CA, store, addons, proxy and capture from configuration and exposes the
//! service traits used by the native UI, the MCP server and the CLI.
//!
//! Current scope: assembles the certificate authority, the proxy engine, the bundled plugins
//! (the rule engine, ADR-0010), the flow store (fed by a recorder addon, ADR-0006) and the
//! optional console dump. Service traits arrive with M5.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod ca;
mod intercept;
mod plugins;
mod recorder;
mod replay;

use std::future::Future;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

pub use mitmora_addons::rules::Error as RuleError;
pub use mitmora_addons::{DumpOptions, RuleOptions, Rules};
pub use mitmora_plugins::{BuiltinPlugin, FlowHookHandler};

pub use crate::intercept::Interception;
pub use crate::replay::ReplayError;
use crate::replay::Replayer;
use mitmora_addons::Intercept;
use mitmora_filter::Filter;
use mitmora_model::{FlowId, HttpFlow};
use mitmora_proxy::{Addon, AddonChain, Proxy, TlsSettings};
pub use mitmora_proxy::{Options, RunningProxy};
pub use mitmora_store::{FlowStore, StoreEvent, StoreLimits};
use mitmora_tls::CertStore;

pub use crate::ca::CaSource;
use crate::recorder::StoreRecorder;

/// An error building or starting the runtime.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The proxy engine rejected its configuration or could not start.
    #[error(transparent)]
    Proxy(#[from] mitmora_proxy::Error),
    /// Generating the certificate authority failed.
    #[error(transparent)]
    Tls(#[from] mitmora_tls::Error),
    /// A rule option is invalid.
    #[error(transparent)]
    Rules(#[from] RuleError),
    /// The intercept filter is invalid.
    #[error("invalid intercept filter: {0}")]
    Intercept(#[from] mitmora_filter::ParseError),
    /// A CA file could not be read or written.
    #[error("cannot access {}: {source}", path.display())]
    CaFile {
        /// The file or directory.
        path: PathBuf,
        /// Underlying error.
        source: std::io::Error,
    },
    /// A CA file exists but does not hold a usable key and certificate.
    #[error("invalid certificate authority in {}: {source}", path.display())]
    InvalidCa {
        /// The file.
        path: PathBuf,
        /// What is wrong with it.
        source: mitmora_tls::Error,
    },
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
#[derive(Default)]
pub struct RuntimeConfig {
    /// Proxy options.
    pub options: Options,
    /// Rewrite rules (map local, map remote, …).
    pub rules: RuleOptions,
    /// The filter of flows to intercept (mitmproxy `intercept`); `None` intercepts nothing.
    pub intercept: Option<String>,
    /// Bundled plugins the application adds to Mitmora's own.
    pub plugins: Vec<Arc<dyn BuiltinPlugin>>,
    /// Where the certificate authority for TLS interception comes from.
    pub ca: CaSource,
    /// Flow store capacity.
    pub store_limits: StoreLimits,
    /// Console output; `None` disables it.
    pub console: Option<ConsoleConfig>,
}

impl std::fmt::Debug for RuntimeConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeConfig")
            .field("options", &self.options)
            .field("rules", &self.rules)
            .field("intercept", &self.intercept)
            .field("plugins", &self.plugins.len())
            .field("ca", &self.ca)
            .field("store_limits", &self.store_limits)
            .field("console", &self.console)
            .finish()
    }
}

/// The assembled application backend.
#[derive(Debug)]
pub struct Runtime {
    proxy: Proxy,
    store: Arc<FlowStore>,
    interception: Interception,
    replayer: Replayer,
}

impl Runtime {
    /// Builds the engine, store, bundled plugins and built-in addons. Loads (or creates) the CA
    /// and reads the operating system's root certificates.
    pub fn build(config: RuntimeConfig) -> Result<Self, Error> {
        let rules = Rules::new(&config.rules)?;
        let intercept_filter = config.intercept.as_deref().map(Filter::parse).transpose()?;
        let intercept = Arc::new(Intercept::new(intercept_filter));
        let tls = TlsSettings {
            certificates: Arc::new(CertStore::new(config.ca.load()?)),
            trusted_roots: mitmora_tls::trusted_roots(),
        };
        let store = Arc::new(FlowStore::new(config.store_limits));
        // Plugins change flows before the console and the store see them.
        let mut addons: Vec<Arc<dyn Addon>> =
            vec![plugins::host(rules, Arc::clone(&intercept), config.plugins).flow_hooks()];
        if let Some(console) = config.console {
            addons.push(Arc::new(mitmora_addons::ConsoleDump::new(
                console.options,
                console.output,
            )));
        }
        addons.push(Arc::new(StoreRecorder::new(Arc::clone(&store))));
        let proxy = Proxy::new(config.options, AddonChain::new(addons), tls)?;
        let control = proxy.flow_control().clone();
        let interception = Interception::new(intercept, control, Arc::clone(&store));
        let replayer = Replayer::new(proxy.clone(), Arc::clone(&store));
        Ok(Self {
            proxy,
            store,
            interception,
            replayer,
        })
    }

    /// Interception: the filter, and the flows held by it.
    pub fn interception(&self) -> &Interception {
        &self.interception
    }

    /// Replays a stored HTTP flow (FR-ACT-002): checks it and marks it as replaying now; the
    /// returned future sends the request and yields the flow as it ended. Replays take turns,
    /// in the order their futures start; the store follows each one through the hooks.
    pub fn replay(
        &self,
        id: FlowId,
    ) -> Result<impl Future<Output = HttpFlow> + Send + 'static, ReplayError> {
        self.replayer.replay(id)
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
