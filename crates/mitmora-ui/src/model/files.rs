//! HAR export and import from the Flows page (FR-FILE-002, FR-FILE-003).
//!
//! The view-model never opens a dialog itself: it queues a [`FileDialogRequest`] that the
//! app shell hands to the desktop host, and receives the chosen path back through a
//! channel. Reading and writing the file then runs on a blocking worker, and the result is
//! collected by [`AppViewModel::poll_file_tasks`], so the UI thread never waits on disk.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc;

use mitmora_model::FlowId;
use mitmora_runtime::{FlowFileImportSummary, FlowService, ServiceError};
use tokio::sync::oneshot;

use crate::model::AppViewModel;

/// Which flows a HAR export contains.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarScope {
    /// The selected rows.
    Selected,
    /// Every row passing the current filters.
    Filtered,
    /// Every captured flow.
    All,
}

impl HarScope {
    /// Export scopes in menu order.
    pub const ALL: [Self; 3] = [Self::Selected, Self::Filtered, Self::All];

    /// Fluent label key (takes a `count` argument).
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Selected => "har-export-selected",
            Self::Filtered => "har-export-filtered",
            Self::All => "har-export-all",
        }
    }
}

/// A native file dialog the app shell should show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDialogRequest {
    /// Choose where to save a HAR file.
    SaveHar {
        /// Suggested file name.
        file_name: String,
    },
    /// Choose one or more HAR files to import.
    OpenHar,
}

/// What a picked path is used for.
#[derive(Debug)]
enum Pending {
    Export(Vec<FlowId>),
    Import,
}

/// Finished background file work.
#[derive(Debug)]
enum Outcome {
    Exported(Result<usize, ServiceError>),
    Imported(Vec<Result<FlowFileImportSummary, ServiceError>>),
}

/// Callback reporting the paths picked in a file dialog (empty when cancelled).
pub type PickedFiles = Box<dyn FnOnce(Vec<PathBuf>) + Send>;

/// HAR dialog and background task state.
#[derive(Debug)]
pub struct FileTasks {
    /// Whether the desktop host can show file dialogs (set by the app shell).
    pub dialogs_available: bool,
    dialog: Option<FileDialogRequest>,
    pending: Option<Pending>,
    picked_tx: mpsc::Sender<Vec<PathBuf>>,
    picked_rx: mpsc::Receiver<Vec<PathBuf>>,
    task: Option<oneshot::Receiver<Outcome>>,
}

impl Default for FileTasks {
    fn default() -> Self {
        let (picked_tx, picked_rx) = mpsc::channel();
        Self {
            dialogs_available: false,
            dialog: None,
            pending: None,
            picked_tx,
            picked_rx,
            task: None,
        }
    }
}

impl FileTasks {
    /// Whether a dialog is open or file work is running.
    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.task.is_some()
    }

    /// Takes the dialog request queued since the last frame, with the callback that reports
    /// the picked paths (empty when cancelled) back to the view-model.
    pub fn take_dialog(&mut self) -> Option<(FileDialogRequest, PickedFiles)> {
        let request = self.dialog.take()?;
        let tx = self.picked_tx.clone();
        // A failed send means the UI is gone; there is nobody left to tell.
        Some((request, Box::new(move |paths| drop(tx.send(paths)))))
    }
}

impl AppViewModel {
    /// Number of flows a HAR export with `scope` would write.
    pub fn har_scope_count(&self, scope: HarScope) -> usize {
        match scope {
            HarScope::Selected => self.selection.len(),
            HarScope::Filtered => self.visible.len(),
            HarScope::All => self.rows.len(),
        }
    }

    fn har_scope_ids(&self, scope: HarScope) -> Vec<FlowId> {
        let visible = self.visible.iter().filter_map(|&idx| self.rows.get(idx));
        match scope {
            HarScope::Selected => self.selection.ordered(visible.map(|row| row.id)),
            HarScope::Filtered => visible.map(|row| row.id).collect(),
            HarScope::All => self.rows.iter().map(|row| row.id).collect(),
        }
    }

    /// Asks for a save location and then exports the flows in `scope` as HAR.
    pub fn request_har_export(&mut self, scope: HarScope) {
        let ids = self.har_scope_ids(scope);
        if ids.is_empty() || self.files.busy() {
            return;
        }
        let stamp = time_stamp(self.rows.iter().map(|row| row.timestamp_created));
        self.files.pending = Some(Pending::Export(ids));
        self.files.dialog = Some(FileDialogRequest::SaveHar {
            file_name: format!("mitmora-{stamp}.har"),
        });
    }

    /// Asks for HAR files to import.
    pub fn request_har_import(&mut self) {
        if self.files.busy() {
            return;
        }
        self.files.pending = Some(Pending::Import);
        self.files.dialog = Some(FileDialogRequest::OpenHar);
    }

    /// Imports HAR files dropped onto the window (non-HAR files are ignored).
    pub fn import_dropped_files(&mut self, paths: Vec<PathBuf>) {
        let paths: Vec<PathBuf> = paths
            .into_iter()
            .filter(|path| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("har"))
            })
            .collect();
        if paths.is_empty() {
            return;
        }
        if self.files.busy() {
            self.status_toast = Some(self.i18n.t("har-busy"));
            return;
        }
        self.spawn_file_task(Pending::Import, paths);
    }

    /// Starts work for picked paths and collects finished work. Returns `true` if state
    /// changed.
    pub fn poll_file_tasks(&mut self) -> bool {
        let mut changed = false;
        while let Ok(paths) = self.files.picked_rx.try_recv() {
            changed = true;
            match self.files.pending.take() {
                Some(pending) if !paths.is_empty() => self.spawn_file_task(pending, paths),
                _ => {}
            }
        }
        let Some(task) = self.files.task.as_mut() else {
            return changed;
        };
        let outcome = match task.try_recv() {
            Err(oneshot::error::TryRecvError::Empty) => return changed,
            Ok(outcome) => outcome,
            Err(oneshot::error::TryRecvError::Closed) => Outcome::Exported(Err(ServiceError::new(
                "har_task_cancelled",
                "file task ended without a result",
            ))),
        };
        self.files.task = None;
        self.report_file_outcome(outcome);
        true
    }

    fn spawn_file_task(&mut self, pending: Pending, paths: Vec<PathBuf>) {
        let runtime = Arc::clone(self.runtime());
        let work = move || match pending {
            Pending::Export(ids) => Outcome::Exported(match paths.first() {
                Some(path) => runtime.export_har(&ids, path),
                None => Ok(0),
            }),
            Pending::Import => {
                Outcome::Imported(paths.iter().map(|path| runtime.import_har(path)).collect())
            }
        };
        let (tx, rx) = oneshot::channel();
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => {
                handle.spawn_blocking(move || drop(tx.send(work())));
            }
            Err(_) => drop(tx.send(work())),
        }
        self.files.task = Some(rx);
        self.poll_file_tasks();
    }

    fn report_file_outcome(&mut self, outcome: Outcome) {
        let toast = match outcome {
            Outcome::Exported(Ok(count)) => {
                self.i18n.t_with("har-exported", &[("count", count as i64)])
            }
            Outcome::Exported(Err(err)) => {
                tracing::warn!(code = %err.code, "HAR export failed");
                format!("{}: {}", self.i18n.t("har-export-failed"), err.message)
            }
            Outcome::Imported(results) => self.import_toast(results),
        };
        self.status_toast = Some(toast);
    }

    fn import_toast(
        &mut self,
        results: Vec<Result<FlowFileImportSummary, ServiceError>>,
    ) -> String {
        let (mut imported, mut skipped, mut failure) = (0, 0, None);
        for result in results {
            match result {
                Ok(summary) => {
                    imported += summary.imported;
                    skipped += summary.skipped;
                }
                Err(err) => failure = Some(err),
            }
        }
        if imported > 0 && self.capture_paused {
            // Paused capture ignores flow events, but imported flows are an explicit request.
            self.reload_all_flows();
        }
        let mut toast = self.i18n.t_with(
            "har-imported",
            &[("count", imported as i64), ("skipped", skipped as i64)],
        );
        if let Some(err) = failure {
            tracing::warn!(code = %err.code, "HAR import failed");
            toast = format!(
                "{toast} · {}: {}",
                self.i18n.t("har-import-failed"),
                err.message
            );
        }
        toast
    }
}

/// `YYYYMMDD-HHMMSS` (UTC) of the newest timestamp, for suggested file names.
fn time_stamp(times: impl Iterator<Item = f64>) -> String {
    let newest = times.fold(0.0_f64, f64::max);
    let secs = newest.max(0.0) as i64;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Proleptic Gregorian date for days since 1970-01-01 (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_stamps_name_files_by_the_newest_flow() {
        assert_eq!(time_stamp([0.0].into_iter()), "19700101-000000");
        let stamp = time_stamp([1.0, 1_733_833_445.5, 3.0].into_iter());
        assert_eq!(stamp, "20241210-122405");
    }
}
