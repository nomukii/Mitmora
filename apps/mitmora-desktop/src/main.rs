//! The Mitmora desktop shell (layer L6).
//!
//! Starts the runtime and the local API, then shows the web UI in a native window with a
//! tray icon. Contains no business logic; the UI talks to the backend only through `/api/v1`.
//!
//! Placeholder until milestone M6, when the shell technology is chosen in ADR-0007. The
//! release executable is renamed to `Mitmora.exe` by the packaging step.
#![forbid(unsafe_code)]

fn main() {}
