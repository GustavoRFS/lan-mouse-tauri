//! Lazy Linux file clipboard offers using GTK's native selection callbacks.
//!
//! Tauri's WebKit runtime already uses GTK3, so this adapter deliberately uses
//! GTK3 as well. It advertises file targets immediately and waits to download
//! until a paste target asks for the URI list.

use std::{cell::RefCell, path::PathBuf, rc::Rc, thread};

use gtk::{gdk, glib};
use lan_mouse_ipc::RemoteFileOffer;
use tempfile::TempDir;

use super::{file_offer, lazy_files};

const URI_LIST: &str = "text/uri-list";
const PLAIN_TEXT: &str = "text/plain;charset=utf-8";
const GNOME_COPIED_FILES: &str = "x-special/gnome-copied-files";
const TEXT_INFO: u32 = 0;
const URI_LIST_INFO: u32 = 1;
const GNOME_COPIED_FILES_INFO: u32 = 2;
const OFFER_MARKER_INFO: u32 = 3;

struct PendingOffer {
    offer: RemoteFileOffer,
    state: RefCell<State>,
}

type Waiter = async_channel::Sender<Result<Vec<PathBuf>, String>>;

enum State {
    Idle,
    Downloading {
        waiters: Vec<Waiter>,
    },
    Done {
        _staging: TempDir,
        roots: Vec<PathBuf>,
    },
}

impl PendingOffer {
    /// Return the offered paths, sharing a single download among readers.
    async fn roots(self: Rc<Self>) -> Result<Vec<PathBuf>, String> {
        let (waiter, result) = async_channel::bounded(1);
        let start = {
            let mut state = self.state.borrow_mut();
            match &mut *state {
                State::Done { roots, .. } => return Ok(roots.clone()),
                State::Downloading { waiters } => {
                    waiters.push(waiter);
                    false
                }
                State::Idle => {
                    *state = State::Downloading {
                        waiters: vec![waiter],
                    };
                    true
                }
            }
        };

        if start {
            self.clone().start_download();
        }
        result
            .recv()
            .await
            .unwrap_or_else(|_| Err("A cópia foi interrompida.".to_owned()))
    }

    /// GTK3 selection callbacks are synchronous. Run the asynchronous transfer
    /// inside a nested GLib loop so the clipboard request can wait without
    /// blocking unrelated GTK events.
    fn roots_for_selection(self: Rc<Self>) -> Result<Vec<PathBuf>, String> {
        let context = glib::MainContext::ref_thread_default();
        let main_loop = glib::MainLoop::new(Some(&context), false);
        let result = Rc::new(RefCell::new(None));
        let result_for_task = result.clone();
        let loop_for_task = main_loop.clone();
        context.spawn_local(async move {
            result_for_task.replace(Some(self.roots().await));
            loop_for_task.quit();
        });
        main_loop.run();
        let completed = result
            .borrow_mut()
            .take()
            .unwrap_or_else(|| Err("A cópia foi interrompida.".to_owned()));
        completed
    }

    fn start_download(self: Rc<Self>) {
        crate::desktop::transfer_started(&format!(
            "Recebendo {} de {}…",
            file_offer::describe_items(&self.offer),
            self.offer.host
        ));

        let (sender, receiver) = async_channel::bounded(1);
        let offer = self.offer.clone();
        thread::spawn(move || {
            let _ = sender.send_blocking(lazy_files::download(&offer));
        });

        glib::spawn_future_local(async move {
            let result = receiver
                .recv()
                .await
                .unwrap_or_else(|_| Err("A cópia foi interrompida.".to_owned()));
            self.finish(result);
        });
    }

    fn finish(&self, result: Result<(TempDir, Vec<PathBuf>), String>) {
        let State::Downloading { waiters } = self.state.replace(State::Idle) else {
            return;
        };

        let waiter_result = match result {
            Ok((staging, roots)) => {
                log::info!(
                    "received {} copied items from {}",
                    roots.len(),
                    self.offer.host
                );
                let waiter_result = Ok(roots.clone());
                self.state.replace(State::Done {
                    _staging: staging,
                    roots,
                });
                waiter_result
            }
            Err(message) => {
                crate::desktop::transfer_failed(&message);
                Err(message)
            }
        };

        for waiter in waiters {
            let _ = waiter.try_send(waiter_result.clone());
        }
    }
}

/// Initialize GTK3's clipboard backend on Tauri's Linux UI thread.
pub(crate) fn initialize() -> Result<(), String> {
    gtk::init().map_err(|error| format!("could not initialize GTK clipboard: {error}"))?;
    if gdk::Display::default().is_none() {
        return Err("no default GDK display for clipboard offers".into());
    }
    Ok(())
}

/// Advertise file names immediately; download their content only when the OS
/// asks for a file URI list as part of a paste operation.
pub(crate) fn publish(update_id: [u8; 16], offer: RemoteFileOffer) -> bool {
    let Some(display) = gdk::Display::default() else {
        log::warn!("GDK clipboard is unavailable; using the static clipboard fallback");
        return false;
    };
    let clipboard = gtk::Clipboard::for_display(&display, &gdk::SELECTION_CLIPBOARD);
    let pending = Rc::new(PendingOffer {
        offer,
        state: RefCell::new(State::Idle),
    });
    let marker = update_id
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let targets = [
        gtk::TargetEntry::new(PLAIN_TEXT, gtk::TargetFlags::empty(), TEXT_INFO),
        gtk::TargetEntry::new(URI_LIST, gtk::TargetFlags::empty(), URI_LIST_INFO),
        gtk::TargetEntry::new(
            GNOME_COPIED_FILES,
            gtk::TargetFlags::empty(),
            GNOME_COPIED_FILES_INFO,
        ),
        gtk::TargetEntry::new(
            file_offer::OFFER_MARKER_MIME,
            gtk::TargetFlags::empty(),
            OFFER_MARKER_INFO,
        ),
    ];
    let accepted = clipboard.set_with_data(&targets, move |_, selection, info| {
        let content = match info {
            TEXT_INFO => Ok(pending.offer.names.join("\n")),
            URI_LIST_INFO | GNOME_COPIED_FILES_INFO => pending
                .clone()
                .roots_for_selection()
                .and_then(|roots| format_uris(&roots))
                .map(|uris| {
                    if info == URI_LIST_INFO {
                        uris.iter()
                            .map(|uri| format!("{uri}\r\n"))
                            .collect::<String>()
                    } else {
                        format!("copy\n{}", uris.join("\n"))
                    }
                }),
            OFFER_MARKER_INFO => Ok(marker.clone()),
            _ => Err("unsupported clipboard target".to_owned()),
        };
        match content {
            Ok(content) => {
                let target = selection.target();
                selection.set(&target, 8, content.as_bytes());
            }
            Err(message) => {
                log::warn!("could not provide clipboard target: {message}");
            }
        }
    });

    if accepted {
        true
    } else {
        log::warn!("could not publish lazy file offer on the GTK clipboard");
        false
    }
}

fn format_uris(paths: &[PathBuf]) -> Result<Vec<String>, String> {
    paths
        .iter()
        .map(|path| {
            glib::filename_to_uri(path, None)
                .map(String::from)
                .map_err(|error| error.to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        net::{SocketAddr, TcpListener},
        path::PathBuf,
        sync::{
            Arc, Once,
            atomic::{AtomicUsize, Ordering},
        },
        thread,
    };

    use lan_mouse_transfer::{Offer, OfferStore, fingerprint, new_token, serve_connection};

    use super::*;

    static GTK_INIT: Once = Once::new();

    fn init_gtk() {
        GTK_INIT.call_once(|| gtk::init().expect("GTK needs a display for clipboard smoke"));
    }

    fn selection_bytes(selection: &gtk::SelectionData) -> Vec<u8> {
        use glib::translate::ToGlibPtr;
        unsafe {
            let pointer = gtk::ffi::gtk_selection_data_get_data(selection.to_glib_none().0);
            let length = gtk::ffi::gtk_selection_data_get_length(selection.to_glib_none().0);
            std::slice::from_raw_parts(pointer, length as usize).to_vec()
        }
    }

    fn peer_with_file(
        path: PathBuf,
    ) -> (RemoteFileOffer, Arc<AtomicUsize>, thread::JoinHandle<()>) {
        let certified = rcgen::generate_simple_self_signed(vec!["lan-mouse".into()]).unwrap();
        let certificate = certified.cert.der().clone();
        let fingerprint = fingerprint(&certificate);
        let tls = lan_mouse_transfer::server_config(
            vec![certificate],
            certified.key_pair.serialize_der(),
        )
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr: SocketAddr = listener.local_addr().unwrap();
        let token = new_token();
        let store = OfferStore::default();
        store.replace(Some(Offer::new(token, vec![path])));
        let accepted = Arc::new(AtomicUsize::new(0));
        let accepted_by_server = accepted.clone();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            accepted_by_server.fetch_add(1, Ordering::SeqCst);
            serve_connection(stream, tls, &store).unwrap();
        });
        (
            RemoteFileOffer {
                host: "smoke-peer".into(),
                addr,
                fingerprint,
                token,
                item_count: 1,
                names: vec!["clipboard-smoke.txt".into()],
            },
            accepted,
            server,
        )
    }

    #[test]
    fn clipboard_file_offer_downloads_only_when_uri_list_is_requested() {
        init_gtk();
        let source = tempfile::tempdir().unwrap();
        let source_file = source.path().join("clipboard-smoke.txt");
        fs::write(&source_file, b"lazy clipboard payload").unwrap();
        let (offer, connections, server) = peer_with_file(source_file);
        let clipboard = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
        let update_id = [0x2a; 16];

        assert!(publish(update_id, offer));
        let targets = clipboard.wait_for_targets().expect("clipboard targets");
        assert!(targets.contains(&gdk::Atom::intern(PLAIN_TEXT)));
        assert!(targets.contains(&gdk::Atom::intern(URI_LIST)));
        assert!(targets.contains(&gdk::Atom::intern(GNOME_COPIED_FILES)));
        assert!(targets.contains(&gdk::Atom::intern(file_offer::OFFER_MARKER_MIME)));
        assert_eq!(connections.load(Ordering::SeqCst), 0);

        let text = clipboard
            .wait_for_contents(&gdk::Atom::intern(PLAIN_TEXT))
            .and_then(|selection| selection.text())
            .expect("plain text target");
        assert_eq!(text.as_str(), "clipboard-smoke.txt");
        assert_eq!(connections.load(Ordering::SeqCst), 0);

        let marker = clipboard
            .wait_for_contents(&gdk::Atom::intern(file_offer::OFFER_MARKER_MIME))
            .expect("offer marker target");
        assert!(marker.length() > 0);
        assert_eq!(connections.load(Ordering::SeqCst), 0);

        let uris = clipboard.wait_for_uris();
        assert_eq!(uris.len(), 1);
        let path = glib::filename_from_uri(uris[0].as_str()).unwrap().0;
        assert_eq!(fs::read(path).unwrap(), b"lazy clipboard payload");
        assert_eq!(connections.load(Ordering::SeqCst), 1);

        let copied_files = clipboard
            .wait_for_contents(&gdk::Atom::intern(GNOME_COPIED_FILES))
            .expect("GNOME copied-files target");
        assert!(
            String::from_utf8(selection_bytes(&copied_files))
                .unwrap()
                .starts_with("copy\nfile://")
        );
        assert_eq!(connections.load(Ordering::SeqCst), 1);

        clipboard.clear();
        server.join().unwrap();
    }
}
