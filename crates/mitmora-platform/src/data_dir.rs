//! Portable vs installed data directory resolution (FR-SYS-008, `docs/PACKAGING.md` §1).

use std::path::{Path, PathBuf};

/// Whether Mitmora stores data alongside the executable (portable) or in the OS profile folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataMode {
    /// Standard installed layout (`%APPDATA%\Mitmora` on Windows, `~/.mitmora` on Unix).
    Installed,
    /// Portable single-exe layout (`<exe_dir>\mitmora-data`).
    Portable,
}

/// Resolved data paths used by desktop and CLI binaries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataPaths {
    /// Active storage mode.
    pub mode: DataMode,
    /// Root data directory (holds CA files and recovery records).
    pub root: PathBuf,
    /// Managed external plugins directory (`<root>/plugins`).
    pub plugins_dir: PathBuf,
    /// Per-plugin KV storage directory (`<root>/plugin-data`).
    pub plugin_data_dir: PathBuf,
    /// Atomic system-proxy recovery record (`<root>/proxy-restore.json`).
    pub proxy_restore_file: PathBuf,
    /// First-run onboarding completion marker (`<root>/onboarding-done`).
    pub onboarding_marker: PathBuf,
}

impl DataPaths {
    /// Builds all subpaths under `root` for `mode`.
    pub fn from_root(mode: DataMode, root: PathBuf) -> Self {
        Self {
            mode,
            plugins_dir: root.join("plugins"),
            plugin_data_dir: root.join("plugin-data"),
            proxy_restore_file: root.join("proxy-restore.json"),
            onboarding_marker: root.join("onboarding-done"),
            root,
        }
    }

    /// Resolves data paths from the compile-time `portable` flag, executable path and optional
    /// `--data-dir` override.
    pub fn resolve(
        portable_build: bool,
        exe_path: Option<&Path>,
        explicit_override: Option<PathBuf>,
    ) -> Option<Self> {
        if let Some(dir) = explicit_override {
            let mode = if portable_build {
                DataMode::Portable
            } else {
                DataMode::Installed
            };
            return Some(Self::from_root(mode, dir));
        }
        if portable_build {
            let exe_dir = exe_path.and_then(Path::parent)?;
            return Some(Self::from_root(
                DataMode::Portable,
                exe_dir.join("mitmora-data"),
            ));
        }
        default_installed_root().map(|root| Self::from_root(DataMode::Installed, root))
    }

    /// Resolves using `std::env::current_exe()`.
    pub fn resolve_current(
        portable_build: bool,
        explicit_override: Option<PathBuf>,
    ) -> Option<Self> {
        let exe = std::env::current_exe().ok();
        Self::resolve(portable_build, exe.as_deref(), explicit_override)
    }
}

/// Default per-user configuration directory when not running in portable mode.
pub fn default_installed_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("Mitmora"))
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".mitmora"))
    }
}

/// Default mitmproxy directory (`~/.mitmproxy`) for optional one-time CA import.
pub fn mitmproxy_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mitmproxy"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_mode_stores_data_next_to_executable() {
        let exe = PathBuf::from("/opt/tools/mitmora-desktop.exe");
        let paths = DataPaths::resolve(true, Some(&exe), None).unwrap();
        assert_eq!(paths.mode, DataMode::Portable);
        assert_eq!(paths.root, PathBuf::from("/opt/tools/mitmora-data"));
        assert_eq!(
            paths.plugins_dir,
            PathBuf::from("/opt/tools/mitmora-data/plugins")
        );
        assert_eq!(
            paths.proxy_restore_file,
            PathBuf::from("/opt/tools/mitmora-data/proxy-restore.json")
        );
    }

    #[test]
    fn explicit_override_wins_over_default() {
        let custom = PathBuf::from("/tmp/custom-mitmora");
        let paths = DataPaths::resolve(false, None, Some(custom.clone())).unwrap();
        assert_eq!(paths.mode, DataMode::Installed);
        assert_eq!(paths.root, custom);
    }
}
