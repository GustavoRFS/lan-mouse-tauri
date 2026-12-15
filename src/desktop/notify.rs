use std::{
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use tauri_plugin_notification::NotificationExt;

const REPEAT_WINDOW: Duration = Duration::from_secs(5);

static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
static LAST_FAILURE: Mutex<Option<(String, Instant)>> = Mutex::new(None);

pub fn install(app: tauri::AppHandle) {
    let _ = APP.set(app);
}

pub fn transfer_failed(message: &str) {
    log::warn!("file transfer failed: {message}");
    let mut last = LAST_FAILURE.lock().expect("transfer notification lock");
    if last
        .as_ref()
        .is_some_and(|(previous, at)| previous == message && at.elapsed() < REPEAT_WINDOW)
    {
        return;
    }
    *last = Some((message.to_owned(), Instant::now()));
    drop(last);
    show("Could not paste files", message);
}

pub fn transfer_started(message: &str) {
    show("Lan Mouse", message);
}

fn show(title: &str, body: &str) {
    let Some(app) = APP.get() else { return };
    if let Err(error) = app.notification().builder().title(title).body(body).show() {
        log::debug!("could not show desktop notification: {error}");
    }
}
