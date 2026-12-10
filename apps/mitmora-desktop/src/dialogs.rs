//! Native file dialogs for HAR export and import, shown on a worker thread so the UI keeps
//! drawing while the dialog is open.

use std::path::PathBuf;

use mitmora_ui::{FileDialogRequest, PickedFiles};

/// Whether this build can show native file dialogs.
pub(crate) const AVAILABLE: bool = cfg!(windows);

/// Shows the dialog for `request` and reports the chosen paths (empty when cancelled).
pub(crate) fn pick(request: FileDialogRequest, done: PickedFiles) {
    let spawned = std::thread::Builder::new()
        .name("mitmora-file-dialog".into())
        .spawn(move || done(show(request)));
    if let Err(error) = spawned {
        tracing::warn!(%error, "could not start the file dialog thread");
    }
}

#[cfg(windows)]
fn show(request: FileDialogRequest) -> Vec<PathBuf> {
    let dialog = rfd::FileDialog::new().add_filter("HAR", &["har"]);
    match request {
        FileDialogRequest::SaveHar { file_name } => dialog
            .set_file_name(file_name)
            .save_file()
            .into_iter()
            .collect(),
        FileDialogRequest::OpenHar => dialog.pick_files().unwrap_or_default(),
    }
}

#[cfg(not(windows))]
fn show(_request: FileDialogRequest) -> Vec<PathBuf> {
    Vec::new()
}
