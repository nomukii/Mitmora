//! Service trait implementations (`ModeService`, `OptionService`, `SystemService`,
//! `EventService`, `PluginService`) on [`Runtime`].

pub(crate) mod flows;

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use async_trait::async_trait;
use mitmora_plugin_api::{ExtensionPointName, PluginId, PluginUpdate, RawExtension};
use mitmora_plugins::{
    BusEvent, InstallPreview, LoadedKeymap, LoadedLocale, LoadedTheme, PluginLogEntry,
};
use mitmora_proxy::{ModeSpec, Options, RunningServer};
use tokio::sync::broadcast;

use crate::Runtime;
use crate::service::{
    EventService, MCP_RESTRICTED_OPTIONS, ModeService, ModeState, ModeStatus, OptionGroup,
    OptionKind, OptionMeta, OptionService, OptionValue, PluginService, PluginSummary, ServiceError,
    SystemService, TlsFailureRecord,
};

/// Tracks dynamically started/stopped mode servers for [`ModeService`].
#[derive(Debug, Default)]
pub(crate) struct ModeTracker {
    entries: BTreeMap<String, ModeEntry>,
}

#[derive(Debug)]
struct ModeEntry {
    server: Option<RunningServer>,
    state: ModeState,
    listen_addr: Option<SocketAddr>,
}

impl ModeTracker {
    pub(crate) fn with_configured(specs: &[String]) -> Self {
        let mut entries = BTreeMap::new();
        for spec in specs {
            entries.insert(
                spec.clone(),
                ModeEntry {
                    server: None,
                    state: ModeState::Stopped,
                    listen_addr: None,
                },
            );
        }
        Self { entries }
    }

    pub(crate) fn statuses(&self) -> Vec<ModeStatus> {
        self.entries
            .iter()
            .map(|(spec, entry)| ModeStatus {
                spec: spec.clone(),
                state: entry.state.clone(),
                listen_addr: entry.listen_addr,
            })
            .collect()
    }

    pub(crate) fn register_running(&mut self, server: RunningServer) -> ModeStatus {
        let spec = server.spec().to_string();
        let addr = server.local_addr();
        let status = ModeStatus {
            spec: spec.clone(),
            state: ModeState::Running,
            listen_addr: Some(addr),
        };
        self.entries.insert(
            spec,
            ModeEntry {
                server: Some(server),
                state: ModeState::Running,
                listen_addr: Some(addr),
            },
        );
        status
    }

    pub(crate) fn record_failure(&mut self, spec: &str, reason: String) {
        self.entries.insert(
            spec.to_owned(),
            ModeEntry {
                server: None,
                state: ModeState::Failed { reason },
                listen_addr: None,
            },
        );
    }

    pub(crate) fn take_running(&mut self, spec: &str) -> Option<RunningServer> {
        let entry = self.entries.get_mut(spec)?;
        entry.state = ModeState::Stopped;
        entry.listen_addr = None;
        entry.server.take()
    }

    pub(crate) fn take_all_running(&mut self) -> Vec<RunningServer> {
        let mut servers = Vec::new();
        for entry in self.entries.values_mut() {
            entry.state = ModeState::Stopped;
            entry.listen_addr = None;
            if let Some(server) = entry.server.take() {
                servers.push(server);
            }
        }
        servers
    }
}

#[async_trait]
impl ModeService for Runtime {
    fn modes(&self) -> Vec<ModeStatus> {
        self.modes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .statuses()
    }

    async fn start_mode(&self, spec: &str) -> Result<ModeStatus, ServiceError> {
        let parsed = ModeSpec::parse(spec)
            .map_err(|err| ServiceError::new("invalid_mode", err.to_string()))?;
        let canonical = parsed.to_string();
        {
            let guard = self.modes.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(existing) = guard
                .statuses()
                .into_iter()
                .find(|s| s.spec == canonical && s.state == ModeState::Running)
            {
                return Ok(existing);
            }
        }
        match self.proxy.start_mode(parsed).await {
            Ok(server) => {
                let status = self
                    .modes
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .register_running(server);
                self.bus.publish(BusEvent::ModeChanged {
                    spec: status.spec.clone(),
                });
                Ok(status)
            }
            Err(err) => {
                let reason = err.to_string();
                self.modes
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .record_failure(&canonical, reason.clone());
                self.bus.publish(BusEvent::ModeChanged { spec: canonical });
                Err(ServiceError::new("mode_start_failed", reason))
            }
        }
    }

    async fn stop_mode(&self, spec: &str) -> Result<(), ServiceError> {
        let server = self
            .modes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take_running(spec);
        let Some(server) = server else {
            return Err(ServiceError::new(
                "mode_not_running",
                format!("mode `{spec}` is not running"),
            ));
        };
        server.shutdown().await;
        self.bus.publish(BusEvent::ModeChanged {
            spec: spec.to_owned(),
        });
        Ok(())
    }
}

fn option_metas(
    opts: &Options,
    intercept: Option<String>,
    intercept_active: bool,
) -> Vec<OptionMeta> {
    let defaults = Options::default();
    let restricted = |name: &str| MCP_RESTRICTED_OPTIONS.contains(&name);
    let item = |name: &str,
                group: OptionGroup,
                kind: OptionKind,
                value: OptionValue,
                default: OptionValue,
                desc: &str| OptionMeta {
        name: name.to_owned(),
        group,
        kind,
        value,
        default,
        description: desc.to_owned(),
        mcp_restricted: restricted(name),
    };
    vec![
        item(
            "listen_host",
            OptionGroup::Proxy,
            OptionKind::String,
            OptionValue::String(opts.listen_host.clone()),
            OptionValue::String(defaults.listen_host.clone()),
            "Address the proxy binds to.",
        ),
        item(
            "listen_port",
            OptionGroup::Proxy,
            OptionKind::OptionalString,
            OptionValue::OptionalString(opts.listen_port.map(|p| p.to_string())),
            OptionValue::OptionalString(defaults.listen_port.map(|p| p.to_string())),
            "Override default listen port for proxy modes.",
        ),
        item(
            "mode",
            OptionGroup::Proxy,
            OptionKind::StringList,
            OptionValue::StringList(opts.mode.clone()),
            OptionValue::StringList(defaults.mode.clone()),
            "Active proxy mode specifications.",
        ),
        item(
            "upstream_auth",
            OptionGroup::Proxy,
            OptionKind::OptionalString,
            OptionValue::OptionalString(opts.upstream_auth.as_ref().map(|_| "****".to_owned())),
            OptionValue::OptionalString(None),
            "HTTP Basic credentials for upstream proxy mode.",
        ),
        item(
            "ssl_insecure",
            OptionGroup::Tls,
            OptionKind::Bool,
            OptionValue::Bool(opts.ssl_insecure),
            OptionValue::Bool(defaults.ssl_insecure),
            "Do not verify upstream TLS certificates.",
        ),
        item(
            "upstream_cert",
            OptionGroup::Tls,
            OptionKind::Bool,
            OptionValue::Bool(opts.upstream_cert),
            OptionValue::Bool(defaults.upstream_cert),
            "Connect to upstream server to copy certificate names.",
        ),
        item(
            "http2",
            OptionGroup::Protocol,
            OptionKind::Bool,
            OptionValue::Bool(opts.http2),
            OptionValue::Bool(defaults.http2),
            "Enable HTTP/2 support.",
        ),
        item(
            "websocket",
            OptionGroup::Protocol,
            OptionKind::Bool,
            OptionValue::Bool(opts.websocket),
            OptionValue::Bool(defaults.websocket),
            "Intercept and record WebSocket messages.",
        ),
        item(
            "rawtcp",
            OptionGroup::Protocol,
            OptionKind::Bool,
            OptionValue::Bool(opts.rawtcp),
            OptionValue::Bool(defaults.rawtcp),
            "Record non-HTTP TCP streams as TCP flows.",
        ),
        item(
            "validate_inbound_headers",
            OptionGroup::Protocol,
            OptionKind::Bool,
            OptionValue::Bool(opts.validate_inbound_headers),
            OptionValue::Bool(defaults.validate_inbound_headers),
            "Reject malformed headers that could allow request smuggling.",
        ),
        item(
            "store_streamed_bodies",
            OptionGroup::Protocol,
            OptionKind::Bool,
            OptionValue::Bool(opts.store_streamed_bodies),
            OptionValue::Bool(defaults.store_streamed_bodies),
            "Keep full streamed bodies and connection messages in memory.",
        ),
        item(
            "body_size_limit",
            OptionGroup::Protocol,
            OptionKind::OptionalString,
            OptionValue::OptionalString(opts.body_size_limit.map(|n| n.to_string())),
            OptionValue::OptionalString(defaults.body_size_limit.map(|n| n.to_string())),
            "Maximum buffered body size in bytes.",
        ),
        item(
            "stream_large_bodies",
            OptionGroup::Protocol,
            OptionKind::OptionalString,
            OptionValue::OptionalString(opts.stream_large_bodies.map(|n| n.to_string())),
            OptionValue::OptionalString(defaults.stream_large_bodies.map(|n| n.to_string())),
            "Stream bodies larger than this size without buffering.",
        ),
        item(
            "show_ignored_hosts",
            OptionGroup::Hosts,
            OptionKind::Bool,
            OptionValue::Bool(opts.show_ignored_hosts),
            OptionValue::Bool(defaults.show_ignored_hosts),
            "Record ignored connections as raw TCP flows.",
        ),
        item(
            "ignore_hosts",
            OptionGroup::Hosts,
            OptionKind::StringList,
            OptionValue::StringList(opts.ignore_hosts.clone()),
            OptionValue::StringList(defaults.ignore_hosts.clone()),
            "Regex patterns of host:port destinations passed through without TLS interception.",
        ),
        item(
            "allow_hosts",
            OptionGroup::Hosts,
            OptionKind::StringList,
            OptionValue::StringList(opts.allow_hosts.clone()),
            OptionValue::StringList(defaults.allow_hosts.clone()),
            "Opposite of ignore_hosts: only matching host:port destinations are intercepted.",
        ),
        item(
            "tcp_hosts",
            OptionGroup::Hosts,
            OptionKind::StringList,
            OptionValue::StringList(opts.tcp_hosts.clone()),
            OptionValue::StringList(defaults.tcp_hosts.clone()),
            "Regex patterns of hosts handled as raw TCP.",
        ),
        item(
            "intercept",
            OptionGroup::Interception,
            OptionKind::OptionalString,
            OptionValue::OptionalString(intercept),
            OptionValue::OptionalString(None),
            "Filter expression for flows paused at interception breakpoints.",
        ),
        item(
            "intercept_active",
            OptionGroup::Interception,
            OptionKind::Bool,
            OptionValue::Bool(intercept_active),
            OptionValue::Bool(false),
            "Whether interception breakpoints are active.",
        ),
    ]
}

impl OptionService for Runtime {
    fn list_options(&self) -> Vec<OptionMeta> {
        let opts = self
            .options_state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        option_metas(
            &opts,
            self.interception.filter(),
            self.interception.is_active(),
        )
    }

    fn get_option(&self, name: &str) -> Result<OptionMeta, ServiceError> {
        self.list_options()
            .into_iter()
            .find(|opt| opt.name == name)
            .ok_or_else(|| ServiceError::new("unknown_option", format!("unknown option `{name}`")))
    }

    fn set_option(
        &self,
        name: &str,
        values: Vec<String>,
        enforce_mcp_restrictions: bool,
    ) -> Result<OptionMeta, ServiceError> {
        if enforce_mcp_restrictions && MCP_RESTRICTED_OPTIONS.contains(&name) {
            return Err(ServiceError::new(
                "option_restricted",
                format!("option `{name}` cannot be modified via MCP"),
            ));
        }

        if name == "intercept" {
            let filter = values.first().map(String::as_str);
            self.interception
                .set_filter(filter.map(str::trim).filter(|s| !s.is_empty()))
                .map_err(|err| ServiceError::invalid_filter(&err))?;
            self.bus.publish(BusEvent::OptionChanged {
                name: name.to_owned(),
            });
            return self.get_option(name);
        }
        if name == "intercept_active" {
            let raw = values.first().map(String::as_str).unwrap_or("");
            let active = match raw.to_ascii_lowercase().as_str() {
                "true" | "1" | "yes" | "on" => true,
                "false" | "0" | "no" | "off" => false,
                _ => {
                    return Err(ServiceError::new(
                        "invalid_option",
                        format!("invalid boolean `{raw}` for `intercept_active`"),
                    ));
                }
            };
            self.interception.set_active(active);
            self.bus.publish(BusEvent::OptionChanged {
                name: name.to_owned(),
            });
            return self.get_option(name);
        }

        let refs: Vec<&str> = values.iter().map(String::as_str).collect();
        let updated = {
            let mut guard = self
                .options_state
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let mut candidate = guard.clone();
            candidate
                .set(name, &refs)
                .map_err(|err| ServiceError::new("invalid_option", err.to_string()))?;
            candidate
                .validate()
                .map_err(|err| ServiceError::new("invalid_option", err.to_string()))?;
            if matches!(name, "ignore_hosts" | "allow_hosts" | "tcp_hosts") {
                self.proxy
                    .update_host_filters(&candidate)
                    .map_err(|err| ServiceError::new("invalid_option", err.to_string()))?;
            }
            *guard = candidate;
            guard.clone()
        };
        let _ = updated;
        self.bus.publish(BusEvent::OptionChanged {
            name: name.to_owned(),
        });
        self.get_option(name)
    }

    fn add_ignore_host(&self, host: &str, port: u16) -> Result<String, ServiceError> {
        let escaped = escape_regex_literal(host);
        let pattern = format!("^{escaped}:{port}$");
        {
            let mut guard = self
                .options_state
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if !guard.ignore_hosts.contains(&pattern) {
                let mut candidate = guard.clone();
                candidate.ignore_hosts.push(pattern.clone());
                self.proxy
                    .update_host_filters(&candidate)
                    .map_err(|err| ServiceError::new("invalid_option", err.to_string()))?;
                *guard = candidate;
            }
        }
        self.tls_failures.mark_ignored(host, port);
        self.bus.publish(BusEvent::OptionChanged {
            name: "ignore_hosts".into(),
        });
        Ok(pattern)
    }
}

fn escape_regex_literal(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        if matches!(
            ch,
            '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '|' | '[' | ']' | '{' | '}' | '^' | '$'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

impl SystemService for Runtime {
    fn ca_certificate_pem(&self) -> String {
        self.ca_pem.clone()
    }

    fn cjk_font_paths(&self) -> Vec<PathBuf> {
        self.fonts.cjk_fonts()
    }

    fn tls_failures(&self) -> Vec<TlsFailureRecord> {
        self.tls_failures.list()
    }

    fn dismiss_tls_failure(&self, host: &str, port: u16) {
        self.tls_failures.mark_ignored(host, port);
    }

    fn onboarding_url(&self) -> String {
        format!("http://{}/", self.onboarding_host)
    }
}

impl EventService for Runtime {
    fn subscribe(&self) -> broadcast::Receiver<BusEvent> {
        self.bus.subscribe()
    }

    fn publish(&self, event: BusEvent) {
        self.bus.publish(event);
    }
}

impl PluginService for Runtime {
    fn plugins(&self) -> Vec<PluginSummary> {
        self.plugins.summaries()
    }

    fn extensions(&self, point: &str) -> Result<Vec<(PluginId, RawExtension)>, ServiceError> {
        let name = point
            .parse::<ExtensionPointName>()
            .map_err(|err| ServiceError::new("invalid_extension_point", err.to_string()))?;
        Ok(self.extensions_by_name(&name))
    }

    fn extensions_by_name(&self, point: &ExtensionPointName) -> Vec<(PluginId, RawExtension)> {
        self.plugins.extensions(point)
    }

    fn plugin_locales(&self) -> Vec<LoadedLocale> {
        self.plugins.locales()
    }

    fn plugin_themes(&self) -> Vec<LoadedTheme> {
        self.plugins.themes()
    }

    fn plugin_keymaps(&self) -> Vec<LoadedKeymap> {
        self.plugins.keymaps()
    }

    fn plugin_logs(&self, id: &PluginId) -> Vec<PluginLogEntry> {
        self.plugins.logs(id)
    }

    fn clear_plugin_logs(&self, id: &PluginId) {
        self.plugins.clear_logs(id);
    }

    fn set_plugin_enabled(&self, id: &PluginId, enabled: bool) -> Result<(), ServiceError> {
        self.plugins.set_enabled(id, enabled)
    }

    fn set_plugin_order(&self, order: Vec<PluginId>) {
        self.plugins.set_order(order);
    }

    fn inspect_plugin_archive(&self, path: &Path) -> Result<InstallPreview, ServiceError> {
        self.plugins.inspect_archive(path)
    }

    fn install_plugin_archive(&self, path: &Path) -> Result<PluginSummary, ServiceError> {
        self.plugins.install_archive(path)
    }

    fn install_plugin_dir(&self, path: &Path) -> Result<PluginSummary, ServiceError> {
        self.plugins.install_dir(path)
    }

    fn add_dev_plugin_dir(&self, path: PathBuf) -> Result<(), ServiceError> {
        self.plugins.add_dev_dir(path)
    }

    fn uninstall_plugin(&self, id: &PluginId) -> Result<bool, ServiceError> {
        self.plugins.uninstall(id)
    }

    fn reload_plugins(&self) {
        self.plugins.reload();
    }

    fn plugin_repositories(&self) -> Vec<String> {
        self.plugins.repositories()
    }

    fn set_plugin_repositories(&self, urls: Vec<String>) {
        self.plugins.set_repositories(urls);
    }

    fn check_plugin_updates(&self) -> Vec<PluginUpdate> {
        self.plugins.check_updates()
    }
}
