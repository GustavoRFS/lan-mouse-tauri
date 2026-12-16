use tauri::{
    App, Emitter, Manager,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

#[cfg(target_os = "linux")]
const STATUS_NOTIFIER_WATCHER: &str = "org.kde.StatusNotifierWatcher";

pub fn setup(app: &mut App) -> tauri::Result<bool> {
    #[cfg(target_os = "linux")]
    if !status_notifier_host_available() {
        return Ok(false);
    }

    let open = MenuItem::with_id(app, "open", "Open Lan Mouse", true, None::<&str>)?;
    let updates = MenuItem::with_id(
        app,
        "check-updates",
        "Check for updates…",
        crate::tauri_app::updater_supported(),
        None::<&str>,
    )?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Lan Mouse", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &updates, &separator, &quit])?;
    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or_else(|| tauri::Error::AssetNotFound("default app icon".into()))?;

    TrayIconBuilder::with_id("lan-mouse-tray")
        .icon(icon)
        .icon_as_template(cfg!(target_os = "macos"))
        .tooltip("Lan Mouse")
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_window(app),
            "check-updates" => {
                show_window(app);
                if let Err(error) = app.emit_to("main", "tray-check-updates", ()) {
                    log::warn!("could not open the update panel: {error}");
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show_window(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(true)
}

#[cfg(target_os = "linux")]
fn status_notifier_host_available() -> bool {
    use gtk::{gio, gio::prelude::*};

    let connection = match gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) {
        Ok(connection) => connection,
        Err(error) => {
            log::debug!("could not connect to the session D-Bus to check the tray: {error}");
            return false;
        }
    };
    let parameters = (STATUS_NOTIFIER_WATCHER,).to_variant();
    let has_watcher = match connection.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&parameters),
        None,
        gio::DBusCallFlags::NONE,
        1_000,
        None::<&gio::Cancellable>,
    ) {
        Ok(reply) => reply.get::<(bool,)>().is_some_and(|(has_owner,)| has_owner),
        Err(error) => {
            log::debug!("could not query the Linux tray host on D-Bus: {error}");
            return false;
        }
    };
    if !has_watcher {
        return false;
    }

    let watcher = match gio::DBusProxy::new_sync(
        &connection,
        gio::DBusProxyFlags::NONE,
        None,
        Some(STATUS_NOTIFIER_WATCHER),
        "/StatusNotifierWatcher",
        STATUS_NOTIFIER_WATCHER,
        None::<&gio::Cancellable>,
    ) {
        Ok(watcher) => watcher,
        Err(error) => {
            log::debug!("could not inspect the Linux tray host on D-Bus: {error}");
            return false;
        }
    };
    watcher
        .cached_property("IsStatusNotifierHostRegistered")
        .and_then(|registered| registered.get::<bool>())
        .unwrap_or(false)
}

fn show_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}
