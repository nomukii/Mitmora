//! The Mitmora desktop shell (layer L6).
//!
//! Builds the runtime with bundled UI/MCP plugins and OS platform services (system proxy with
//! crash recovery, certificate trust store, LAN discovery, single-instance lock, system tray and
//! portable/installed data layout), then opens the native `eframe` window (ADR-0009, FR-SYS-*).
#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod tray;

use std::io::Write as _;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, PoisonError};

use mitmora_mcp::{McpConfig, McpPlugin, RunningMcpServer};
use mitmora_runtime::{
    CaSource, DataMode, DataPaths, Runtime, RuntimeConfig, SingleInstanceGuard,
    SingleInstanceOutcome, SystemService, default_cert_trust, default_elevation,
    default_system_proxy, mitmproxy_dir,
};
use mitmora_ui::{McpController, McpStatus};

const SINGLE_INSTANCE_NAME: &str = "Mitmora.Desktop.SingleInstance";

struct DesktopMcpController {
    runtime: Arc<Runtime>,
    tokio: tokio::runtime::Handle,
    state: Mutex<(Option<RunningMcpServer>, McpStatus)>,
}

impl DesktopMcpController {
    fn new(runtime: Arc<Runtime>, tokio: tokio::runtime::Handle) -> Self {
        Self {
            runtime,
            tokio,
            state: Mutex::new((None, McpStatus::default())),
        }
    }

    fn shutdown(&self) {
        let server = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .take();
        if let Some(server) = server {
            self.tokio.block_on(server.shutdown());
        }
    }
}

impl McpController for DesktopMcpController {
    fn status(&self) -> McpStatus {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .1
            .clone()
    }

    fn start(&self, port: u16, read_only: bool, require_token: bool) -> McpStatus {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = guard.0.take() {
            self.tokio.block_on(existing.shutdown());
        }
        let cfg = McpConfig {
            listen_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
            read_only,
            require_token,
            token: None,
        };
        let result = self
            .tokio
            .block_on(mitmora_mcp::start_server(Arc::clone(&self.runtime), cfg));
        match result {
            Ok(server) => {
                let status = McpStatus {
                    running: true,
                    port: server.local_addr().port(),
                    endpoint_url: server.endpoint_url(),
                    read_only: server.is_read_only(),
                    require_token: server.token().is_some(),
                    token: server.token().map(str::to_owned),
                    client_config_json: server.client_config_json(),
                    last_error: None,
                };
                guard.0 = Some(server);
                guard.1 = status.clone();
                status
            }
            Err(err) => {
                let status = McpStatus {
                    running: false,
                    port,
                    read_only,
                    require_token,
                    last_error: Some(err.to_string()),
                    ..McpStatus::default()
                };
                guard.1 = status.clone();
                status
            }
        }
    }

    fn stop(&self) -> McpStatus {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = guard.0.take() {
            self.tokio.block_on(existing.shutdown());
        }
        guard.1.running = false;
        guard.1.last_error = None;
        guard.1.clone()
    }
}

fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

fn main() -> anyhow::Result<()> {
    // Support `--version` for smoke tests without launching a GUI window (docs/PACKAGING.md §5).
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        let mode = if cfg!(feature = "portable") {
            "portable"
        } else {
            "installed"
        };
        let _ = writeln!(
            std::io::stdout(),
            "mitmora-desktop {} ({mode})",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }

    init_logging();

    // Single-instance guard: if another instance is running, signal it to activate and exit.
    let single_instance = match SingleInstanceGuard::acquire(SINGLE_INSTANCE_NAME) {
        Ok(SingleInstanceOutcome::Primary(guard)) => Some(guard),
        Ok(SingleInstanceOutcome::AlreadyRunning) => {
            tracing::info!(
                "another Mitmora instance is already running; activated existing window"
            );
            return Ok(());
        }
        Err(err) => {
            tracing::warn!(%err, "single-instance guard unavailable; continuing");
            None
        }
    };

    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let _enter = tokio_rt.enter();

    let mut plugins = mitmora_ui::builtin_plugins();
    plugins.push(Arc::new(McpPlugin));

    let data_paths = DataPaths::resolve_current(cfg!(feature = "portable"), None);
    let (ca, plugins_dir, plugin_data_dir, system_proxy, onboarding_marker, data_mode) =
        match data_paths {
            Some(paths) => (
                CaSource::Directory {
                    dir: paths.root.clone(),
                    import_from: mitmproxy_dir(),
                },
                Some(paths.plugins_dir),
                Some(paths.plugin_data_dir),
                Some((default_system_proxy(), paths.proxy_restore_file)),
                Some(paths.onboarding_marker),
                paths.mode,
            ),
            None => (
                CaSource::Ephemeral,
                None,
                None,
                None,
                None,
                DataMode::Installed,
            ),
        };

    let runtime = Arc::new(Runtime::build(RuntimeConfig {
        plugins,
        plugins_dir,
        plugin_data_dir,
        ca,
        system_proxy,
        cert_trust: default_cert_trust(),
        elevation: Arc::from(default_elevation()),
        data_mode,
        onboarding_marker,
        ..RuntimeConfig::default()
    })?);
    let _bus_bridge = runtime.spawn_plugin_event_bridge();
    tokio_rt.block_on(runtime.start_managed_modes());

    let tray = match tray::SystemTray::create() {
        Ok(t) => Some(t),
        Err(err) => {
            tracing::warn!(%err, "system tray initialization failed; continuing without tray");
            None
        }
    };

    let mcp = Arc::new(DesktopMcpController::new(
        Arc::clone(&runtime),
        tokio_rt.handle().clone(),
    ));
    let ui_result = mitmora_ui::run_desktop(Arc::clone(&runtime), Arc::clone(&mcp) as _);

    // Ensure system proxy is always restored on normal exit (crash recovery handles abnormal exit).
    if let Err(err) = runtime.disable_system_proxy() {
        tracing::warn!(%err, "failed to restore system proxy on shutdown");
    }
    if let Some(t) = &tray {
        let _ = t.poll();
    }
    drop(tray);
    drop(single_instance);
    mcp.shutdown();
    tokio_rt.block_on(runtime.stop_all_modes());
    ui_result?;
    Ok(())
}
