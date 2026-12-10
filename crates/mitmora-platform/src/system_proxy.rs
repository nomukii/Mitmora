//! OS system proxy configuration with crash-safe recovery record and upstream detection
//! (FR-SYS-001, FR-SYS-002, FR-MODE-004).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::PlatformError;

/// Default bypass list applied when Mitmora enables the Windows system proxy.
pub const DEFAULT_PROXY_BYPASS: &str = "localhost;127.*;10.*;172.16.*;192.168.*;<local>";

/// Snapshot of the operating system's HTTP/HTTPS proxy settings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemProxySnapshot {
    /// Whether the OS system proxy is currently enabled.
    pub enabled: bool,
    /// Proxy server string (e.g. `127.0.0.1:8080` or `http=127.0.0.1:8080;https=127.0.0.1:8080`).
    pub server: Option<String>,
    /// Bypass list (e.g. `localhost;127.*;<local>`).
    pub bypass: Option<String>,
}

/// Low-level OS system proxy backend (implemented for Windows registry + WinINet; mockable in
/// tests so tests never touch the host machine's real proxy settings).
pub trait SystemProxy: Send + Sync {
    /// Reads the current system proxy snapshot.
    fn current(&self) -> Result<SystemProxySnapshot, PlatformError>;

    /// Applies `snapshot` to the operating system and notifies running apps.
    fn apply(&self, snapshot: &SystemProxySnapshot) -> Result<(), PlatformError>;
}

impl SystemProxy for Box<dyn SystemProxy> {
    fn current(&self) -> Result<SystemProxySnapshot, PlatformError> {
        (**self).current()
    }

    fn apply(&self, snapshot: &SystemProxySnapshot) -> Result<(), PlatformError> {
        (**self).apply(snapshot)
    }
}

/// Extracts an upstream proxy URL (`http://host:port`) if `prior` was enabled and pointed to a
/// different proxy than `self_addr` (FR-MODE-004 automatic upstream chaining).
pub fn detect_existing_upstream(prior: &SystemProxySnapshot, self_addr: &str) -> Option<String> {
    if !prior.enabled {
        return None;
    }
    let raw = prior.server.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    // Windows `ProxyServer` may be `host:port` or `http=host:port;https=host:port`.
    let candidate = if raw.contains('=') {
        raw.split(';')
            .find_map(|part| {
                let (scheme, addr) = part.split_once('=')?;
                scheme
                    .trim()
                    .eq_ignore_ascii_case("http")
                    .then(|| addr.trim())
            })
            .or_else(|| {
                raw.split(';')
                    .next()
                    .and_then(|part| part.split_once('=').map(|(_, a)| a.trim()))
            })?
    } else {
        raw
    };
    let clean = candidate
        .strip_prefix("http://")
        .or_else(|| candidate.strip_prefix("https://"))
        .unwrap_or(candidate);
    if clean.eq_ignore_ascii_case(self_addr.trim()) {
        return None;
    }
    if candidate.contains("://") {
        Some(candidate.to_owned())
    } else {
        Some(format!("http://{clean}"))
    }
}

/// Wraps any [`SystemProxy`] backend with an atomic on-disk recovery file so abnormal exits
/// always restore the user's original system proxy settings on next startup (FR-SYS-002).
#[derive(Debug)]
pub struct ManagedSystemProxy<P> {
    backend: P,
    restore_file: PathBuf,
}

impl<P: SystemProxy> ManagedSystemProxy<P> {
    /// Creates a managed proxy controller storing its recovery snapshot at `restore_file`.
    pub fn new(backend: P, restore_file: PathBuf) -> Self {
        Self {
            backend,
            restore_file,
        }
    }

    /// Path to the recovery file.
    pub fn restore_file(&self) -> &Path {
        &self.restore_file
    }

    /// Reads the live OS proxy state.
    pub fn current(&self) -> Result<SystemProxySnapshot, PlatformError> {
        self.backend.current()
    }

    /// Whether Mitmora currently holds an active recovery record (meaning Mitmora enabled the
    /// system proxy and hasn't restored it yet).
    pub fn is_owned_by_mitmora(&self) -> bool {
        self.restore_file.is_file()
    }

    /// Saves the prior OS proxy snapshot to disk atomically (if not already saved), applies
    /// Mitmora's proxy `proxy_addr`, and returns any detected pre-existing upstream proxy URL.
    pub fn enable(&self, proxy_addr: &str, bypass: &str) -> Result<Option<String>, PlatformError> {
        let prior = self.backend.current()?;
        let upstream = detect_existing_upstream(&prior, proxy_addr);

        if !self.restore_file.is_file() {
            write_snapshot_atomic(&self.restore_file, &prior)?;
        }

        let next = SystemProxySnapshot {
            enabled: true,
            server: Some(proxy_addr.to_owned()),
            bypass: Some(bypass.to_owned()),
        };
        if let Err(err) = self.backend.apply(&next) {
            let _ = fs::remove_file(&self.restore_file);
            return Err(err);
        }
        Ok(upstream)
    }

    /// Restores the saved prior system proxy snapshot and removes the recovery record.
    /// Returns `true` if a saved snapshot was restored.
    pub fn disable(&self) -> Result<bool, PlatformError> {
        if !self.restore_file.is_file() {
            return Ok(false);
        }
        let text = fs::read_to_string(&self.restore_file)?;
        let prior: SystemProxySnapshot = serde_json::from_str(&text)
            .map_err(|e| PlatformError::SystemProxy(format!("corrupt restore record: {e}")))?;
        self.backend.apply(&prior)?;
        let _ = fs::remove_file(&self.restore_file);
        Ok(true)
    }

    /// Called on startup: if a recovery record was left behind by a crash or forced termination,
    /// restores the original system proxy immediately.
    pub fn recover_if_dirty(&self) -> Result<bool, PlatformError> {
        self.disable()
    }
}

fn write_snapshot_atomic(path: &Path, snapshot: &SystemProxySnapshot) -> Result<(), PlatformError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(snapshot)
        .map_err(|e| PlatformError::SystemProxy(e.to_string()))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Fallback implementation for unsupported operating systems.
#[derive(Debug, Default, Clone, Copy)]
pub struct UnsupportedSystemProxy;

impl SystemProxy for UnsupportedSystemProxy {
    fn current(&self) -> Result<SystemProxySnapshot, PlatformError> {
        Err(PlatformError::Unsupported)
    }

    fn apply(&self, _snapshot: &SystemProxySnapshot) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported)
    }
}

/// Returns the default OS [`SystemProxy`] backend for this platform.
pub fn default_system_proxy() -> Box<dyn SystemProxy> {
    #[cfg(windows)]
    {
        Box::new(WindowsSystemProxy)
    }
    #[cfg(not(windows))]
    {
        Box::new(UnsupportedSystemProxy)
    }
}

/// Windows HKCU `Internet Settings` + WinINet refresh backend.
#[cfg(windows)]
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsSystemProxy;

#[cfg(windows)]
impl WindowsSystemProxy {
    const SUBKEY: &'static str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";
}

#[cfg(windows)]
impl SystemProxy for WindowsSystemProxy {
    fn current(&self) -> Result<SystemProxySnapshot, PlatformError> {
        use winreg::RegKey;
        use winreg::enums::HKEY_CURRENT_USER;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey(Self::SUBKEY)
            .map_err(|e| PlatformError::SystemProxy(format!("open registry key: {e}")))?;
        let enable_val: u32 = key.get_value("ProxyEnable").unwrap_or(0);
        let server: Option<String> = key
            .get_value::<String, _>("ProxyServer")
            .ok()
            .filter(|s| !s.is_empty());
        let bypass: Option<String> = key
            .get_value::<String, _>("ProxyOverride")
            .ok()
            .filter(|s| !s.is_empty());
        Ok(SystemProxySnapshot {
            enabled: enable_val != 0,
            server,
            bypass,
        })
    }

    fn apply(&self, snapshot: &SystemProxySnapshot) -> Result<(), PlatformError> {
        use winreg::RegKey;
        use winreg::enums::HKEY_CURRENT_USER;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu
            .create_subkey(Self::SUBKEY)
            .map_err(|e| PlatformError::SystemProxy(format!("open registry key for write: {e}")))?;

        let enable_u32: u32 = if snapshot.enabled { 1 } else { 0 };
        key.set_value("ProxyEnable", &enable_u32)
            .map_err(|e| PlatformError::SystemProxy(format!("write ProxyEnable: {e}")))?;

        match &snapshot.server {
            Some(server) if !server.is_empty() => {
                key.set_value("ProxyServer", server)
                    .map_err(|e| PlatformError::SystemProxy(format!("write ProxyServer: {e}")))?;
            }
            _ => {
                let _ = key.delete_value("ProxyServer");
            }
        }
        match &snapshot.bypass {
            Some(bypass) if !bypass.is_empty() => {
                key.set_value("ProxyOverride", bypass)
                    .map_err(|e| PlatformError::SystemProxy(format!("write ProxyOverride: {e}")))?;
            }
            _ => {
                let _ = key.delete_value("ProxyOverride");
            }
        }

        notify_wininet_proxy_changed();
        Ok(())
    }
}

#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "WinINet InternetSetOptionW broadcast after HKCU proxy registry update"
)]
fn notify_wininet_proxy_changed() {
    use windows_sys::Win32::Networking::WinInet::{
        INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED, InternetSetOptionW,
    };
    // SAFETY: Passing NULL handle + NULL buffer with length 0 is the documented WinINet call
    // to broadcast that Internet Settings changed and refresh cached proxy configuration.
    unsafe {
        InternetSetOptionW(
            std::ptr::null_mut(),
            INTERNET_OPTION_SETTINGS_CHANGED,
            std::ptr::null(),
            0,
        );
        InternetSetOptionW(
            std::ptr::null_mut(),
            INTERNET_OPTION_REFRESH,
            std::ptr::null(),
            0,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[derive(Clone, Default)]
    struct FakeProxy(Arc<Mutex<SystemProxySnapshot>>);

    impl SystemProxy for FakeProxy {
        fn current(&self) -> Result<SystemProxySnapshot, PlatformError> {
            Ok(self.0.lock().unwrap().clone())
        }

        fn apply(&self, snapshot: &SystemProxySnapshot) -> Result<(), PlatformError> {
            *self.0.lock().unwrap() = snapshot.clone();
            Ok(())
        }
    }

    #[test]
    fn enable_detects_upstream_and_crash_recovery_restores_prior_proxy() {
        let fake = FakeProxy(Arc::new(Mutex::new(SystemProxySnapshot {
            enabled: true,
            server: Some("127.0.0.1:7890".into()),
            bypass: Some("localhost".into()),
        })));
        let restore = std::env::temp_dir().join(format!(
            "mitmora-proxy-restore-{}.json",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));

        let mgr = ManagedSystemProxy::new(fake.clone(), restore.clone());
        let detected = mgr.enable("127.0.0.1:8080", DEFAULT_PROXY_BYPASS).unwrap();
        assert_eq!(detected.as_deref(), Some("http://127.0.0.1:7890"));
        assert!(mgr.is_owned_by_mitmora());
        assert_eq!(
            fake.current().unwrap().server.as_deref(),
            Some("127.0.0.1:8080")
        );

        // Simulate a crash (drop mgr without calling disable), then recover on next startup.
        drop(mgr);
        let next_run = ManagedSystemProxy::new(fake.clone(), restore.clone());
        assert!(next_run.recover_if_dirty().unwrap());
        assert!(!next_run.is_owned_by_mitmora());
        let restored = fake.current().unwrap();
        assert!(restored.enabled);
        assert_eq!(restored.server.as_deref(), Some("127.0.0.1:7890"));
        assert_eq!(restored.bypass.as_deref(), Some("localhost"));
        let _ = fs::remove_file(&restore);
    }

    #[test]
    fn detect_upstream_handles_per_protocol_windows_syntax_and_ignores_self() {
        let multi = SystemProxySnapshot {
            enabled: true,
            server: Some("http=127.0.0.1:7890;https=127.0.0.1:7890".into()),
            bypass: None,
        };
        assert_eq!(
            detect_existing_upstream(&multi, "127.0.0.1:8080").as_deref(),
            Some("http://127.0.0.1:7890")
        );
        let self_only = SystemProxySnapshot {
            enabled: true,
            server: Some("127.0.0.1:8080".into()),
            bypass: None,
        };
        assert_eq!(detect_existing_upstream(&self_only, "127.0.0.1:8080"), None);
    }
}
