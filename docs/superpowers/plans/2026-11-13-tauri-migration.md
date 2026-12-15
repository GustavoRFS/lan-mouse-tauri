# Tauri Migration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Replace the GTK/libadwaita frontend with a Tauri v2 desktop app that preserves current GUI behavior on Linux and Windows while running the service in the Tauri process. macOS and NixOS are explicitly deprioritized and can be resumed later; see `docs/tauri-migration-status.md`.

**Architecture:** Keep `Service` and its `FrontendRequest`/`FrontendEvent` listener as the service boundary. Run `Service` on a dedicated current-thread Tokio runtime with `LocalSet`; a Rust Tauri adapter uses the existing local IPC to translate Tauri commands/events. Replace GTK widgets with a React/TypeScript/Vite UI and port native integrations behind focused Rust adapters.

**Tech Stack:** Rust, Tokio, Tauri v2, React, TypeScript, Vite, existing `lan-mouse-ipc` and core crates.

**Spec:** [2026-11-13-tauri-migration-design.md](../specs/2026-11-13-tauri-migration-design.md)

## Global Constraints

- Preserve the serialized `FrontendRequest`/`FrontendEvent` contract and peer network protocol.
- Keep the CLI and standalone `daemon` mode.
- The service uses `spawn_local`; run it on its own current-thread Tokio runtime and `LocalSet`.
- The GUI stops only a service instance it started; an already-running external daemon remains running.
- Match existing GUI behavior on Linux and Windows, including text/image/file clipboard, tray, audio, monitor grid, and authorization.
- Remove GTK4/libadwaita as the UI stack. Linux builds declare WebKitGTK 4.1/GTK3; lazy clipboard offers use the same GTK3 stack already loaded by Tauri's WebKit runtime.
- The user asked to continue the development loop and validate the Windows OLE provider; add and run proportional Linux/Windows tests for the active migration scope.

## Review Focus

1. A daemon already owns the local listener when Tauri launches, or starts after Tauri's initial probe; Tauri connects without starting or later stopping that daemon.
2. Tauri exits while it owns the service; shutdown releases capture, emulation, resolver, audio, and transfer workers before the thread is joined.
3. IPC event/request serialization crosses Rust and TypeScript without changing enum variant names, tuple payloads, or field casing.
4. A remote clipboard update is not echoed back, and size limits and type precedence remain the same for text, images, and files.
5. Windows virtual-file paste still fetches on demand; macOS permission changes and close-to-tray behavior remain safe.

## File Layout

- `src/service.rs`: add a graceful shutdown path while preserving Ctrl+C for standalone daemon mode.
- `src/embedded_service.rs`: own the service thread, current-thread runtime, `LocalSet`, and shutdown/join lifecycle.
- `src/tauri_app.rs`: Tauri setup, state, IPC bridge, event relay, window/tray lifecycle.
- `src/main.rs`: route normal GUI launch to Tauri while retaining existing CLI and daemon branches.
- `Cargo.toml`, `build.rs`, `tauri.conf.json`, `capabilities/default.json`: Tauri feature/dependencies, build configuration, window and permissions.
- `ui/`: React/TypeScript/Vite app; `ui/src/lib/lanMouse.ts` owns invoke/listen calls and `ui/src/types/ipc.ts` mirrors serialized IPC types.
- `ui/src/components/`: main status, settings, client rows/audio, authorization, monitor-grid, dialogs, and toast UI.
- `src/desktop/mod.rs`: GTK-independent clipboard, tray, file-offer, notification, and macOS permission adapters extracted or ported from `lan-mouse-gtk`.
- `README.md`, `DOC.md`, `.github/workflows/rust.yml`, `.github/workflows/release.yml`, `flake.nix`, `default.nix`, `nix/default.nix`, `nix/hm-module.nix`, `nix/README.md`, `build-aux/de.feschber.LanMouse.yml`, `build-aux/macos-lsui-element.plist`, `scripts/copy-macos-dylib.sh`, `scripts/makeicns.sh`: Tauri build, dependency, packaging, and user documentation updates.

---

### Task 1: Add an in-process service runtime

**Files:**
- Modify: `src/service.rs`
- Create: `src/embedded_service.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- `Service::run_until(&mut self, shutdown: impl Future<Output = ()>) -> Result<(), ServiceError>` owns the existing service event loop and terminates through the supplied future.
- `Service::run(&mut self) -> Result<(), ServiceError>` remains the standalone Ctrl+C wrapper.
- `EmbeddedService::start(config: Config) -> Result<EmbeddedService, EmbeddedServiceError>` starts `Service` on a dedicated current-thread runtime and `LocalSet`; it returns only after `Service::new` has bound the listener.
- `EmbeddedService::shutdown(self) -> Result<(), EmbeddedServiceError>` signals graceful termination and joins the service thread.

- [x] **Step 1: Refactor the service loop to accept a shutdown future.** Keep Ctrl+C handling in `run`; move the current select loop and cleanup into `run_until`.
- [x] **Step 2: Implement `EmbeddedService` ownership.** Start a named OS thread, create a current-thread Tokio runtime and `LocalSet`, construct `Service`, report startup errors to the caller, then run it until a Tokio oneshot is signaled.
- [x] **Step 3: Export the embedded runtime module.** Add `pub mod embedded_service` in `src/lib.rs`; keep the service and IPC public APIs unchanged.
- [x] **Step 4: Inspect shutdown paths.** Confirm `run_until` reaches the existing capture, emulation, resolver, and file-transfer termination calls for both Ctrl+C and explicit shutdown.

**Acceptance checks:** Existing daemon launch still uses Ctrl+C; embedded start reports listener/init errors; explicit shutdown joins its thread and does not leave the IPC socket owned.

### Task 2: Add the Tauri shell and IPC adapter

**Files:**
- Modify: `Cargo.toml`, `build.rs`, `src/main.rs`
- Create: `src/tauri_app.rs`, `tauri.conf.json`, `capabilities/default.json`
- Create: `ui/package.json`, `ui/package-lock.json`, `ui/index.html`, `ui/vite.config.ts`, `ui/tsconfig.json`, `ui/src/main.tsx`, `ui/src/lib/lanMouse.ts`, `ui/src/types/ipc.ts`

**Interfaces:**
- `#[tauri::command] async fn send_frontend_request(state: State<'_, TauriState>, request: FrontendRequest) -> Result<(), String>` writes one existing IPC request.
- `TauriState` owns the IPC request writer and optional `EmbeddedService` owner.
- An async event task reads `AsyncFrontendEventReader` and emits each event as `frontend-event` to the Tauri webview.
- `ui/src/lib/lanMouse.ts` exports `sendRequest(request: FrontendRequest): Promise<void>` and `listenFrontendEvents(handler: (event: FrontendEvent) => void): Promise<UnlistenFn>`.

- [x] **Step 1: Add Tauri dependencies/configuration.** Make normal GUI builds use the Tauri feature; configure Vite dev/build commands, `ui/dist`, main window, app id, tray support, and least-privilege capabilities. Keep target-specific core backend features.
- [x] **Step 2: Add typed IPC frontend definitions.** Define TypeScript unions and payload types for every `FrontendRequest` and `FrontendEvent`, matching serde's current enum representation and existing IPC structs.
- [x] **Step 3: Implement service ownership during app setup.** If `is_service_running()` is false, start `EmbeddedService`; otherwise attach to the existing daemon and mark it unowned. If the listener appears between the probe and service bind, treat `AlreadyRunning` as an external owner and attach instead of failing.
- [x] **Step 4: Connect the Tauri adapter to the listener.** Use `connect_async` with bounded startup retry; manage the writer in Tauri state; relay every event without filtering or renaming variants; surface listener closure/errors to the webview.
- [x] **Step 5: Implement Tauri close/exit cleanup.** Hide the window on close where current tray behavior requires it; on actual app exit, shut down only the owned `EmbeddedService`.
- [x] **Step 6: Route `src/main.rs` launch paths.** Normal launch enters Tauri; CLI/test/daemon subcommands retain current behavior and standalone daemon mode continues to use `Service::run`.

**Acceptance checks:** A request sent from the webview arrives as the same `FrontendRequest`; every service event reaches the webview as the same `FrontendEvent`; an existing daemon or a daemon winning the startup race is attached but not owned.

### Task 3: Port the main settings and client UI

**Files:**
- Create: `ui/src/App.tsx`, `ui/src/state/frontendState.ts`
- Create: `ui/src/components/StatusPanel.tsx`, `ui/src/components/ConnectionList.tsx`, `ui/src/components/ClientCard.tsx`, `ui/src/components/AudioSettings.tsx`, `ui/src/components/GeneralSettings.tsx`
- Create: `ui/src/styles.css`

**Interfaces:**
- `frontendState.ts` exports a reducer that consumes each `FrontendEvent` and stores clients, port, capture/emulation status, authorized keys, clipboard state, audio devices/status, monitor state, and pending authorization.
- Components dispatch only `FrontendRequest` values through `sendRequest`; they do not call service internals.

- [x] **Step 1: Implement the event-driven state reducer.** Handle every `FrontendEvent`, including client CRUD/state, port, errors, capture/emulation, authorization, device notifications, clipboard, monitor catalogs/grid, and audio statuses.
- [x] **Step 2: Port connection rows and editing.** Preserve create/delete/activate, hostname, port, edge position, keyboard layout, audio settings, DNS resolution, and save semantics. Keep IPC-only requests such as fixed IP and enter/leave hooks in the Rust bridge contract without adding controls absent from GTK.
- [x] **Step 3: Port global status/settings.** Preserve hostname/fingerprint copy, port editing, capture/emulation re-enable, and clipboard-sharing toggle.
- [~] **Step 4: Port audio controls.** Preserve Off/Send/Receive visibility, device selectors, per-peer configuration, and status/error display. Fixed the React status mapping to match the IPC enum's `snake_case` representation and added JSON serialization coverage; rerun the IPC test and UI production build.
- [x] **Step 5: Add loading, empty, disconnected, and error states.** Use existing `FrontendEvent::Error`/toast behavior and keep stale states distinguishable from active peers.
- [x] **Step 6: Initialize the event stream.** In `App.tsx`, register `listenFrontendEvents` before sending `FrontendRequest::Sync`; retain and call the unlisten function on unmount so no initial state events are lost.

**Acceptance checks:** Every request currently emitted from `window.rs` and `client_row.rs` has a matching UI action; the connection list reflects all corresponding event updates.

### Task 4: Port authorization, monitor grid, tray, and privacy flows

**Files:**
- Create: `ui/src/components/AuthorizationDialog.tsx`, `ui/src/components/AuthorizedKeys.tsx`, `ui/src/components/MonitorGridDialog.tsx`, `ui/src/components/ToastHost.tsx`
- Create or modify: `src/desktop/tray.rs`, `src/desktop/macos_privacy.rs`, `src/tauri_app.rs`
- Modify: `src/lib.rs`, `Cargo.toml`, `tauri.conf.json`, `capabilities/default.json`

**Interfaces:**
- `frontendState.ts` exposes pending authorization and monitor catalog/grid state to dialogs.
- UI actions map authorization to `AuthorizeKey`/`RemoveAuthorizedKey`, and monitor discovery/layout to `DiscoverMonitors`/`UpdateMonitorGrid`.
- Platform adapter setup receives Tauri `AppHandle` and emits only window/tray actions; it does not own service state.

- [x] **Step 1: Port authorization and fingerprint flows.** Implement add/remove trusted keys, connection-attempt confirmation, local fingerprint display/copy, and feedback from `AuthorizedUpdated`.
- [~] **Step 2: Port monitor discovery and arrangement.** Preserve local/remote catalogs, ownership/fingerprint labels, drag/drop placement, save, and unavailable-output behavior. Restored remote-tile drag placement alongside the arrow controls; verify the React build and a desktop drag smoke after the latest UI change.
- [~] **Step 3: Replace GTK tray integration.** Configure open/hide/quit actions and per-platform visibility semantics using Tauri tray support, retaining platform-specific behavior where required. Linux now checks the session's `StatusNotifierWatcher` and registered host before starting hidden; verify both host-present and host-absent startup on a desktop session.
- [~] **Step 4: Defer macOS accessibility flow verification.** Existing native permission code remains, but the migration pass will not verify or ship this flow until macOS work resumes.
- [x] **Step 5: Port notifications and close-to-tray behavior.** Preserve native toast/notification content and ensure normal window close does not stop a service owned by the app.

**Acceptance checks:** All dialog and tray actions map to the existing IPC requests; Linux/Windows tray actions open and quit as before. macOS privacy checks are documented for later resumption.

### Task 5: Preserve clipboard and file-offer behavior without GTK UI coupling

**Files:**
- Create: `src/desktop/mod.rs`, `src/desktop/file_offer.rs`, `src/desktop/windows_file_offer.rs`, `src/desktop/clipboard.rs`, `src/desktop/clipboard/linux.rs`, `src/desktop/clipboard/windows.rs`, `src/desktop/clipboard/macos.rs`
- Move/refactor: `lan-mouse-gtk/src/file_offer.rs`, `lan-mouse-gtk/src/windows_file_offer.rs`, `lan-mouse-gtk/src/windows_clipboard.rs`, `lan-mouse-gtk/src/lazy_files.rs`
- Modify: `src/lib.rs`, `Cargo.toml`, `src/tauri_app.rs`

**Interfaces:**
- `LocalClipboardContent` represents `Text(String)`, `ImagePng(Vec<u8>)`, `Files(Vec<PathBuf>)`, or `Unsupported`; `RemoteClipboardContent` represents remote text, PNG, or `{ update_id, offer }` file offers.
- `#[async_trait] ClipboardAdapter: Send + Sync` exposes `async fn watch(&self, sender: tokio::sync::mpsc::Sender<LocalClipboardContent>) -> Result<(), ClipboardError>` and `async fn publish(&self, content: RemoteClipboardContent) -> Result<(), ClipboardError>` without GTK window types.
- A shared clipboard sync state machine uses existing `ClipboardUpdateId`, byte limits, digest checks, generation tracking, and `FrontendRequest::{ClipboardText, ClipboardImage, ClipboardFiles}`.
- Platform-specific file offers continue to use `lan-mouse-transfer` and authenticated `RemoteFileOffer` data.

- [x] **Step 1: Extract pure file-offer logic.** Move endpoint construction, name sanitization, collision handling, manifest paths, and transfer error descriptions out of the GTK crate without changing behavior.
- [x] **Step 2: Implement the platform adapter boundary.** Separate clipboard read/write/change detection from sync state and Tauri event delivery; keep watcher work active while the main window is hidden.
- [~] **Step 3: Port Windows clipboard support.** OLE virtual-file offers are published on Tauri's UI thread and clipboard-rs handles common text/image/file formats. `QueryGetData` validates `CFSTR_FILECONTENTS` against the fetched manifest; the clipboard round-trip test checks nested folder descriptors, attributes, paths, file size, the indexed `IStream`, and invalid folder/out-of-range indexes through the `OleGetClipboard` object. The earlier Windows GNU/Wine revision passed; rerun after these latest provider changes, then verify the native MSVC bundle and Explorer paste behavior.
- [~] **Step 4: Port Linux clipboard support.** The native watcher preserves format precedence, Wayland monitoring, size bounds, and echo suppression. GTK3 clipboard selection callbacks defer remote file transfer until a paste target requests file URIs. Peer-transfer and local watcher smokes pass under Sway headless Wayland with data-control; the peer-transfer smoke also passes under X11/Xvfb. Full desktop-session checks remain.
- [~] **Step 5: Defer macOS clipboard support.** Existing code remains available, but this Tauri pass does not prioritize macOS compilation or desktop verification. Resume with the checklist in `docs/tauri-migration-status.md`.
- [x] **Step 6: Wire clipboard adapter to IPC.** Send local content through existing `FrontendRequest` variants and apply `ClipboardUpdate`, `ClipboardImageUpdate`, and `ClipboardFileOffer` events without echoing them.

**Acceptance checks:** Text/image/file updates remain authenticated and bounded; remote content does not echo; large/invalid payloads are rejected; Windows paste remains on-demand and Linux remote file offers remain lazy.

### Task 6: Retire the GTK frontend and update packaging/docs

**Files:**
- Modify: `Cargo.toml`, `Cargo.lock`, `README.md`, `DOC.md`, `.github/workflows/rust.yml`, `.github/workflows/release.yml`, `flake.nix`, `default.nix`, `nix/default.nix`, `nix/hm-module.nix`, `nix/README.md`, `build-aux/de.feschber.LanMouse.yml`, `build-aux/macos-lsui-element.plist`, `scripts/copy-macos-dylib.sh`, `scripts/makeicns.sh`
- Remove or retire: `lan-mouse-gtk/` and GTK resource/bundle references after all reusable modules are moved.
- Add: Tauri icon assets and platform bundle metadata as required by `tauri.conf.json`.

- [x] **Step 1: Remove the GTK frontend target.** Delete the workspace dependency/member and GTK-only resources/code after the Rust helpers used by Tasks 4–5 have moved; remove GTK/libadwaita features and bundle metadata.
- [~] **Step 2: Update Linux dependencies and packages.** Declare Tauri's WebKitGTK 4.1/GTK3 dependencies in Linux CI, release jobs, Flatpak runtime, and distro docs. NixOS packaging is deferred; it still needs its retired GTK4/libadwaita references removed and hermetic npm dependencies.
- [~] **Step 3: Update Windows build and release flows.** Build the frontend assets and Tauri bundle. macOS release jobs are paused and must be restored when that platform is resumed.
- [x] **Step 4: Update user documentation.** Replace GTK build/setup references, explain Tauri dev/build commands, preserve CLI/daemon instructions, and refresh clipboard/build descriptions to match the Tauri UI.
- [~] **Step 5: Inspect the resulting workspace and generated package metadata.** Cargo metadata resolves the Linux GTK3 and Tauri dependencies. Linux release bundles build and the installed `.deb` launches under Xvfb; the release binary also starts under headless Sway. Linux workspace tests and Clippy pass on the current migration; the earlier Windows GNU workspace suite and OLE provider tests passed under Wine, but must be rerun after the latest `QueryGetData` and descriptor-test changes. Native Windows desktop runtime verification remains. Nix's `npm ci` still needs conversion to a reproducible offline dependency derivation.

**Acceptance checks:** Linux and Windows desktop builds launch Tauri; CLI and standalone daemon builds remain available; Linux packaging includes Tauri's WebKitGTK/GTK3 requirements and the GTK3 clipboard adapter. macOS and NixOS checks remain deferred and documented.

## Execution Notes

- Execute tasks in order because the Tauri adapter depends on the embedded lifecycle and the UI depends on the IPC bridge.
- Do not change the wire protocol or TOML schema.
- The project instructions require builds on `ligma`; consult the `ligma` skill before any build or test command.
- Automated tests are intentionally omitted from this plan under the current instruction not to add or run tests unless the user requests verification.
