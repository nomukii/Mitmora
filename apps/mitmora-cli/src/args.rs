//! Command-line arguments. Flag names follow mitmdump where one exists.

use anyhow::{Context as _, bail};
use clap::{Args, Parser, Subcommand};
use mitmora_runtime::{DumpOptions, Options};

/// Mitmora: an intercepting HTTP(S) proxy.
#[derive(Debug, Parser)]
#[command(name = "mitmora", version, about)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Run the proxy without a user interface and print flows (like mitmdump).
    Run(RunArgs),
}

#[derive(Debug, Args)]
pub(crate) struct RunArgs {
    /// Proxy mode; only `regular` is available in this version.
    #[arg(short = 'm', long = "mode", value_name = "MODE")]
    mode: Vec<String>,
    /// Address to listen on, as HOST:PORT (default 127.0.0.1:8080).
    #[arg(long, value_name = "HOST:PORT")]
    listen: Option<String>,
    /// Address to bind to.
    #[arg(long, value_name = "HOST")]
    listen_host: Option<String>,
    /// Port to listen on.
    #[arg(short = 'p', long, value_name = "PORT")]
    listen_port: Option<u16>,
    /// Set an option, e.g. `--set body_size_limit=10m`. May be repeated.
    #[arg(short = 's', long = "set", value_name = "OPTION=VALUE")]
    set: Vec<String>,
    /// Output detail: 0 silent, 1 summary, 2 with headers, 3 with bodies.
    #[arg(long, value_name = "LEVEL", value_parser = clap::value_parser!(u8).range(0..=4))]
    flow_detail: Option<u8>,
    /// Do not print flows (same as `--flow-detail 0`).
    #[arg(short = 'q', long)]
    quiet: bool,
    /// Use the Host header for URLs in the output.
    #[arg(long)]
    showhost: bool,
}

/// Everything `run` needs, resolved from the arguments.
#[derive(Debug)]
pub(crate) struct Settings {
    pub(crate) options: Options,
    pub(crate) dump: DumpOptions,
}

impl RunArgs {
    /// Applies `--set` first, then the dedicated flags, which win.
    pub(crate) fn into_settings(self) -> anyhow::Result<Settings> {
        let mut options = Options::default();
        let mut dump = DumpOptions {
            color: crate::output::use_color_stdout(),
            ..DumpOptions::default()
        };
        for assignment in &self.set {
            let (name, value) = assignment
                .split_once('=')
                .with_context(|| format!("--set expects OPTION=VALUE, got {assignment:?}"))?;
            match name {
                "flow_detail" => dump.flow_detail = value.parse().context("invalid flow_detail")?,
                "showhost" => dump.showhost = value.parse().context("invalid showhost")?,
                _ => options.set_from_str(name, value)?,
            }
        }
        if !self.mode.is_empty() {
            options.mode = self.mode;
        }
        if let Some(listen) = &self.listen {
            (options.listen_host, options.listen_port) = parse_listen(listen)?;
        }
        if let Some(host) = self.listen_host {
            options.listen_host = host;
        }
        if let Some(port) = self.listen_port {
            options.listen_port = port;
        }
        if let Some(level) = self.flow_detail {
            dump.flow_detail = level;
        }
        if self.quiet {
            dump.flow_detail = 0;
        }
        dump.showhost |= self.showhost;
        Ok(Settings { options, dump })
    }
}

/// Parses `HOST:PORT`, `[IPV6]:PORT` or `:PORT` (all interfaces).
fn parse_listen(listen: &str) -> anyhow::Result<(String, u16)> {
    let Some((host, port)) = listen.rsplit_once(':') else {
        bail!("--listen expects HOST:PORT, got {listen:?}");
    };
    let port = port
        .parse()
        .with_context(|| format!("invalid port in --listen {listen:?}"))?;
    let host = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    let host = if host.is_empty() { "0.0.0.0" } else { host };
    Ok((host.to_owned(), port))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(args: &[&str]) -> anyhow::Result<Settings> {
        let mut argv = vec!["mitmora", "run"];
        argv.extend_from_slice(args);
        let Command::Run(run) = Cli::try_parse_from(argv)?.command;
        run.into_settings()
    }

    #[test]
    fn defaults_listen_on_loopback_8080() {
        let settings = settings(&[]).unwrap();
        assert_eq!(
            (
                settings.options.listen_host.as_str(),
                settings.options.listen_port
            ),
            ("127.0.0.1", 8080)
        );
        assert_eq!(settings.dump.flow_detail, 1);
    }

    #[test]
    fn flags_override_set_options() {
        let settings = settings(&[
            "--set",
            "listen_port=1",
            "-p",
            "2",
            "--set",
            "flow_detail=3",
            "-q",
        ])
        .unwrap();
        assert_eq!(settings.options.listen_port, 2);
        assert_eq!(settings.dump.flow_detail, 0);
    }

    #[test]
    fn listen_accepts_ipv6_and_empty_host() {
        assert_eq!(
            parse_listen("[::1]:9000").unwrap(),
            ("::1".to_owned(), 9000)
        );
        assert_eq!(parse_listen(":9000").unwrap(), ("0.0.0.0".to_owned(), 9000));
        assert!(parse_listen("9000").is_err());
    }

    #[test]
    fn unknown_set_option_is_an_error() {
        assert!(settings(&["--set", "nope=1"]).is_err());
        assert!(settings(&["--set", "novalue"]).is_err());
    }
}
