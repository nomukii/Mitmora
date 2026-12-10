//! Single-instance lock and window-activation signaling (FR-SYS-004).
//!
//! On Windows, acquires a named Win32 mutex and creates a companion named event so a second
//! launch can wake and focus the existing window before exiting cleanly. On Unix, uses an
//! exclusive lock file in the temp directory.

use crate::PlatformError;

/// Result of attempting to acquire the application's single-instance lock.
#[derive(Debug)]
pub enum SingleInstanceOutcome {
    /// This process is the primary running instance; keep the guard alive until exit.
    Primary(SingleInstanceGuard),
    /// Another instance is already running (and was signaled to activate its window).
    AlreadyRunning,
}

/// Keeps the OS single-instance lock alive until dropped.
#[derive(Debug)]
pub struct SingleInstanceGuard {
    #[cfg(windows)]
    mutex: *mut core::ffi::c_void,
    #[cfg(windows)]
    activate_event: *mut core::ffi::c_void,
    #[cfg(not(windows))]
    lock_file: std::path::PathBuf,
}

#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "Win32 HANDLEs owned by SingleInstanceGuard are safe to send across threads"
)]
// SAFETY: Win32 kernel mutex/event handles are owned exclusively by this guard and only closed
// on Drop or polled via thread-safe `WaitForSingleObject`.
unsafe impl Send for SingleInstanceGuard {}
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "WaitForSingleObject on an event HANDLE is thread-safe"
)]
// SAFETY: Read-only polling of an event handle via `WaitForSingleObject` is thread-safe.
unsafe impl Sync for SingleInstanceGuard {}

impl SingleInstanceGuard {
    /// Acquires a single-instance guard under `name` (e.g. `"Mitmora.Desktop.SingleInstance"`).
    /// If another instance already holds `name`, signals it to activate and returns
    /// [`SingleInstanceOutcome::AlreadyRunning`].
    pub fn acquire(name: &str) -> Result<SingleInstanceOutcome, PlatformError> {
        #[cfg(windows)]
        {
            acquire_windows(name)
        }
        #[cfg(not(windows))]
        {
            acquire_unix(name)
        }
    }

    /// Non-blocking check returning `true` if a secondary launch signaled this instance to
    /// bring its window to the foreground (resets the signal).
    #[cfg_attr(
        windows,
        expect(
            unsafe_code,
            reason = "Win32 WaitForSingleObject non-blocking event poll"
        )
    )]
    pub fn take_activation_signal(&self) -> bool {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
            use windows_sys::Win32::System::Threading::WaitForSingleObject;
            if self.activate_event.is_null() {
                return false;
            }
            // SAFETY: `self.activate_event` is an open auto-reset Win32 event handle; timeout 0
            // performs a non-blocking poll and resets it if signaled.
            unsafe { WaitForSingleObject(self.activate_event, 0) == WAIT_OBJECT_0 }
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
}

impl Drop for SingleInstanceGuard {
    #[cfg_attr(
        windows,
        expect(unsafe_code, reason = "Win32 CloseHandle on owned mutex and event")
    )]
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::CloseHandle;
            // SAFETY: Both handles were created by `CreateMutexW`/`CreateEventW` and are closed
            // exactly once on Drop.
            unsafe {
                if !self.activate_event.is_null() {
                    CloseHandle(self.activate_event);
                }
                if !self.mutex.is_null() {
                    CloseHandle(self.mutex);
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = std::fs::remove_file(&self.lock_file);
        }
    }
}

#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "Win32 CreateMutexW/CreateEventW/OpenEventW/SetEvent for single-instance lock"
)]
fn acquire_windows(name: &str) -> Result<SingleInstanceOutcome, PlatformError> {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, OpenEventW, SetEvent,
    };

    let mutex_name: Vec<u16> = format!("Local\\{name}\0").encode_utf16().collect();
    let event_name: Vec<u16> = format!("Local\\{name}.Activate\0").encode_utf16().collect();

    // SAFETY: `mutex_name` is a valid NUL-terminated UTF-16 string.
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr()) };
    if mutex.is_null() {
        return Err(PlatformError::SingleInstance(format!(
            "CreateMutexW failed: {}",
            std::io::Error::last_os_error()
        )));
    }
    // SAFETY: `GetLastError` reads the thread-local Win32 error set immediately by `CreateMutexW`.
    let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already {
        // Signal the primary instance's activation event, then close our handles.
        // SAFETY: `event_name` is NUL-terminated UTF-16; returned handle is closed if non-null.
        unsafe {
            let ev = OpenEventW(EVENT_MODIFY_STATE, 0, event_name.as_ptr());
            if !ev.is_null() {
                SetEvent(ev);
                CloseHandle(ev);
            }
            CloseHandle(mutex);
        }
        return Ok(SingleInstanceOutcome::AlreadyRunning);
    }

    // Create an auto-reset (bManualReset = 0) initially non-signaled activation event.
    // SAFETY: `event_name` is NUL-terminated UTF-16.
    let activate_event = unsafe { CreateEventW(std::ptr::null(), 0, 0, event_name.as_ptr()) };
    Ok(SingleInstanceOutcome::Primary(SingleInstanceGuard {
        mutex,
        activate_event,
    }))
}

#[cfg(not(windows))]
fn acquire_unix(name: &str) -> Result<SingleInstanceOutcome, PlatformError> {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let lock_file = std::env::temp_dir().join(format!("{safe}.lock"));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_file)
    {
        Ok(_) => Ok(SingleInstanceOutcome::Primary(SingleInstanceGuard {
            lock_file,
        })),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Ok(SingleInstanceOutcome::AlreadyRunning)
        }
        Err(e) => Err(PlatformError::Io(e)),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[test]
    fn second_instance_detects_primary_and_signals_activation() {
        let unique = format!(
            "Mitmora.Test.SingleInstance.{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let SingleInstanceOutcome::Primary(primary) =
            SingleInstanceGuard::acquire(&unique).unwrap()
        else {
            panic!("first acquire must be primary");
        };
        assert!(!primary.take_activation_signal());

        let second = SingleInstanceGuard::acquire(&unique).unwrap();
        assert!(matches!(second, SingleInstanceOutcome::AlreadyRunning));

        #[cfg(windows)]
        {
            assert!(primary.take_activation_signal());
            assert!(!primary.take_activation_signal());
        }

        drop(primary);
        let after_drop = SingleInstanceGuard::acquire(&unique).unwrap();
        assert!(matches!(after_drop, SingleInstanceOutcome::Primary(_)));
    }
}
