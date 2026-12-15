use crate::{
    config::Config,
    embedded_service::{EmbeddedService, EmbeddedServiceError},
};
use futures::StreamExt;
use lan_mouse_ipc::{
    AsyncFrontendEventReader, AsyncFrontendRequestWriter, ConnectionError, FrontendEvent,
    FrontendRequest,
};
use std::{sync::Mutex, time::Duration};
use tauri::{Emitter, Manager, State};
use thiserror::Error;
use tokio::sync::Mutex as AsyncMutex;

const FRONTEND_EVENT: &str = "frontend-event";

/// State shared by Tauri commands and the service event relay.
pub struct TauriState {
    request_writer: AsyncMutex<AsyncFrontendRequestWriter>,
    embedded_service: Mutex<Option<EmbeddedService>>,
    clipboard_sync: Mutex<Option<crate::desktop::clipboard::ClipboardSync>>,
    hide_on_close: bool,
}

impl TauriState {
    fn new(
        request_writer: AsyncFrontendRequestWriter,
        embedded_service: Option<EmbeddedService>,
        clipboard_sync: Option<crate::desktop::clipboard::ClipboardSync>,
        hide_on_close: bool,
    ) -> Self {
        Self {
            request_writer: AsyncMutex::new(request_writer),
            embedded_service: Mutex::new(embedded_service),
            clipboard_sync: Mutex::new(clipboard_sync),
            hide_on_close,
        }
    }
}

#[derive(Debug, Error)]
enum StartupError {
    #[error(transparent)]
    EmbeddedService(#[from] EmbeddedServiceError),
    #[error(transparent)]
    Ipc(#[from] ConnectionError),
}

/// Send the same frontend request accepted by the existing local IPC listener.
#[tauri::command]
pub async fn send_frontend_request(
    state: State<'_, TauriState>,
    request: FrontendRequest,
) -> Result<(), String> {
    state
        .request_writer
        .lock()
        .await
        .request(request)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn local_hostname() -> Result<String, String> {
    hostname::get()
        .map(|hostname| hostname.to_string_lossy().into_owned())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn updater_supported() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("APPIMAGE").is_some()
    }
    #[cfg(windows)]
    {
        std::env::current_exe()
            .ok()
            .and_then(|executable| {
                executable
                    .parent()
                    .map(|directory| directory.join("uninstall.exe"))
            })
            .is_some_and(|uninstaller| uninstaller.is_file())
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        false
    }
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub fn macos_accessibility_granted() -> bool {
    crate::desktop::macos_privacy::accessibility_granted()
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub fn open_macos_accessibility_settings() {
    crate::desktop::macos_privacy::open_accessibility_settings();
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub fn restart_after_accessibility_grant(app: tauri::AppHandle) -> Result<(), String> {
    crate::desktop::macos_privacy::relaunch_bundle().map_err(|error| error.to_string())?;
    app.exit(0);
    Ok(())
}

/// Start Tauri and either host a service or attach to an existing daemon.
pub fn run(config: Config) -> Result<(), tauri::Error> {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(target_os = "macos")]
    let builder = builder.invoke_handler(tauri::generate_handler![
        send_frontend_request,
        local_hostname,
        updater_supported,
        macos_accessibility_granted,
        open_macos_accessibility_settings,
        restart_after_accessibility_grant
    ]);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        send_frontend_request,
        local_hostname,
        updater_supported
    ]);

    let app = builder
        .setup(move |app| {
            let (reader, writer, embedded_service) =
                tauri::async_runtime::block_on(connect_service(config))
                    .map_err(|error| Box::new(error) as Box<dyn std::error::Error>)?;
            let tray_available = match crate::desktop::tray::setup(app) {
                Ok(true) => true,
                Ok(false) => {
                    log::info!("no Linux status-notifier host is available; showing the main window");
                    false
                }
                Err(error) => {
                    log::warn!("system tray is unavailable: {error}");
                    false
                }
            };
            let show_window_on_start =
                cfg!(target_os = "macos") || !(cfg!(target_os = "linux") || cfg!(windows)) || !tray_available;
            if show_window_on_start {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                }
            }
            #[cfg(target_os = "linux")]
            let linux_lazy_clipboard_available =
                match crate::desktop::linux_lazy_clipboard::initialize() {
                    Ok(()) => true,
                    Err(error) => {
                        log::warn!("lazy Linux clipboard offers are unavailable: {error}");
                        false
                    }
                };
            #[cfg(not(target_os = "linux"))]
            let linux_lazy_clipboard_available = false;
            #[cfg(target_os = "macos")]
            {
                if tray_available {
                    let _ = app
                        .handle()
                        .set_activation_policy(tauri::ActivationPolicy::Accessory);
                }
                crate::desktop::macos_privacy::fire_initial_prompts();
                let app_handle = app.handle().clone();
                crate::desktop::macos_privacy::watch_accessibility_state(move |change| {
                    match change {
                        crate::desktop::macos_privacy::AccessibilityChange::Granted => {
                            if let Some(window) = app_handle.get_webview_window("main") {
                                let _ = window.show();
                            }
                            let _ = app_handle.emit("accessibility-state-changed", true);
                        }
                        crate::desktop::macos_privacy::AccessibilityChange::Revoked => {
                            log::warn!("Accessibility permission revoked; quitting to release input capture");
                            let _ = app_handle.emit("accessibility-state-changed", false);
                            app_handle.exit(0);
                        }
                    }
                });
            }
            crate::desktop::notify::install(app.handle().clone());
            let (clipboard_sync, clipboard_requests) =
                match crate::desktop::clipboard::ClipboardSync::start() {
                    Ok((sync, requests)) => (Some(sync), Some(requests)),
                    Err(error) => {
                        log::warn!("native clipboard synchronization is unavailable: {error}");
                        (None, None)
                    }
                };
            app.manage(TauriState::new(
                writer,
                embedded_service,
                clipboard_sync.clone(),
                tray_available,
            ));
            if let Some(requests) = clipboard_requests {
                relay_clipboard_requests(app.handle().clone(), requests);
            }
            relay_events(
                app.handle().clone(),
                reader,
                clipboard_sync,
                linux_lazy_clipboard_available,
            );
            Ok(())
        })
        .build(tauri::generate_context!())?;

    app.run(|app_handle, event| match event {
        tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::CloseRequested { api, .. },
            ..
        } => {
            let hide_on_close = app_handle
                .try_state::<TauriState>()
                .is_some_and(|state| state.hide_on_close);
            if hide_on_close {
                api.prevent_close();
                if let Some(window) = app_handle.get_webview_window(&label) {
                    let _ = window.hide();
                }
            }
        }
        tauri::RunEvent::Exit => {
            if let Some(state) = app_handle.try_state::<TauriState>() {
                if let Ok(mut clipboard) = state.clipboard_sync.lock() {
                    clipboard.take();
                }
                if let Ok(mut service) = state.embedded_service.lock() {
                    if let Some(service) = service.take() {
                        if let Err(error) = service.shutdown() {
                            log::error!("could not stop embedded service: {error}");
                        }
                    }
                }
            }
        }
        _ => {}
    });
    Ok(())
}

async fn connect_service(
    config: Config,
) -> Result<
    (
        AsyncFrontendEventReader,
        AsyncFrontendRequestWriter,
        Option<EmbeddedService>,
    ),
    StartupError,
> {
    let embedded_service = if lan_mouse_ipc::is_service_running() {
        log::info!("daemon already running; attaching to existing service");
        None
    } else {
        match EmbeddedService::start(config) {
            Ok(service) => Some(service),
            Err(EmbeddedServiceError::AlreadyRunning) => {
                log::info!("another service won the startup race; attaching to it");
                None
            }
            Err(error) => return Err(error.into()),
        }
    };

    let (reader, writer) = connect_with_retry().await?;
    Ok((reader, writer, embedded_service))
}

async fn connect_with_retry()
-> Result<(AsyncFrontendEventReader, AsyncFrontendRequestWriter), ConnectionError> {
    let mut last_error = None;
    for attempt in 0..3 {
        match lan_mouse_ipc::connect_async(Some(Duration::from_secs(5))).await {
            Ok(connection) => return Ok(connection),
            Err(error @ ConnectionError::Timeout) => {
                last_error = Some(error);
                if attempt < 2 {
                    tokio::time::sleep(Duration::from_millis(100 * (attempt + 1))).await;
                }
            }
            Err(error) => return Err(error),
        }
    }
    Err(last_error.expect("three connection attempts always set an error"))
}

fn relay_clipboard_requests(
    app: tauri::AppHandle,
    mut requests: tokio::sync::mpsc::UnboundedReceiver<FrontendRequest>,
) {
    tauri::async_runtime::spawn(async move {
        while let Some(request) = requests.recv().await {
            let Some(state) = app.try_state::<TauriState>() else {
                break;
            };
            let result = {
                let mut writer = state.request_writer.lock().await;
                writer.request(request).await
            };
            if let Err(error) = result {
                log::warn!("could not send local clipboard update to Lan Mouse: {error}");
            }
        }
    });
}

fn relay_events(
    app: tauri::AppHandle,
    mut reader: AsyncFrontendEventReader,
    clipboard: Option<crate::desktop::clipboard::ClipboardSync>,
    linux_lazy_clipboard_available: bool,
) {
    #[cfg(not(target_os = "linux"))]
    let _ = linux_lazy_clipboard_available;
    tauri::async_runtime::spawn(async move {
        while let Some(event) = reader.next().await {
            match event {
                Ok(event) => {
                    if let Some(clipboard) = &clipboard {
                        #[cfg(any(windows, target_os = "linux"))]
                        if let Some(prepared) = clipboard.handle_event(&event) {
                            let clipboard_sync = clipboard.clone();
                            if let Err(error) = app.run_on_main_thread(move || {
                                if !clipboard_sync.prepared_file_offer_is_current(&prepared) {
                                    return;
                                }
                                #[cfg(windows)]
                                let published = crate::desktop::windows_file_offer::publish(
                                    prepared.update_id,
                                    &prepared.offer,
                                );
                                #[cfg(target_os = "linux")]
                                let published = linux_lazy_clipboard_available
                                    && crate::desktop::linux_lazy_clipboard::publish(
                                        prepared.update_id,
                                        prepared.offer.clone(),
                                    );
                                if !published {
                                    clipboard_sync.apply_remote_file_offer(prepared);
                                }
                            }) {
                                log::warn!(
                                    "could not schedule native clipboard file offer: {error}"
                                );
                            }
                        }
                        #[cfg(not(any(windows, target_os = "linux")))]
                        let _ = clipboard.handle_event(&event);
                    }
                    if let Err(error) = app.emit(FRONTEND_EVENT, event) {
                        log::warn!("could not emit frontend event: {error}");
                    }
                }
                Err(error) => {
                    log::error!("frontend IPC read failed: {error}");
                    let _ = app.emit(
                        FRONTEND_EVENT,
                        FrontendEvent::Error(format!("Lan Mouse service IPC error: {error}")),
                    );
                }
            }
        }
        let _ = app.emit(
            FRONTEND_EVENT,
            FrontendEvent::Error("Lan Mouse service connection closed".into()),
        );
    });
}
