//! The `mitmora` command-line binary (layer L6).
//!
//! Headless proxy similar to mitmdump, plus `mitmora plugin` subcommands for packing,
//! inspecting, installing, uninstalling and executing external plugins (FR-PLUG-010/015).
#![forbid(unsafe_code)]

mod args;
mod output;
mod paths;

use std::fs::File;
use std::io::{BufReader, Seek as _, Write as _};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context as _;
use clap::Parser as _;
use mitmora_mcp::McpPlugin;
use mitmora_runtime::{
    CaSource, ConsoleConfig, ConsoleDump, DataPaths, FlowFileFormat, FlowRecording, FlowService,
    InstallTrust, ModeService, OFFICIAL_PLUGIN_REPOSITORY, PluginId, PluginService, Runtime,
    RuntimeConfig, SystemService, default_cert_trust, inspect_archive, install_from_archive,
    install_from_dir, pack_plugin, read_mitm_flow, run_selftest, uninstall_plugin,
};

use crate::args::{
    CertAction, CertArgs, Cli, Command, PluginAction, PluginArgs, RunArgs, SelftestArgs,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    init_logging();
    match cli.command {
        Command::Run(args) => run(*args).await,
        Command::Plugin(args) => handle_plugin(args).await,
        Command::Cert(args) => handle_cert(args),
        Command::Selftest(args) => handle_selftest(args).await,
    }
}

async fn run(args: RunArgs) -> anyhow::Result<()> {
    let settings = args.into_settings()?;
    let mut input = settings
        .read_file
        .as_ref()
        .map(|path| {
            File::open(path)
                .map(BufReader::new)
                .with_context(|| format!("cannot open capture {}", path.display()))
        })
        .transpose()?;
    let recording = settings
        .write_file
        .as_ref()
        .map(|path| {
            FlowRecording::create(path)
                .map(Arc::new)
                .with_context(|| format!("cannot create capture {}", path.display()))
        })
        .transpose()?;
    if let Some(input) = &mut input {
        let console = ConsoleDump::new(settings.dump, output::flow_output());
        while let Some(flow) = read_mitm_flow(input).context("cannot read capture")? {
            console.echo_saved(&flow);
            if let Some(recording) = &recording {
                recording.add(&flow).context("cannot write capture")?;
            }
        }
        if settings.mcp.is_none() {
            return finish_recording(recording.as_deref());
        }
        input.rewind().context("cannot rewind capture")?;
    }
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
        recording: recording.clone(),
        ..RuntimeConfig::default()
    };
    let runtime = Arc::new(Runtime::build(config)?);
    let _bus_bridge = runtime.spawn_plugin_event_bridge();
    let _dev_watcher = runtime.spawn_dev_plugin_watcher(Duration::from_millis(300));
    if let Some(mut input) = input {
        runtime.read_flow_file(FlowFileFormat::Mitm, &mut input)?;
    } else {
        for spec in &runtime.options().mode {
            if let Err(err) = runtime.start_mode(spec).await {
                runtime.stop_all_modes().await;
                return Err(err.into());
            }
        }
    }
    let mcp = match settings.mcp {
        Some(mcp_cfg) => {
            let server = match mitmora_mcp::start_server(Arc::clone(&runtime), mcp_cfg).await {
                Ok(server) => server,
                Err(err) => {
                    runtime.stop_all_modes().await;
                    return Err(err.into());
                }
            };
            tracing::info!(
                endpoint = %server.endpoint_url(),
                read_only = server.is_read_only(),
                "MCP server ready"
            );
            if settings.mcp_show_config {
                writeln!(std::io::stdout(), "{}", server.client_config_json())
                    .context("cannot print MCP client configuration")?;
            }
            Some(server)
        }
        None => None,
    };
    let quit = tokio::signal::ctrl_c()
        .await
        .context("cannot listen for Ctrl+C");
    tracing::info!("shutting down");
    if let Some(mcp) = mcp {
        mcp.shutdown().await;
    }
    runtime.stop_all_modes().await;
    finish_recording(recording.as_deref())?;
    quit
}

fn finish_recording(recording: Option<&FlowRecording>) -> anyhow::Result<()> {
    if let Some(recording) = recording {
        recording.finish().context("cannot finish capture")?;
    }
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
                let trust = if inspect_archive(&source)?.descriptor.id().is_official() {
                    Runtime::verify_official_plugin_archive(&source, OFFICIAL_PLUGIN_REPOSITORY)
                        .map_err(|error| anyhow::anyhow!(error.message))?;
                    InstallTrust::VerifiedOfficial
                } else {
                    InstallTrust::ThirdParty
                };
                install_from_archive(&source, &plugins_dir, trust)?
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

fn handle_cert(args: CertArgs) -> anyhow::Result<()> {
    let mut out = std::io::stdout();
    let data_dir = resolve_data_dir(args.data_dir)?;
    let runtime = Runtime::build(RuntimeConfig {
        ca: CaSource::Directory {
            dir: data_dir.clone(),
            import_from: paths::mitmproxy_dir(),
        },
        cert_trust: default_cert_trust(),
        ..RuntimeConfig::default()
    })?;
    match args.action {
        CertAction::Status => {
            writeln!(out, "CA directory: {}", data_dir.display())?;
            writeln!(
                out,
                "PEM:  {}",
                data_dir.join("mitmproxy-ca-cert.pem").display()
            )?;
            writeln!(
                out,
                "CER:  {}",
                data_dir.join("mitmproxy-ca-cert.cer").display()
            )?;
            writeln!(
                out,
                "P12:  {}",
                data_dir.join("mitmproxy-ca-cert.p12").display()
            )?;
            writeln!(out, "Trust status: {:?}", runtime.cert_trust_status())?;
        }
        CertAction::Path => {
            writeln!(out, "{}", data_dir.display())?;
        }
        CertAction::Export { output, format } => {
            let fmt = format
                .or_else(|| {
                    output
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(str::to_ascii_lowercase)
                })
                .unwrap_or_else(|| "pem".to_owned());
            let bytes = match fmt.as_str() {
                "pem" | "cer" => runtime.ca_certificate_pem().into_bytes(),
                "p12" | "pfx" => runtime.ca_certificate_p12()?,
                other => {
                    anyhow::bail!("unsupported certificate format `{other}` (use pem, cer, p12)")
                }
            };
            if let Some(parent) = output.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&output, bytes)?;
            writeln!(out, "Exported CA ({fmt}) -> {}", output.display())?;
        }
        CertAction::Install => {
            runtime.install_ca_cert()?;
            writeln!(
                out,
                "Installed Mitmora CA into current user's trusted root store."
            )?;
        }
        CertAction::Uninstall => {
            let removed = runtime.uninstall_ca_cert()?;
            if removed {
                writeln!(
                    out,
                    "Removed Mitmora CA from current user's trusted root store."
                )?;
            } else {
                writeln!(
                    out,
                    "Mitmora CA was not installed in the trusted root store."
                )?;
            }
        }
    }
    Ok(())
}

async fn handle_selftest(args: SelftestArgs) -> anyhow::Result<()> {
    let mut out = std::io::stdout();
    let (ca, data_paths) = match args.data_dir {
        Some(dir) => (
            CaSource::Directory {
                dir: dir.clone(),
                import_from: None,
            },
            DataPaths::resolve(Some(dir)),
        ),
        None => (CaSource::Ephemeral, None),
    };
    let report = run_selftest(ca, data_paths.as_ref()).await;
    for check in &report.checks {
        let tag = if check.ok { "PASS" } else { "FAIL" };
        writeln!(out, "[{tag}] {:<18} {}", check.name, check.detail)?;
    }
    if !report.passed {
        anyhow::bail!("selftest failed");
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
