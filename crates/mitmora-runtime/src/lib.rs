//! Runtime assembly and service layer for Mitmora (layer L4).
//!
//! Builds options, CA, store, bundled plugins, addons and proxy from configuration and exposes
//! the service traits ([`FlowService`], [`ModeService`], [`OptionService`], [`SystemService`],
//! [`EventService`], [`PluginService`]) used in-process by the native UI, the MCP server and
//! the CLI (ADR-0009, ADR-0010).
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod backend;
mod ca;
mod intercept;
mod plugins;
mod recorder;
mod replay;
pub mod service;

use std::future::Future;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

pub use mitmora_addons::rules::Error as RuleError;
pub use mitmora_addons::{DEFAULT_ONBOARDING_HOST, DumpOptions, Onboarding, RuleOptions, Rules};
pub use mitmora_platform::{FontDiscovery, SystemFonts};
pub use mitmora_plugins::{BuiltinPlugin, FlowHookHandler};
pub use mitmora_proxy::{Options, RunningProxy};
pub use mitmora_store::{FlowStore, SpillConfig, StoreEvent, StoreLimits};

pub use crate::ca::CaSource;
pub use crate::intercept::Interception;
pub use crate::replay::ReplayError;
pub use crate::service::{
    Action, ActionGroup, BusEvent, CORE_ACTION_GROUPS, CORE_EXTENSION_POINTS, ContentLine,
    ContentSpan, ContentTokenKind, ContentViewInfo, ContentViewOutput, Descriptor, EventService,
    ExportFormat, ExtensionPointName, FilterErrorKind, FilterParseError, FlowDiff, FlowPatch,
    FlowService, HeaderDiff, LocalId, MCP_RESTRICTED_OPTIONS, MessageBus, MessagePatch,
    ModeService, ModeState, ModeStatus, OptionGroup, OptionKind, OptionMeta, OptionService,
    OptionValue, PluginId, PluginService, PluginStatus, PluginSummary, RawExtension, ServiceError,
    Shortcut, SystemService, Text, TlsFailureRecord,
};

use crate::backend::ModeTracker;
use crate::recorder::{StoreRecorder, TlsFailureLog};
use crate::replay::Replayer;
use mitmora_addons::Intercept;
use mitmora_contentview::Registry as ContentViewRegistry;
use mitmora_filter::Filter;
use mitmora_model::{FlowId, HttpFlow};
use mitmora_plugins::PluginHost;
use mitmora_proxy::{Addon, AddonChain, Proxy, TlsSettings};
use mitmora_tls::CertStore;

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
pub struct RuntimeConfig {
    /// Proxy options.
    pub options: Options,
    /// Rewrite rules (map local, map remote, …).
    pub rules: RuleOptions,
    /// The filter of flows to intercept (mitmproxy `intercept`); `None` intercepts nothing.
    pub intercept: Option<String>,
    /// Domain served by the CA certificate onboarding page (default `mitm.it`, FR-TLS-010).
    pub onboarding_host: String,
    /// Bundled plugins the application adds to Mitmora's own.
    pub plugins: Vec<Arc<dyn BuiltinPlugin>>,
    /// Where the certificate authority for TLS interception comes from.
    pub ca: CaSource,
    /// Flow store capacity.
    pub store_limits: StoreLimits,
    /// Optional disk spilling configuration for large bodies (ADR-0006).
    pub spill: Option<SpillConfig>,
    /// System font discovery provider (injected by apps; defaults to [`SystemFonts`]).
    pub fonts: Arc<dyn FontDiscovery>,
    /// Console output; `None` disables it.
    pub console: Option<ConsoleConfig>,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            options: Options::default(),
            rules: RuleOptions::default(),
            intercept: None,
            onboarding_host: DEFAULT_ONBOARDING_HOST.to_owned(),
            plugins: Vec::new(),
            ca: CaSource::default(),
            store_limits: StoreLimits::default(),
            spill: None,
            fonts: Arc::new(SystemFonts),
            console: None,
        }
    }
}

impl std::fmt::Debug for RuntimeConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeConfig")
            .field("options", &self.options)
            .field("rules", &self.rules)
            .field("intercept", &self.intercept)
            .field("onboarding_host", &self.onboarding_host)
            .field("plugins", &self.plugins.len())
            .field("ca", &self.ca)
            .field("store_limits", &self.store_limits)
            .field("spill", &self.spill)
            .field("console", &self.console)
            .finish()
    }
}

/// The assembled application backend implementing all service traits.
pub struct Runtime {
    proxy: Proxy,
    store: Arc<FlowStore>,
    interception: Interception,
    replayer: Replayer,
    plugin_host: Arc<PluginHost>,
    bus: MessageBus,
    tls_failures: Arc<TlsFailureLog>,
    content_views: Arc<ContentViewRegistry>,
    options_state: Mutex<Options>,
    modes: Mutex<ModeTracker>,
    ca_pem: String,
    onboarding_host: String,
    fonts: Arc<dyn FontDiscovery>,
}

impl std::fmt::Debug for Runtime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Runtime")
            .field("options", self.proxy.options())
            .field("onboarding_host", &self.onboarding_host)
            .finish_non_exhaustive()
    }
}

impl Runtime {
    /// Builds the engine, store, bundled plugins and built-in addons. Loads (or creates) the CA
    /// and reads the operating system's root certificates.
    pub fn build(config: RuntimeConfig) -> Result<Self, Error> {
        let rules = Rules::new(&config.rules)?;
        let intercept_filter = config.intercept.as_deref().map(Filter::parse).transpose()?;
        let intercept = Arc::new(Intercept::new(intercept_filter));
        let ca = config.ca.load()?;
        let ca_pem = ca.certificate_pem();
        let onboarding = Onboarding::new(config.onboarding_host.clone(), ca_pem.clone());
        let tls = TlsSettings {
            certificates: Arc::new(CertStore::new(ca)),
            trusted_roots: mitmora_tls::trusted_roots(),
        };
        let store = Arc::new(FlowStore::with_spill(config.store_limits, config.spill));
        let bus = MessageBus::new();
        let tls_failures = Arc::new(TlsFailureLog::default());
        let plugin_host = Arc::new(plugins::host(
            onboarding,
            rules,
            Arc::clone(&intercept),
            config.plugins,
        ));
        // Plugins change flows before the console and the store see them.
        let mut addons: Vec<Arc<dyn Addon>> = vec![plugin_host.flow_hooks()];
        if let Some(console) = config.console {
            addons.push(Arc::new(mitmora_addons::ConsoleDump::new(
                console.options,
                console.output,
            )));
        }
        addons.push(Arc::new(StoreRecorder::new(
            Arc::clone(&store),
            bus.clone(),
            Arc::clone(&tls_failures),
        )));
        let initial_modes = ModeTracker::with_configured(&config.options.mode);
        let options_state = Mutex::new(config.options.clone());
        let proxy = Proxy::new(config.options, AddonChain::new(addons), tls)?;
        let control = proxy.flow_control().clone();
        let interception = Interception::new(intercept, control, Arc::clone(&store));
        let replayer = Replayer::new(proxy.clone(), Arc::clone(&store));
        Ok(Self {
            proxy,
            store,
            interception,
            replayer,
            plugin_host,
            bus,
            tls_failures,
            content_views: Arc::new(ContentViewRegistry::builtin()),
            options_state,
            modes: Mutex::new(initial_modes),
            ca_pem,
            onboarding_host: config.onboarding_host,
            fonts: config.fonts,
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

    /// The initial proxy options the engine was created with.
    pub fn options(&self) -> &Options {
        self.proxy.options()
    }

    /// Starts all configured proxy servers and returns a handle to shut them down.
    pub async fn start(&self) -> Result<RunningProxy, Error> {
        Ok(self.proxy.start().await?)
    }

    /// Starts every configured mode through [`ModeService`], recording their live addresses so
    /// the UI and MCP can inspect and toggle them individually.
    pub async fn start_managed_modes(&self) -> Vec<ModeStatus> {
        let specs: Vec<String> = self
            .options_state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .mode
            .clone();
        for spec in specs {
            let _ = ModeService::start_mode(self, &spec).await;
        }
        ModeService::modes(self)
    }

    /// Shuts down all mode servers started through [`ModeService`] or
    /// [`Runtime::start_managed_modes`].
    pub async fn stop_all_modes(&self) {
        let servers = self
            .modes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take_all_running();
        for server in servers {
            server.shutdown().await;
        }
    }
}
