//! `cargo xtask ci`: the full local check that must pass before claiming a change is done.
//!
//! Mirrors `.github/workflows/ci.yml`: formatting, layering, clippy, tests, cargo-deny and the
//! frontend checks.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::{layers, output};

/// Which parts of the check to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Scope {
    pub(crate) rust: bool,
    pub(crate) web: bool,
}

/// Runs every check in `scope`, stopping at the first failure.
pub(crate) fn run(root: &Path, scope: Scope) -> Result<()> {
    if scope.rust {
        rust(root)?;
    }
    if scope.web {
        web(root)?;
    }
    output::info("\nci: all checks passed");
    Ok(())
}

fn rust(root: &Path) -> Result<()> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    exec(root, &cargo, &["fmt", "--all", "--check"])?;
    output::step("check-layers");
    layers::run(root)?;
    exec(
        root,
        &cargo,
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--all-features",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    exec(
        root,
        &cargo,
        &["test", "--workspace", "--all-features", "--locked"],
    )?;
    let deny_installed = Command::new(&cargo)
        .args(["deny", "--version"])
        .output()
        .is_ok_and(|out| out.status.success());
    if !deny_installed {
        bail!("cargo-deny is not installed: run `cargo install cargo-deny --locked`");
    }
    exec(root, &cargo, &["deny", "check"])
}

fn web(root: &Path) -> Result<()> {
    let pnpm = if cfg!(windows) { "pnpm.cmd" } else { "pnpm" };
    exec(root, pnpm, &["-C", "web", "install", "--frozen-lockfile"])?;
    for script in ["lint", "format:check", "typecheck", "test", "build"] {
        exec(root, pnpm, &["-C", "web", "run", script])?;
    }
    Ok(())
}

fn exec(root: &Path, program: &str, args: &[&str]) -> Result<()> {
    output::step(&format!("{program} {}", args.join(" ")));
    let status = Command::new(program)
        .current_dir(root)
        .args(args)
        .status()
        .with_context(|| format!("failed to start `{program}`"))?;
    if !status.success() {
        bail!("`{program} {}` failed with {status}", args.join(" "));
    }
    Ok(())
}
