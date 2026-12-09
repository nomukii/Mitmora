//! The `mitmora` command-line binary (layer L6).
//!
//! Headless proxy similar to mitmdump. Parses arguments, initialises logging, builds the
//! runtime and runs it until Ctrl+C. Only assembly lives here.
#![forbid(unsafe_code)]

mod args;
mod output;
mod paths;

use anyhow::Context as _;
use clap::Parser as _;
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
        ca: CaSource::Directory {
            dir: data_dir,
            import_from: paths::mitmproxy_dir(),
        },
        console,
        ..RuntimeConfig::default()
    };
    let runtime = Runtime::build(config)?;
    let proxy = runtime.start().await?;
    tokio::signal::ctrl_c()
        .await
        .context("cannot listen for Ctrl+C")?;
    tracing::info!("shutting down");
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
