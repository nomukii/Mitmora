//! The Mitmora desktop shell (layer L6).
//!
//! Builds the runtime with bundled UI/MCP plugins, starts the configured proxy modes, wires
//! the MCP controller into `mitmora-ui`, and opens the native `eframe` window. Contains no
//! business logic (ADR-0009).
#![forbid(unsafe_code)]

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use mitmora_mcp::{McpConfig, McpPlugin, RunningMcpServer};
use mitmora_runtime::{CaSource, Runtime, RuntimeConfig};
use mitmora_ui::{McpController, McpStatus};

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

fn default_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("Mitmora"))
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".mitmora"))
    }
}

fn mitmproxy_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mitmproxy"))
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
    init_logging();
    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let _enter = tokio_rt.enter();

    let mut plugins = mitmora_ui::builtin_plugins();
    plugins.push(Arc::new(McpPlugin));

    let data_dir = default_data_dir();
    let plugins_dir = data_dir.as_ref().map(|d| d.join("plugins"));
    let plugin_data_dir = data_dir.as_ref().map(|d| d.join("plugin-data"));
    let ca = match data_dir {
        Some(dir) => CaSource::Directory {
            dir,
            import_from: mitmproxy_dir(),
        },
        None => CaSource::Ephemeral,
    };

    let runtime = Arc::new(Runtime::build(RuntimeConfig {
        plugins,
        plugins_dir,
        plugin_data_dir,
        ca,
        ..RuntimeConfig::default()
    })?);
    let _bus_bridge = runtime.spawn_plugin_event_bridge();
    tokio_rt.block_on(runtime.start_managed_modes());

    let mcp = Arc::new(DesktopMcpController::new(
        Arc::clone(&runtime),
        tokio_rt.handle().clone(),
    ));
    let ui_result = mitmora_ui::run_desktop(Arc::clone(&runtime), Arc::clone(&mcp) as _);

    mcp.shutdown();
    tokio_rt.block_on(runtime.stop_all_modes());
    ui_result?;
    Ok(())
}
