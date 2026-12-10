//! HAR file export and import for [`FlowService`](crate::service::FlowService)
//! (FR-FILE-002/003).

use std::borrow::Cow;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use mitmora_formats::har::{BodyReader, HarWriter, from_har};
use mitmora_model::{Body, Flow, FlowId, Headers};
use mitmora_store::FlowStore;

use crate::recorder::publish_store_events;
use crate::service::{HarImportSummary, ServiceError};
use mitmora_plugins::MessageBus;

/// Largest decoded body written to a HAR file. A body that decodes to more (or does not
/// decode) is written as stored.
const MAX_EXPORT_DECODED: usize = 256 << 20;
/// Largest HAR file read: the whole document is parsed in memory.
const MAX_IMPORT_FILE: u64 = 512 << 20;
/// Name and version written as the file's creator.
const CREATOR: (&str, &str) = ("Mitmora", env!("CARGO_PKG_VERSION"));

/// Bodies from the store (loading spilled ones), with `Content-Encoding` removed.
struct StoreBodies<'a>(&'a FlowStore);

impl BodyReader for StoreBodies<'_> {
    fn decoded<'a>(&self, headers: &Headers, body: &'a Body) -> Cow<'a, [u8]> {
        let raw = match body {
            Body::Spilled { .. } => match self.0.read_body(body) {
                Ok(bytes) => Cow::Owned(bytes.to_vec()),
                Err(error) => {
                    tracing::warn!(%error, "cannot read spilled body for HAR export");
                    Cow::Borrowed(&[][..])
                }
            },
            _ => Cow::Borrowed(body.as_bytes()),
        };
        let Some(encoding) = headers.get_str("content-encoding") else {
            return raw;
        };
        match mitmora_proto::encoding::decode(&raw, encoding, MAX_EXPORT_DECODED) {
            Ok(decoded) => Cow::Owned(decoded),
            Err(_) => raw,
        }
    }
}

/// Writes the HTTP flows among `ids` to `path`; returns how many were written. The file is
/// written next to `path` first and renamed when complete, so a failed export never leaves a
/// truncated file behind.
pub(crate) fn export(
    store: &FlowStore,
    ids: &[FlowId],
    path: &Path,
) -> Result<usize, ServiceError> {
    let partial = partial_path(path);
    let written = write(store, ids, &partial).and_then(|count| {
        fs::rename(&partial, path)?;
        Ok(count)
    });
    written.map_err(|error| {
        let _ = fs::remove_file(&partial);
        ServiceError::new("har_write_failed", format!("{}: {error}", path.display()))
    })
}

fn write(store: &FlowStore, ids: &[FlowId], path: &Path) -> std::io::Result<usize> {
    let bodies = StoreBodies(store);
    let mut writer = HarWriter::new(BufWriter::new(File::create(path)?), CREATOR)?;
    for id in ids {
        if let Some(flow) = store.get(*id)
            && let Flow::Http(http) = flow.as_ref()
        {
            writer.add(http, &bodies)?;
        }
    }
    let (out, count) = writer.finish()?;
    out.into_inner()
        .map_err(std::io::IntoInnerError::into_error)?
        .sync_all()?;
    Ok(count)
}

fn partial_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    path.with_file_name(name)
}

/// Adds the flows of the HAR file at `path` to `store`, announcing each one on `bus`.
pub(crate) fn import(
    store: &FlowStore,
    bus: &MessageBus,
    path: &Path,
) -> Result<HarImportSummary, ServiceError> {
    let read_failed = |error: std::io::Error| {
        ServiceError::new("har_read_failed", format!("{}: {error}", path.display()))
    };
    let size = fs::metadata(path).map_err(read_failed)?.len();
    if size > MAX_IMPORT_FILE {
        return Err(ServiceError::new(
            "har_too_large",
            format!(
                "{} is {size} bytes; at most {MAX_IMPORT_FILE} can be imported",
                path.display()
            ),
        ));
    }
    let data = fs::read(path).map_err(read_failed)?;
    let import =
        from_har(&data).map_err(|error| ServiceError::new("har_invalid", error.to_string()))?;
    let imported = import.flows.len();
    for flow in import.flows {
        publish_store_events(bus, store.upsert_with_events(Flow::Http(flow)));
    }
    Ok(HarImportSummary {
        imported,
        skipped: import.skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_sits_next_to_the_target() {
        assert_eq!(
            partial_path(Path::new("/tmp/flows.har")),
            PathBuf::from("/tmp/flows.har.part")
        );
    }
}
