//! The `mitmora` command-line binary (layer L6).
//!
//! Headless proxy similar to mitmdump, plus `mitmora plugin` subcommands for packing,
//! inspecting, installing, uninstalling and executing external plugins (FR-PLUG-010/015).
#![forbid(unsafe_code)]

mod args;
mod output;
mod paths;

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context as _;
use clap::Parser as _;
use mitmora_mcp::McpPlugin;
use mitmora_runtime::{
    CaSource, ConsoleConfig, PluginId, PluginService, Runtime, RuntimeConfig, inspect_archive,
    install_from_archive, install_from_dir, pack_plugin, uninstall_plugin,
};

use crate::args::{Cli, Command, PluginAction, PluginArgs, RunArgs};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    init_logging();
    match cli.command {
        Command::Run(args) => run(*args).await,
        Command::Plugin(args) => handle_plugin(args).await,
    }
}

async fn run(args: RunArgs) -> anyhow::Result<()> {
    let settings = args.into_settings()?;
    let console = (settings.dump.flow_detail > 0).then(|| ConsoleConfig {
        options: settings.dump,
        output: output::flow_output(),
    });
    let data_dir = resolve_data_dir(settings.data_dir)?;
    let plugins_dir = data_dir.join("plugins");
    let plugin_data_dir = data_dir.join("plugin-data");
    let config = RuntimeConfig {
        options: settings.options,
        rules: settings.rules,
        plugins: vec![Arc::new(McpPlugin)],
        plugins_dir: Some(plugins_dir),
        plugin_data_dir: Some(plugin_data_dir),
        dev_plugin_dirs: settings.dev_plugins,
        ca: CaSource::Directory {
            dir: data_dir,
            import_from: paths::mitmproxy_dir(),
        },
        console,
        ..RuntimeConfig::default()
    };
    let runtime = Arc::new(Runtime::build(config)?);
    let _bus_bridge = runtime.spawn_plugin_event_bridge();
    let _dev_watcher = runtime.spawn_dev_plugin_watcher(Duration::from_millis(300));
    let proxy = runtime.start().await?;
    let mcp = match settings.mcp {
        Some(mcp_cfg) => {
            let server = mitmora_mcp::start_server(Arc::clone(&runtime), mcp_cfg).await?;
            tracing::info!(
                endpoint = %server.endpoint_url(),
                read_only = server.is_read_only(),
                token = server.token().unwrap_or("<disabled>"),
                "MCP server ready"
            );
            Some(server)
        }
        None => None,
    };
    tokio::signal::ctrl_c()
        .await
        .context("cannot listen for Ctrl+C")?;
    tracing::info!("shutting down");
    if let Some(mcp) = mcp {
        mcp.shutdown().await;
    }
    proxy.shutdown().await;
    Ok(())
}

async fn handle_plugin(args: PluginArgs) -> anyhow::Result<()> {
    let mut out = std::io::stdout();
    match args.action {
        PluginAction::Pack { source, output } => {
            let desc = pack_plugin(&source, &output)?;
            writeln!(
                out,
                "Packed {} v{} -> {}",
                desc.id(),
                desc.version(),
                output.display()
            )?;
        }
        PluginAction::Inspect { archive } => {
            let preview = inspect_archive(&archive)?;
            writeln!(
                out,
                "{} v{} ({:?})",
                preview.descriptor.id(),
                preview.descriptor.version(),
                preview.descriptor.kind()
            )?;
            writeln!(out, "Name: {}", preview.descriptor.name())?;
            writeln!(
                out,
                "Files: {} ({} bytes)",
                preview.file_count, preview.total_bytes
            )?;
            writeln!(
                out,
                "Permissions: flows={:?}, storage={}, clipboard={}, notifications={}, fetch={:?}",
                preview.permissions.flows,
                preview.permissions.storage,
                preview.permissions.clipboard,
                preview.permissions.notifications,
                preview
                    .permissions
                    .fetch
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
            )?;
            if !preview.match_filters.is_empty() {
                writeln!(out, "Match filters: {}", preview.match_filters.join(", "))?;
            }
        }
        PluginAction::Install { source } => {
            let data_dir = resolve_data_dir(args.data_dir)?;
            let plugins_dir = data_dir.join("plugins");
            let installed = if source.is_dir() {
                install_from_dir(&source, &plugins_dir)?
            } else {
                install_from_archive(&source, &plugins_dir)?
            };
            writeln!(
                out,
                "Installed {} v{} -> {}",
                installed.descriptor.id(),
                installed.descriptor.version(),
                installed.install_dir.display()
            )?;
        }
        PluginAction::Uninstall { id } => {
            let plugin_id: PluginId = id
                .parse()
                .map_err(|e: String| anyhow::anyhow!("invalid plugin id: {e}"))?;
            let data_dir = resolve_data_dir(args.data_dir)?;
            let removed = uninstall_plugin(
                &plugin_id,
                &data_dir.join("plugins"),
                Some(&data_dir.join("plugin-data")),
            )?;
            if removed {
                writeln!(out, "Uninstalled {plugin_id}")?;
            } else {
                writeln!(out, "Plugin {plugin_id} is not installed")?;
            }
        }
        PluginAction::List => {
            let data_dir = resolve_data_dir(args.data_dir)?;
            let runtime = Runtime::build(RuntimeConfig {
                plugins_dir: Some(data_dir.join("plugins")),
                plugin_data_dir: Some(data_dir.join("plugin-data")),
                ..RuntimeConfig::default()
            })?;
            for p in runtime.plugins() {
                writeln!(
                    out,
                    "{:<32} {:<10} {:<10} {:?}",
                    p.id,
                    p.version,
                    format!("{:?}", p.kind),
                    p.status
                )?;
            }
        }
        PluginAction::Exec {
            plugin_dirs,
            plugin_id,
            command_id,
            args_json,
        } => {
            let pid: PluginId = plugin_id
                .parse()
                .map_err(|e: String| anyhow::anyhow!("invalid plugin id: {e}"))?;
            let payload: serde_json::Value =
                serde_json::from_str(&args_json).context("invalid JSON arguments")?;
            let data_dir = resolve_data_dir(args.data_dir)?;
            let runtime = Runtime::build(RuntimeConfig {
                plugins_dir: Some(data_dir.join("plugins")),
                plugin_data_dir: Some(data_dir.join("plugin-data")),
                dev_plugin_dirs: plugin_dirs,
                ..RuntimeConfig::default()
            })?;
            let result = runtime
                .call_plugin_extension(&pid, "cliCommand", &command_id, &payload)
                .await?;
            writeln!(out, "{}", serde_json::to_string_pretty(&result)?)?;
        }
    }
    Ok(())
}

fn resolve_data_dir(override_dir: Option<PathBuf>) -> anyhow::Result<PathBuf> {
    override_dir
        .or_else(paths::default_data_dir)
        .context("cannot determine the data directory, pass --data-dir")
}

/// Logs go to stderr so that stdout carries only flow output. `RUST_LOG` overrides the level.
fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_ansi(output::use_color_stderr())
        .with_writer(std::io::stderr)
        .init();
}
