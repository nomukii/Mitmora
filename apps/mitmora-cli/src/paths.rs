//! Default locations on disk. Portable builds (data next to the executable) arrive in M7.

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
