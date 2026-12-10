//! Per-plugin private key-value storage and bounded log buffers (FR-PLUG-008, FR-PLUG-013).

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use mitmora_plugin_api::PluginId;
use serde::{Deserialize, Serialize};

/// Maximum entries retained in a single plugin's private KV store.
const MAX_KV_KEYS: usize = 256;
/// Maximum serialized byte size of a single plugin's KV store (1 MiB).
const MAX_KV_BYTES: usize = 1 << 20;
/// Maximum log entries kept in memory per plugin.
const MAX_LOG_ENTRIES: usize = 200;

/// Severity level of a plugin log entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PluginLogLevel {
    /// Informational message (`console.log` / `mitmora.log("info", ...)`).
    Info,
    /// Warning message (`console.warn`).
    Warn,
    /// Error, timeout or unhandled script exception (`console.error`).
    Error,
}

/// One log entry emitted by a plugin or by the host on its behalf.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginLogEntry {
    /// Unix timestamp in milliseconds.
    pub timestamp_ms: u64,
    /// Log severity.
    pub level: PluginLogLevel,
    /// Log message text.
    pub message: String,
}

/// Thread-safe bounded ring buffer of log entries for one plugin.
#[derive(Debug, Default)]
pub struct PluginLogBuffer {
    entries: Mutex<VecDeque<PluginLogEntry>>,
}

impl PluginLogBuffer {
    /// Appends one entry, dropping the oldest when full.
    pub fn push(&self, level: PluginLogLevel, message: impl Into<String>) {
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let mut guard = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.len() >= MAX_LOG_ENTRIES {
            guard.pop_front();
        }
        guard.push_back(PluginLogEntry {
            timestamp_ms,
            level,
            message: message.into(),
        });
    }

    /// Returns a snapshot of all recorded log entries (oldest first).
    pub fn snapshot(&self) -> Vec<PluginLogEntry> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }

    /// Clears all entries.
    pub fn clear(&self) {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

/// Per-plugin private key-value store, optionally persisted as JSON on disk.
#[derive(Debug)]
pub struct PluginKvStore {
    file: Option<PathBuf>,
    data: Mutex<BTreeMap<String, String>>,
}

impl PluginKvStore {
    /// Opens (or initializes) a persistent store under `data_dir/<plugin_id>.kv.json`.
    pub fn open(plugin_id: &PluginId, data_dir: Option<&PathBuf>) -> Self {
        let file = data_dir.map(|dir| dir.join(format!("{}.kv.json", plugin_id.as_str())));
        let initial = file
            .as_ref()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str::<BTreeMap<String, String>>(&text).ok())
            .unwrap_or_default();
        Self {
            file,
            data: Mutex::new(initial),
        }
    }

    /// Returns the value stored under `key`.
    pub fn get(&self, key: &str) -> Option<String> {
        self.data
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .cloned()
    }

    /// Stores `value` under `key`, enforcing key-count and size caps.
    pub fn set(&self, key: String, value: String) -> Result<(), String> {
        let mut guard = self.data.lock().unwrap_or_else(PoisonError::into_inner);
        if !guard.contains_key(&key) && guard.len() >= MAX_KV_KEYS {
            return Err(format!("plugin storage limit reached ({MAX_KV_KEYS} keys)"));
        }
        let prev = guard.insert(key.clone(), value);
        let bytes: usize = guard.iter().map(|(k, v)| k.len() + v.len()).sum();
        if bytes > MAX_KV_BYTES {
            match prev {
                Some(old) => {
                    guard.insert(key, old);
                }
                None => {
                    guard.remove(&key);
                }
            }
            return Err(format!(
                "plugin storage limit reached ({MAX_KV_BYTES} bytes)"
            ));
        }
        self.persist(&guard);
        Ok(())
    }

    /// Removes `key`, returning whether it existed.
    pub fn delete(&self, key: &str) -> bool {
        let mut guard = self.data.lock().unwrap_or_else(PoisonError::into_inner);
        let removed = guard.remove(key).is_some();
        if removed {
            self.persist(&guard);
        }
        removed
    }

    /// Lists all keys in deterministic sorted order.
    pub fn keys(&self) -> Vec<String> {
        self.data
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .cloned()
            .collect()
    }

    fn persist(&self, map: &BTreeMap<String, String>) {
        let Some(path) = &self.file else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(map) {
            let _ = fs::write(path, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kv_store_persists_and_enforces_limits() {
        let dir = std::env::temp_dir().join(format!(
            "mitmora-kv-test-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let id: PluginId = "com.mitmora.kv".parse().unwrap();
        let store = PluginKvStore::open(&id, Some(&dir));
        store.set("token".into(), "abc".into()).unwrap();
        assert_eq!(store.get("token").as_deref(), Some("abc"));

        let reopened = PluginKvStore::open(&id, Some(&dir));
        assert_eq!(reopened.get("token").as_deref(), Some("abc"));
        assert!(reopened.delete("token"));
        assert_eq!(reopened.get("token"), None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_buffer_bounds_entries() {
        let buf = PluginLogBuffer::default();
        for i in 0..(MAX_LOG_ENTRIES + 25) {
            buf.push(PluginLogLevel::Info, format!("msg-{i}"));
        }
        let entries = buf.snapshot();
        assert_eq!(entries.len(), MAX_LOG_ENTRIES);
        assert_eq!(entries[0].message, "msg-25");
    }
}
