//! Mitmora build and check tasks, run as `cargo xtask <command>`.
//!
//! All automation lives here in Rust instead of shell or PowerShell scripts so that it behaves
//! the same on developer machines and in CI.
#![forbid(unsafe_code)]

mod ci;
mod layers;
mod output;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Result, bail};

const USAGE: &str = "\
Usage: cargo xtask <command>

Commands:
  ci [--rust-only | --web-only]   Run all local checks (fmt, layers, clippy, test, deny, web)
  check-layers                    Check crate dependency directions (docs/ARCHITECTURE.md §4)
  help                            Show this message";

fn main() -> ExitCode {
    match dispatch(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            output::error(&format!("{err:#}"));
            ExitCode::FAILURE
        }
    }
}

fn dispatch(args: Vec<String>) -> Result<()> {
    let root = workspace_root();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["ci"] => ci::run(
            &root,
            ci::Scope {
                rust: true,
                web: true,
            },
        ),
        ["ci", "--rust-only"] => ci::run(
            &root,
            ci::Scope {
                rust: true,
                web: false,
            },
        ),
        ["ci", "--web-only"] => ci::run(
            &root,
            ci::Scope {
                rust: false,
                web: true,
            },
        ),
        ["check-layers"] => layers::run(&root),
        [] | ["help" | "-h" | "--help"] => {
            output::info(USAGE);
            Ok(())
        }
        _ => bail!("unknown arguments: {}\n\n{USAGE}", args.join(" ")),
    }
}

fn workspace_root() -> PathBuf {
    // xtask/Cargo.toml lives one level below the workspace root.
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir.parent().unwrap_or(manifest_dir).to_path_buf()
}
