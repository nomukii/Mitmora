//! The `mitmora` command-line binary (layer L6).
//!
//! Headless proxy similar to mitmdump. Parses arguments, initialises logging, builds the
//! runtime and runs it until Ctrl+C. Only assembly lives here.
#![forbid(unsafe_code)]

mod args;
mod output;
mod paths;

use std::sync::Arc;

use anyhow::Context as _;
use clap::Parser as _;
use mitmora_mcp::McpPlugin;
use mitmora_runtime::{CaSource, ConsoleConfig, Runtime, RuntimeConfig};

use crate::args::{Cli, Command, RunArgs};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    init_logging();
    match cli.command {
        Command::Run(args) => run(args).await,
    }
}

async fn run(args: RunArgs) -> anyhow::Result<()> {
    let settings = args.into_settings()?;
    let console = (settings.dump.flow_detail > 0).then(|| ConsoleConfig {
        options: settings.dump,
        output: output::flow_output(),
    });
    let data_dir = settings
        .data_dir
        .or_else(paths::default_data_dir)
        .context("cannot determine the data directory, pass --data-dir")?;
    let config = RuntimeConfig {
        options: settings.options,
        rules: settings.rules,
        plugins: vec![Arc::new(McpPlugin)],
        ca: CaSource::Directory {
            dir: data_dir,
            import_from: paths::mitmproxy_dir(),
        },
        console,
        ..RuntimeConfig::default()
    };
    let runtime = Arc::new(Runtime::build(config)?);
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
