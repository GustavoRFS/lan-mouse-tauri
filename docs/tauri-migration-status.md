# Tauri migration status

Updated: 2026-12-01

## Active scope

This migration pass targets Linux and Windows. The React settings UI, embedded
service lifecycle, Tauri command/event bridge, tray, authorization, monitor
layout, audio controls, and clipboard synchronization are being carried forward
on these platforms. The adapter keeps the existing Lan Mouse local IPC
contract between the UI shell and service; the peer network protocol is
unchanged.

Linux uses GTK3 clipboard selection callbacks only for native lazy file offers,
sharing the GTK stack already loaded by Tauri's WebKit runtime. The UI itself
remains Tauri. File names are published without downloading their contents;
the transfer starts when a paste target requests `text/uri-list` or GNOME's
copied-files format. GTK's callback is synchronous, so the adapter pumps the
GLib main loop while the requested transfer runs on a worker thread. Windows
uses the OLE virtual-file provider (`FileGroupDescriptorW` and `FileContents`)
and transfers file contents as Explorer reads them.

On Linux and Windows the main window starts hidden only when Tauri successfully
creates its tray icon. Linux additionally checks that the session bus has an
active `StatusNotifierWatcher` with a registered host; a tray object that cannot
be shown does not count, so the app opens its main window and close exits
normally in sessions without a usable tray.

## Deferred platforms

macOS and NixOS are deprioritized for this pass only, not dropped. Existing
macOS Rust support remains; its previous GTK-specific bundle scripts were
retired, and its Tauri bundles and release jobs need to be restored and checked
when macOS work resumes. The Nix package remains incomplete for this Tauri
dependency set. Automated macOS release jobs are temporarily omitted; the Nix
cache workflow is manual-only while its package is being reconciled.

### Resume macOS work

- Restore macOS x86_64 and arm64 CI and release jobs.
- Build and launch the Tauri bundle on both architectures.
- Verify menu-bar behavior, Dock visibility, accessibility prompts, grant and
  revoke handling, notifications, and clean relaunch.
- Verify clipboard text, image, local files, and remote file offers, including
  the temporary-file lifetime and behavior when the clipboard is replaced.
- Update installation and release documentation after those checks pass.

### Resume NixOS work

- Reconcile the Nix package and development shell with Tauri's WebKitGTK/GTK3
  dependencies and remove retired GTK4/libadwaita UI references.
- Replace `npm ci` in the Nix build with a reproducible, offline dependency
  derivation and update the lock/cache metadata.
- Build the x86_64-linux flake package in a sandbox, then smoke-test clipboard,
  tray, and Wayland/X11 startup on NixOS.
- Re-enable automatic Nix cache builds after the package passes in a sandbox.

The current Nix package still references the retired GTK4/libadwaita frontend
and does not build the React assets hermetically, so NixOS builds are not part
of the active migration acceptance criteria.

## Verification completed so far

- `npm ci` and the React/TypeScript production build completed in a temporary
  Debian 13 build container on Ligma.
- The GTK3 lazy file-offer selection callback passed an X11/Xvfb smoke test:
  text and marker targets did not connect to the peer; requesting URI lists
  fetched a file once, preserved its bytes, and served the GNOME copied-files
  target from the cached temporary copy.
- The same lazy file-offer test passed on Sway 1.10.1's headless Wayland
  backend with `zwlr_data_control_manager_v1` advertised. The Tauri release
  binary also stayed up under that compositor and started its embedded service;
  this container has no real input, audio, or status-notifier host.
- The native Wayland clipboard-watcher smoke test passed on that Sway session:
  publishing local text through `clipboard-rs` produced the expected
  `FrontendRequest::ClipboardText`. The test is ignored in normal CI runs and
  can be invoked in a compositor session with data-control support using
  `cargo test -p lan-mouse --lib
  desktop::clipboard::tests::wayland_watcher_sends_local_text -- --ignored
  --exact`.
- The Linux production Tauri command generated `.deb` and `.AppImage` bundles.
  The `.deb` installed and launched under Xvfb/DBus, rendered the React UI,
  started the embedded service, and completed an Add Computer request through
  Tauri, local IPC, and the service event stream. Xvfb has no real input or
  audio backend, so capture stayed disabled and audio enumeration reported the
  expected missing PulseAudio service.
- The `npm --prefix ui run tauri:build` workflow path was exercised after its
  script was corrected to invoke the Tauri CLI from the repository root. The
  generated `.deb` declares its GTK3, WebKitGTK 4.1, and AppIndicator runtime
  dependencies.
- Before the latest `QueryGetData` index validation change, the Windows OLE
  provider tests compiled and linked for the Windows target. They cover
  `FORMATETC` target, aspect, medium, and index validation, remote reads
  and EOF reporting with `S_FALSE`, and an `IDataObject` clipboard round trip
  that enumerates `CFSTR_FILECONTENTS`, serves a file-group descriptor, and
  returns file bytes through `IStream` for a file below nested directories.
- `cargo build --workspace --all-features` completed for Linux in a temporary
  Debian 13 build container on Ligma, including the clipboard and service
  adapters.
- `xvfb-run -a cargo test --workspace --all-features --locked` passed in the
  same container. The Linux CI test job now uses Xvfb for clipboard coverage.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` passed
  on Linux. Cargo still prints its informational unused-dependency warning for
  the X11 crate, whose use is selected through the generated `cfg(x11)`.
- `cargo check -p lan-mouse --all-features --tests --target
  x86_64-pc-windows-gnu` and `cargo build -p lan-mouse --all-features --target
  x86_64-pc-windows-gnu` passed; the app and its OLE tests compile and link.
- Before the latest `QueryGetData` index validation change, all three Windows
  OLE provider tests passed under Wine 10.0 on Debian,
  including the `OleSetClipboard`/`OleGetClipboard` virtual-file round trip and
  remote `IStream` read. Wine exercises the provider logic, but it does not
  validate Explorer's paste behavior or replace a native Windows desktop
  smoke test.
- `cargo test --workspace --all-features --target x86_64-pc-windows-gnu` passed
  through Wine 10.0 with Xvfb, including the Windows-target unit and transfer
  integration tests across the workspace. Cargo reported existing unused
  dependency warnings in `input-capture`, `input-emulation`, and `input-event`.
- The Windows CI test job runs `cargo test --workspace --all-features` on its
  Windows runner, including the OLE clipboard round-trip test.

## Remaining verification for the active scope

- Re-run the Windows OLE provider test after expanding its clipboard round-trip
  assertions to check nested directory descriptors, attributes, paths, and file
  size, and after checking that the `OleGetClipboard` object rejects folder and
  out-of-range `FileContents` indexes in both `QueryGetData` and `GetData`. The
  current turn could not reach the Ligma build host, so these latest changes are
  not verified yet.
- Re-run `cargo test -p lan-mouse-ipc` and the React/TypeScript production build
  after fixing the audio peer status mapping. Rust serializes those enum
  variants in `snake_case`; the previous React adapter expected PascalCase and
  could show valid audio status/error events as unknown.
- Re-run the React/TypeScript production build and verify remote monitor-tile
  drag placement in the Tauri window; the GTK implementation supported dragging
  a remote tile to a target grid cell, so the React editor now restores that
  interaction alongside its arrow controls.
- Launch the full app in real X11 and Wayland sessions; verify clipboard
  monitoring, paste-triggered lazy file offers, tray actions, and input
  backends. Xvfb and headless Sway exercise the UI/IPC bridge and clipboard
  offer path, but do not replace those desktop-session checks.
- Build and launch the Windows MSVC bundle; exercise the OLE offer in Explorer
  with a small file and a directory tree, confirm files are fetched on paste,
  and verify text/image updates and clipboard replacement.
- Check startup, app-owned service shutdown, attaching to an existing daemon,
  and the Linux/Windows tray flows on desktop sessions. For Linux, verify both
  a session with a working StatusNotifier host (hidden startup and close-to-tray)
  and one without it (visible startup and normal close).

The previous Windows OLE revision was verified at compile/link time and its
provider tests passed under Wine; the latest clipboard-proxy index checks still
need those checks, and Explorer runtime behavior needs a native desktop smoke
test. No platform is considered verified from compilation alone. macOS and
NixOS are explicitly deferred, not dropped.
