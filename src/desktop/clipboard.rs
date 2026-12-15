//! Tauri-independent clipboard synchronization using native clipboard APIs.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, Weak, mpsc},
    thread,
};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use clipboard_rs::common::RustImage;
use clipboard_rs::{
    Clipboard, ClipboardContent, ClipboardContext, ClipboardHandler, ClipboardWatcher,
    ClipboardWatcherContext, ContentFormat, RustImageData, WatcherShutdown,
};
use lan_mouse_ipc::{FrontendEvent, FrontendRequest, RemoteFileOffer};
use lan_mouse_proto::{ClipboardUpdateId, MAX_CLIPBOARD_IMAGE_BYTES, MAX_CLIPBOARD_TEXT_BYTES};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;

use super::{file_offer, lazy_files};

const OFFER_MARKER_MIME: &str = "application/x-lan-mouse-file-offer";

#[derive(Default)]
struct ClipboardState {
    enabled: bool,
    generation: u64,
    pending_remote_text: Option<(ClipboardUpdateId, String)>,
    pending_remote_image: Option<[u8; 32]>,
    last_local_text: Option<String>,
    last_local_image: Option<[u8; 32]>,
    last_local_files: Option<[u8; 32]>,
}

struct Inner {
    clipboard: Arc<Mutex<ClipboardContext>>,
    state: Mutex<ClipboardState>,
    remote_files: Mutex<Option<TempDir>>,
    local_requests: tokio::sync::mpsc::UnboundedSender<FrontendRequest>,
    watcher_shutdown: Mutex<Option<WatcherShutdown>>,
}

/// Owns the clipboard watcher and applies incoming clipboard updates.
#[derive(Clone)]
pub struct ClipboardSync(Arc<Inner>);

/// A file offer accepted by the sync state machine and awaiting publication
/// by the target platform's clipboard owner thread.
pub(crate) struct PreparedRemoteFileOffer {
    pub(crate) update_id: ClipboardUpdateId,
    pub(crate) offer: RemoteFileOffer,
    generation: u64,
}

impl ClipboardSync {
    pub fn start() -> Result<(Self, UnboundedReceiver<FrontendRequest>), String> {
        let clipboard = ClipboardContext::new().map_err(|error| error.to_string())?;
        let clipboard = Arc::new(Mutex::new(clipboard));
        let (local_requests, requests) = tokio::sync::mpsc::unbounded_channel();
        let inner = Arc::new(Inner {
            clipboard: clipboard.clone(),
            state: Mutex::new(ClipboardState::default()),
            remote_files: Mutex::new(None),
            local_requests,
            watcher_shutdown: Mutex::new(None),
        });

        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let handler = ClipboardChangeHandler {
            clipboard,
            inner: Arc::downgrade(&inner),
        };
        thread::Builder::new()
            .name("lan-mouse-clipboard-watch".into())
            .spawn(move || {
                let mut watcher = match ClipboardWatcherContext::new() {
                    Ok(watcher) => watcher,
                    Err(error) => {
                        let _ = ready_tx.send(Err(error.to_string()));
                        return;
                    }
                };
                let shutdown = watcher.add_handler(handler).get_shutdown_channel();
                if ready_tx.send(Ok(shutdown)).is_err() {
                    return;
                }
                watcher.start_watch();
            })
            .map_err(|error| format!("could not start clipboard watcher: {error}"))?;

        let shutdown = ready_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .map_err(|error| format!("clipboard watcher did not start: {error}"))?
            .map_err(|error| format!("could not initialize clipboard watcher: {error}"))?;
        *inner.watcher_shutdown.lock().unwrap() = Some(shutdown);
        Ok((Self(inner), requests))
    }

    /// Apply a service event without reflecting remote updates back to peers.
    /// Linux and Windows file offers are returned for publication on Tauri's
    /// UI thread. macOS keeps the temporary-path fallback for now.
    pub(crate) fn handle_event(&self, event: &FrontendEvent) -> Option<PreparedRemoteFileOffer> {
        match event {
            FrontendEvent::ClipboardSharing(enabled) => {
                self.set_enabled(*enabled);
                None
            }
            FrontendEvent::ClipboardUpdate { update_id, text } => {
                self.apply_remote_text(*update_id, text.clone());
                None
            }
            FrontendEvent::ClipboardImageUpdate {
                update_id,
                png_base64,
            } => {
                self.apply_remote_image(*update_id, png_base64);
                None
            }
            FrontendEvent::ClipboardFileOffer { update_id, offer } => {
                let prepared = self.prepare_remote_file_offer(*update_id, offer.clone())?;
                #[cfg(any(windows, target_os = "linux"))]
                {
                    Some(prepared)
                }
                #[cfg(target_os = "macos")]
                {
                    self.apply_remote_file_offer(prepared);
                    None
                }
            }
            _ => None,
        }
    }

    fn set_enabled(&self, enabled: bool) {
        let mut state = self.0.state.lock().unwrap();
        state.enabled = enabled;
        state.generation = state.generation.wrapping_add(1);
        if !enabled {
            state.pending_remote_text = None;
            state.pending_remote_image = None;
            state.last_local_text = None;
            state.last_local_image = None;
            state.last_local_files = None;
        }
    }

    fn apply_remote_text(&self, update_id: ClipboardUpdateId, text: String) {
        if text.len() > MAX_CLIPBOARD_TEXT_BYTES {
            log::debug!("ignoring oversized remote clipboard text");
            return;
        }
        {
            let mut state = self.0.state.lock().unwrap();
            if !state.enabled {
                return;
            }
            state.generation = state.generation.wrapping_add(1);
            state.pending_remote_text = Some((update_id, text.clone()));
            state.pending_remote_image = None;
            state.last_local_text = None;
            state.last_local_image = None;
            state.last_local_files = None;
        }
        if let Err(error) = self.0.clipboard.lock().unwrap().set_text(text) {
            log::warn!("could not publish remote clipboard text: {error}");
        }
        self.0.remote_files.lock().unwrap().take();
    }

    fn apply_remote_image(&self, update_id: ClipboardUpdateId, png_base64: &str) {
        if png_base64.len() > MAX_CLIPBOARD_IMAGE_BYTES.div_ceil(3) * 4 {
            return;
        }
        let Ok(png) = BASE64.decode(png_base64) else {
            return;
        };
        if png.len() > MAX_CLIPBOARD_IMAGE_BYTES || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return;
        }
        let Ok(image) = RustImageData::from_bytes(&png) else {
            return;
        };
        let Ok(canonical_png) = image.to_png() else {
            return;
        };
        let canonical_digest: [u8; 32] = Sha256::digest(canonical_png.get_bytes()).into();
        {
            let mut state = self.0.state.lock().unwrap();
            if !state.enabled {
                return;
            }
            state.generation = state.generation.wrapping_add(1);
            state.pending_remote_text = None;
            state.pending_remote_image = Some(canonical_digest);
            state.last_local_text = None;
            state.last_local_image = None;
            state.last_local_files = None;
        }
        let _ = update_id;
        if let Err(error) = self
            .0
            .clipboard
            .lock()
            .unwrap()
            .set(vec![ClipboardContent::Image(image)])
        {
            log::warn!("could not publish remote clipboard image: {error}");
        }
        self.0.remote_files.lock().unwrap().take();
    }

    fn prepare_remote_file_offer(
        &self,
        update_id: ClipboardUpdateId,
        offer: RemoteFileOffer,
    ) -> Option<PreparedRemoteFileOffer> {
        let generation = {
            let mut state = self.0.state.lock().unwrap();
            if !state.enabled {
                return None;
            }
            state.generation = state.generation.wrapping_add(1);
            state.pending_remote_text = None;
            state.pending_remote_image = None;
            state.last_local_text = None;
            state.last_local_image = None;
            state.last_local_files = None;
            state.generation
        };
        Some(PreparedRemoteFileOffer {
            update_id,
            offer,
            generation,
        })
    }

    pub(crate) fn prepared_file_offer_is_current(
        &self,
        prepared: &PreparedRemoteFileOffer,
    ) -> bool {
        let state = self.0.state.lock().unwrap();
        state.enabled && state.generation == prepared.generation
    }

    /// Download an authenticated offer into temporary paths as a fallback for
    /// platforms where native clipboard publication is unavailable.
    pub(crate) fn apply_remote_file_offer(&self, prepared: PreparedRemoteFileOffer) {
        if !self.prepared_file_offer_is_current(&prepared) {
            return;
        }
        let PreparedRemoteFileOffer {
            update_id,
            offer,
            generation,
        } = prepared;
        crate::desktop::transfer_started(&format!(
            "Recebendo {} de {}…",
            file_offer::describe_items(&offer),
            offer.host
        ));
        let this = self.clone();
        thread::Builder::new()
            .name("lan-mouse-file-offer".into())
            .spawn(move || match lazy_files::download(&offer) {
                Ok((staging, roots)) => {
                    let still_current = {
                        let state = this.0.state.lock().unwrap();
                        state.enabled && state.generation == generation
                    };
                    if !still_current {
                        return;
                    }
                    let files = roots
                        .iter()
                        .filter_map(|path| url::Url::from_file_path(path).ok().map(|url| url.to_string()))
                        .collect::<Vec<_>>();
                    let marker = update_id.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
                    let contents = vec![
                        ClipboardContent::Text(offer.names.join("\n")),
                        ClipboardContent::Files(files),
                        ClipboardContent::Other(OFFER_MARKER_MIME.into(), marker.into_bytes()),
                    ];
                    match this.0.clipboard.lock().unwrap().set(contents) {
                        Ok(()) => *this.0.remote_files.lock().unwrap() = Some(staging),
                        Err(error) => crate::desktop::transfer_failed(&format!(
                            "Não foi possível colocar os arquivos de {} na área de transferência ({error}).",
                            offer.host
                        )),
                    }
                }
                Err(message) => crate::desktop::transfer_failed(&message),
            })
            .map(|_| ())
            .unwrap_or_else(|error| {
                log::warn!("could not start clipboard file transfer: {error}");
            });
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Ok(shutdown) = self.watcher_shutdown.get_mut() {
            if let Some(shutdown) = shutdown.take() {
                shutdown.stop();
            }
        }
    }
}

struct ClipboardChangeHandler {
    clipboard: Arc<Mutex<ClipboardContext>>,
    inner: Weak<Inner>,
}

impl ClipboardHandler for ClipboardChangeHandler {
    fn on_clipboard_change(&mut self) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let formats = {
            let clipboard = self.clipboard.lock().unwrap();
            match clipboard.available_formats() {
                Ok(formats) => formats,
                Err(error) => {
                    log::debug!("could not inspect clipboard formats: {error}");
                    return;
                }
            }
        };
        if formats.iter().any(|format| format == OFFER_MARKER_MIME) {
            return;
        }

        let generation = {
            let mut state = inner.state.lock().unwrap();
            if !state.enabled {
                return;
            }
            state.generation = state.generation.wrapping_add(1);
            state.generation
        };

        let clipboard = self.clipboard.lock().unwrap();
        if clipboard.has(ContentFormat::Files) {
            let paths = match clipboard.get_files() {
                Ok(files) => files
                    .into_iter()
                    .filter_map(|file| clipboard_path(&file))
                    .collect(),
                Err(error) => {
                    log::debug!("could not read copied files: {error}");
                    clear_pending(&inner, generation);
                    return;
                }
            };
            deliver_local_files(&inner, generation, paths);
            return;
        }
        if clipboard.has(ContentFormat::Image) {
            match clipboard.get_image().and_then(|image| image.to_png()) {
                Ok(png) => deliver_local_image(&inner, generation, png.get_bytes()),
                Err(error) => {
                    log::debug!("could not read copied image: {error}");
                    clear_pending(&inner, generation);
                }
            }
            return;
        }
        if clipboard.has(ContentFormat::Text) {
            match clipboard.get_text() {
                Ok(text) => deliver_local_text(&inner, generation, &text),
                Err(error) => {
                    log::debug!("could not read copied text: {error}");
                    clear_pending(&inner, generation);
                }
            }
        }
    }
}

fn clipboard_path(value: &str) -> Option<PathBuf> {
    if value.starts_with("file:") {
        return url::Url::parse(value).ok()?.to_file_path().ok();
    }
    Some(PathBuf::from(value))
}

fn clear_pending(inner: &Inner, generation: u64) {
    let mut state = inner.state.lock().unwrap();
    if state.enabled && state.generation == generation {
        state.pending_remote_text = None;
        state.pending_remote_image = None;
    }
}

fn deliver_local_text(inner: &Inner, generation: u64, text: &str) {
    if text.len() > MAX_CLIPBOARD_TEXT_BYTES {
        clear_pending(inner, generation);
        return;
    }
    let should_send = {
        let mut state = inner.state.lock().unwrap();
        if !state.enabled || state.generation != generation {
            return;
        }
        let remote_echo = state
            .pending_remote_text
            .as_ref()
            .is_some_and(|(_, remote)| remote == text);
        let duplicate_local = state.last_local_text.as_deref() == Some(text);
        if remote_echo || duplicate_local {
            false
        } else {
            state.pending_remote_text = None;
            state.pending_remote_image = None;
            state.last_local_text = Some(text.to_owned());
            true
        }
    };
    if should_send {
        let _ = inner
            .local_requests
            .send(FrontendRequest::ClipboardText(text.to_owned()));
    }
}

fn deliver_local_image(inner: &Inner, generation: u64, png: &[u8]) {
    if png.len() > MAX_CLIPBOARD_IMAGE_BYTES || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        clear_pending(inner, generation);
        return;
    }
    let digest: [u8; 32] = Sha256::digest(png).into();
    let should_send = {
        let mut state = inner.state.lock().unwrap();
        if !state.enabled || state.generation != generation {
            return;
        }
        let remote_echo = state.pending_remote_image == Some(digest);
        let duplicate_local = state.last_local_image == Some(digest);
        if remote_echo || duplicate_local {
            false
        } else {
            state.pending_remote_text = None;
            state.pending_remote_image = None;
            state.last_local_image = Some(digest);
            true
        }
    };
    if should_send {
        let _ = inner
            .local_requests
            .send(FrontendRequest::ClipboardImage(BASE64.encode(png)));
    }
}

fn deliver_local_files(inner: &Inner, generation: u64, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        clear_pending(inner, generation);
        return;
    }
    let mut hasher = Sha256::new();
    for path in &paths {
        hasher.update(path.as_os_str().as_encoded_bytes());
        hasher.update([0]);
    }
    let digest: [u8; 32] = hasher.finalize().into();
    let should_send = {
        let mut state = inner.state.lock().unwrap();
        if !state.enabled || state.generation != generation {
            return;
        }
        let duplicate_local = state.last_local_files == Some(digest);
        if duplicate_local {
            false
        } else {
            state.pending_remote_text = None;
            state.pending_remote_image = None;
            state.last_local_files = Some(digest);
            true
        }
    };
    if should_send {
        let _ = inner
            .local_requests
            .send(FrontendRequest::ClipboardFiles(paths));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Run with `cargo test -p lan-mouse --lib
    /// desktop::clipboard::tests::wayland_watcher_sends_local_text -- --ignored
    /// --exact` inside a Wayland session that advertises
    /// `zwlr_data_control_manager_v1`.
    #[test]
    #[ignore = "requires a Wayland compositor with the data-control protocol"]
    fn wayland_watcher_sends_local_text() {
        assert!(
            std::env::var_os("WAYLAND_DISPLAY").is_some(),
            "this smoke test requires a Wayland session"
        );

        let (sync, mut requests) = ClipboardSync::start().expect("clipboard watcher starts");
        sync.set_enabled(true);

        let text = format!("lan-mouse-wayland-{}", uuid::Uuid::new_v4());
        ClipboardContext::new()
            .expect("clipboard context")
            .set_text(text.clone())
            .expect("publish test text");

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("test runtime");
        let request = runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(5), requests.recv())
                .await
                .expect("clipboard watcher reports the local update")
                .expect("clipboard request channel remains open")
        });
        assert_eq!(request, FrontendRequest::ClipboardText(text));
    }
}
