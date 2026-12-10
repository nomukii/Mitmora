//! Data directory resolution and the one-time copy of the legacy portable layout (FR-SYS-008,
//! `docs/PACKAGING.md` §1).
//!
//! Every build keeps its data in the per-user profile (`%APPDATA%\Mitmora` on Windows,
//! `~/.mitmora` elsewhere), like other desktop apps, so moving or replacing the executable never
//! loses the CA or WireGuard keys. Builds before this change kept portable data next to the
//! executable in `mitmora-data`; [`import_legacy`] copies that folder once and never moves or
//! deletes it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Folder the legacy portable builds created next to the executable.
const LEGACY_DIR: &str = "mitmora-data";
/// Marker written into the data directory once the legacy folder was looked at.
const LEGACY_IMPORT_MARKER: &str = "legacy-import-done";

/// Resolved data paths used by desktop and CLI binaries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataPaths {
    /// Root data directory (holds CA files, `wireguard.conf` and recovery records).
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
    /// Builds all subpaths under `root`.
    pub fn from_root(root: PathBuf) -> Self {
        Self {
            plugins_dir: root.join("plugins"),
            plugin_data_dir: root.join("plugin-data"),
            proxy_restore_file: root.join("proxy-restore.json"),
            onboarding_marker: root.join("onboarding-done"),
            root,
        }
    }

    /// The `--data-dir` override if given, otherwise the per-user default.
    pub fn resolve(explicit_override: Option<PathBuf>) -> Option<Self> {
        explicit_override.or_else(default_root).map(Self::from_root)
    }
}

/// Default per-user data directory.
pub fn default_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("Mitmora"))
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".mitmora"))
    }
}

/// The data folder legacy portable builds kept next to `exe_path`.
pub fn legacy_portable_root(exe_path: &Path) -> Option<PathBuf> {
    exe_path.parent().map(|dir| dir.join(LEGACY_DIR))
}

/// What [`import_legacy`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyImport {
    /// The import already ran for this data directory, or there is no legacy folder.
    Nothing,
    /// This many files were copied; files already in the data directory were kept.
    Copied(usize),
}

/// Copies the legacy portable folder `legacy` into the data directory `root`, once.
///
/// Files that already exist in `root` are never overwritten, so a CA the user already trusts
/// stays in place. `legacy` itself is left untouched (copy, never move). Afterwards a marker in
/// `root` records that the import ran, so files the user deletes later are not brought back.
pub fn import_legacy(legacy: &Path, root: &Path) -> io::Result<LegacyImport> {
    let marker = root.join(LEGACY_IMPORT_MARKER);
    if marker.exists() || legacy == root {
        return Ok(LegacyImport::Nothing);
    }
    let copied = if legacy.is_dir() {
        copy_missing(legacy, root)?
    } else {
        0
    };
    fs::create_dir_all(root)?;
    fs::write(&marker, legacy.display().to_string())?;
    Ok(if copied == 0 {
        LegacyImport::Nothing
    } else {
        LegacyImport::Copied(copied)
    })
}

/// Recursively copies the files of `from` that are missing in `to`; returns how many.
fn copy_missing(from: &Path, to: &Path) -> io::Result<usize> {
    fs::create_dir_all(to)?;
    let mut copied = 0;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copied += copy_missing(&entry.path(), &target)?;
        } else if kind.is_file() && !target.exists() {
            fs::copy(entry.path(), &target)?;
            copied += 1;
        }
    }
    Ok(copied)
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
    fn data_paths_live_under_the_root() {
        let paths = DataPaths::from_root(PathBuf::from("/home/u/.mitmora"));
        assert_eq!(paths.plugins_dir, PathBuf::from("/home/u/.mitmora/plugins"));
        assert_eq!(
            paths.proxy_restore_file,
            PathBuf::from("/home/u/.mitmora/proxy-restore.json")
        );
    }

    #[test]
    fn explicit_override_wins_over_default() {
        let custom = PathBuf::from("/tmp/custom-mitmora");
        let paths = DataPaths::resolve(Some(custom.clone())).unwrap();
        assert_eq!(paths.root, custom);
    }

    #[test]
    fn legacy_root_is_next_to_the_executable() {
        let exe = PathBuf::from("/opt/tools/Mitmora.exe");
        assert_eq!(
            legacy_portable_root(&exe),
            Some(PathBuf::from("/opt/tools/mitmora-data"))
        );
    }

    #[test]
    fn legacy_import_copies_missing_files_keeps_existing_ones_and_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let (legacy, root) = (dir.path().join("legacy"), dir.path().join("root"));
        fs::create_dir_all(legacy.join("plugins/demo")).unwrap();
        fs::write(legacy.join("mitmproxy-ca.pem"), "old ca").unwrap();
        fs::write(legacy.join("wireguard.conf"), "wg").unwrap();
        fs::write(legacy.join("plugins/demo/plugin.json"), "{}").unwrap();
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("mitmproxy-ca.pem"), "trusted ca").unwrap();

        assert_eq!(
            import_legacy(&legacy, &root).unwrap(),
            LegacyImport::Copied(2)
        );

        let read = |path: PathBuf| fs::read_to_string(path).unwrap();
        assert_eq!(read(root.join("mitmproxy-ca.pem")), "trusted ca");
        assert_eq!(read(root.join("wireguard.conf")), "wg");
        assert_eq!(read(root.join("plugins/demo/plugin.json")), "{}");
        assert_eq!(read(legacy.join("mitmproxy-ca.pem")), "old ca");
    }

    #[test]
    fn legacy_import_runs_only_once() {
        let dir = tempfile::tempdir().unwrap();
        let (legacy, root) = (dir.path().join("legacy"), dir.path().join("root"));
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("wireguard.conf"), "wg").unwrap();
        assert_eq!(
            import_legacy(&legacy, &root).unwrap(),
            LegacyImport::Copied(1)
        );

        fs::remove_file(root.join("wireguard.conf")).unwrap();
        assert_eq!(
            import_legacy(&legacy, &root).unwrap(),
            LegacyImport::Nothing
        );
        assert!(!root.join("wireguard.conf").exists());
    }

    #[test]
    fn missing_legacy_folder_only_marks_the_import_done() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        let outcome = import_legacy(&dir.path().join("absent"), &root).unwrap();
        assert_eq!(outcome, LegacyImport::Nothing);
        assert!(root.join(LEGACY_IMPORT_MARKER).exists());
    }
}
