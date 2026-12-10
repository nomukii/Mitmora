//! System, event and plugin services (`SystemService`, `EventService`, `PluginService`).

use std::path::{Path, PathBuf};

use mitmora_plugin_api::{
    ExtensionPointName, Permissions, PluginId, PluginKind, PluginUpdate, RawExtension,
};
use mitmora_plugins::{
    BusEvent, InstallPreview, LoadedKeymap, LoadedLocale, LoadedTheme, PluginLogEntry, PluginStatus,
};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::service::ServiceError;

/// Record of a client TLS handshake failure shown by the UI for one-click ignore (FR-TLS-006).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TlsFailureRecord {
    /// Target destination host.
    pub host: String,
    /// Target destination port.
    pub port: u16,
    /// Client SNI, if offered.
    pub sni: Option<String>,
    /// Failure description.
    pub error: String,
    /// Unix timestamp in seconds.
    pub timestamp: f64,
    /// Whether the user has already ignored or dismissed this host.
    pub ignored: bool,
}

/// Summary of a plugin known to the host.
#[derive(Debug, Clone)]
pub struct PluginSummary {
    /// Plugin identifier.
    pub id: PluginId,
    /// Human-readable display name.
    pub name: String,
    /// Semantic version string.
    pub version: String,
    /// Description from `plugin.json`.
    pub description: String,
    /// Implementation kind (`Bundled`, `Script` or `Resource`).
    pub kind: PluginKind,
    /// Whether compiled into Mitmora (cannot be uninstalled, only disabled).
    pub bundled: bool,
    /// Whether currently enabled.
    pub enabled: bool,
    /// Whether a script plugin was automatically disabled after consecutive runtime errors.
    pub auto_disabled: bool,
    /// Permissions declared by the plugin (empty for bundled/resource plugins).
    pub permissions: Permissions,
    /// On-disk directory for external plugins.
    pub root_dir: Option<PathBuf>,
    /// Current load status.
    pub status: PluginStatus,
    /// Non-fatal warnings recorded during load.
    pub warnings: Vec<String>,
}

/// System-level capabilities (certificates, fonts, recent TLS failures, later system proxy).
pub trait SystemService: Send + Sync {
    /// PEM-encoded CA certificate for client installation.
    fn ca_certificate_pem(&self) -> String;

    /// Discovered CJK system font paths (from `mitmora-platform`).
    fn cjk_font_paths(&self) -> Vec<PathBuf>;

    /// Recent client TLS handshake failures (newest last, capped).
    fn tls_failures(&self) -> Vec<TlsFailureRecord>;

    /// Dismisses a TLS failure notification without adding an ignore rule.
    fn dismiss_tls_failure(&self, host: &str, port: u16);

    /// Onboarding download URL (e.g. `http://mitmora.local/`).
    fn onboarding_url(&self) -> String;
}

/// Event subscription service backed by the plugin message bus.
pub trait EventService: Send + Sync {
    /// Subscribes to all runtime events (flow changes, option changes, TLS failures, logs).
    fn subscribe(&self) -> broadcast::Receiver<BusEvent>;

    /// Publishes an event onto the bus (e.g. UI or MCP notifications).
    fn publish(&self, event: BusEvent);
}

/// Full plugin inspection, resource query and dynamic lifecycle management (ADR-0010, FR-PLUG-*).
pub trait PluginService: Send + Sync {
    /// Lists every plugin known to the host.
    fn plugins(&self) -> Vec<PluginSummary>;

    /// Returns all active raw extensions registered for `point` in dependency load order.
    fn extensions(&self, point: &str) -> Result<Vec<(PluginId, RawExtension)>, ServiceError>;

    /// Returns all active extensions for a validated [`ExtensionPointName`].
    fn extensions_by_name(&self, point: &ExtensionPointName) -> Vec<(PluginId, RawExtension)>;

    /// Loaded external Fluent locale packs (`mitmora.locale`).
    fn plugin_locales(&self) -> Vec<LoadedLocale>;

    /// Loaded external theme token packs (`mitmora.theme`).
    fn plugin_themes(&self) -> Vec<LoadedTheme>;

    /// Loaded external keymap schemes (`mitmora.keymap`).
    fn plugin_keymaps(&self) -> Vec<LoadedKeymap>;

    /// Recorded runtime logs for a plugin.
    fn plugin_logs(&self, id: &PluginId) -> Vec<PluginLogEntry>;

    /// Clears recorded runtime logs for a plugin.
    fn clear_plugin_logs(&self, id: &PluginId);

    /// Enables or disables a plugin dynamically without restarting the proxy.
    fn set_plugin_enabled(&self, id: &PluginId, enabled: bool) -> Result<(), ServiceError>;

    /// Sets preferred plugin load order (dependencies still always load before dependents).
    fn set_plugin_order(&self, order: Vec<PluginId>);

    /// Inspects a `.mitmora-plugin` archive before installation (permissions, filters, deps).
    fn inspect_plugin_archive(&self, path: &Path) -> Result<InstallPreview, ServiceError>;

    /// Installs a `.mitmora-plugin` archive and reloads plugins live.
    fn install_plugin_archive(&self, path: &Path) -> Result<PluginSummary, ServiceError>;

    /// Installs an external plugin directory into the managed plugins folder and reloads live.
    fn install_plugin_dir(&self, path: &Path) -> Result<PluginSummary, ServiceError>;

    /// Loads an external plugin directory in-place (development mode).
    fn add_dev_plugin_dir(&self, path: PathBuf) -> Result<(), ServiceError>;

    /// Uninstalls an external plugin (deletes its files & KV storage) and reloads live.
    fn uninstall_plugin(&self, id: &PluginId) -> Result<bool, ServiceError>;

    /// Reloads all external plugins from disk dynamically.
    fn reload_plugins(&self);

    /// Configured custom plugin repository index URLs (FR-PLUG-014).
    fn plugin_repositories(&self) -> Vec<String>;

    /// Updates the list of custom plugin repository index URLs.
    fn set_plugin_repositories(&self, urls: Vec<String>);

    /// Manually checks configured repositories for newer compatible plugin releases.
    fn check_plugin_updates(&self) -> Vec<PluginUpdate>;
}
