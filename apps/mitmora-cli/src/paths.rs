//! Default locations on disk for the CLI. The desktop app resolves its own data directory
//! through `DataPaths` in `mitmora-runtime`.

use std::env;
use std::path::PathBuf;

/// The data directory: `%APPDATA%\Mitmora` on Windows, `~/.mitmora` elsewhere.
pub(crate) fn default_data_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        env::var_os("APPDATA").map(|appdata| PathBuf::from(appdata).join("Mitmora"))
    } else {
        env::home_dir().map(|home| home.join(".mitmora"))
    }
}

/// mitmproxy's configuration directory, whose CA is imported on first start.
pub(crate) fn mitmproxy_dir() -> Option<PathBuf> {
    env::home_dir().map(|home| home.join(".mitmproxy"))
}
