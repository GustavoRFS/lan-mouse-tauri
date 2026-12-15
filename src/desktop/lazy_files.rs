//! Authenticated, on-demand transfer primitives shared by clipboard adapters.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use lan_mouse_ipc::RemoteFileOffer;
use lan_mouse_transfer::{Connection, EntryKind, TransferError};
use tempfile::TempDir;

use super::file_offer;

/// Download an offer into a private staging directory.
///
/// The returned directory owns the received files and must remain alive while
/// the operating system can still read the corresponding clipboard offer.
pub(crate) fn download(offer: &RemoteFileOffer) -> Result<(TempDir, Vec<PathBuf>), String> {
    let staging = tempfile::Builder::new()
        .prefix("lan-mouse-clipboard-")
        .tempdir()
        .map_err(|error| file_offer::describe_local_error(&error, &std::env::temp_dir()))?;
    let roots = download_into(offer, staging.path())?;
    Ok((staging, roots))
}

fn download_into(offer: &RemoteFileOffer, staging: &Path) -> Result<Vec<PathBuf>, String> {
    let transfer_error = |error: TransferError| file_offer::describe_error(&error, &offer.host);
    let mut connection = Connection::open(&file_offer::endpoint(offer)).map_err(transfer_error)?;
    let manifest = connection.manifest().map_err(transfer_error)?;
    let mut roots = Vec::new();
    let mut buffer = vec![0u8; 256 * 1024];
    for (entry, relative) in manifest
        .entries
        .iter()
        .zip(file_offer::local_paths(&manifest))
    {
        let path = staging.join(relative);
        let local_error = |error: io::Error| file_offer::describe_local_error(&error, &path);
        match entry.kind {
            EntryKind::Directory => fs::create_dir_all(&path).map_err(local_error)?,
            EntryKind::File => {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(local_error)?;
                }
                let mut file = fs::File::create(&path).map_err(local_error)?;
                let mut stream = connection
                    .file(entry.root, &entry.components, 0)
                    .map_err(transfer_error)?;
                loop {
                    let read = stream.read_chunk(&mut buffer).map_err(transfer_error)?;
                    if read == 0 {
                        break;
                    }
                    file.write_all(&buffer[..read]).map_err(local_error)?;
                }
                if let Some(modified) = entry.modified {
                    let _ = file.set_modified(modified);
                }
                connection = stream.into_connection().ok_or_else(|| {
                    transfer_error(TransferError::Protocol("connection not reusable".into()))
                })?;
            }
        }
        if entry.components.is_empty() {
            roots.push(path);
        }
    }
    Ok(roots)
}
