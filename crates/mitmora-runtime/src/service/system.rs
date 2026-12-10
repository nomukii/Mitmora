//! System, event and plugin services (`SystemService`, `EventService`, `PluginService`).

use std::path::PathBuf;

use mitmora_plugin_api::{ExtensionPointName, PluginId, RawExtension};
use mitmora_plugins::{BusEvent, PluginStatus};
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

    /// Onboarding download URL (e.g. `http://mitm.it/`).
    fn onboarding_url(&self) -> String;
}

/// Event subscription service backed by the plugin message bus.
pub trait EventService: Send + Sync {
    /// Subscribes to all runtime events (flow changes, option changes, TLS failures, logs).
    fn subscribe(&self) -> broadcast::Receiver<BusEvent>;

    /// Publishes an event onto the bus (e.g. UI or MCP notifications).
    fn publish(&self, event: BusEvent);
}

/// Read-only inspection of loaded plugins and their declared extensions (expanded with
/// install/uninstall/toggle in M6).
pub trait PluginService: Send + Sync {
    /// Lists every plugin known to the host.
    fn plugins(&self) -> Vec<PluginSummary>;

    /// Returns all active raw extensions registered for `point` in dependency load order.
    fn extensions(&self, point: &str) -> Result<Vec<(PluginId, RawExtension)>, ServiceError>;

    /// Returns all active extensions for a validated [`ExtensionPointName`].
    fn extensions_by_name(&self, point: &ExtensionPointName) -> Vec<(PluginId, RawExtension)>;
}
