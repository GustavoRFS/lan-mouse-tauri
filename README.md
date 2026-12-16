# Lan Mouse

[![CI](https://github.com/feschber/lan-mouse/actions/workflows/rust.yml/badge.svg)](https://github.com/feschber/lan-mouse/actions/workflows/rust.yml) [![Cachix](https://github.com/feschber/lan-mouse/actions/workflows/cachix.yml/badge.svg)](https://github.com/feschber/lan-mouse/actions/workflows/cachix.yml) [![Release](https://github.com/feschber/lan-mouse/actions/workflows/release.yml/badge.svg)](https://github.com/feschber/lan-mouse/actions/workflows/release.yml)

[![crates.io](https://img.shields.io/crates/v/lan-mouse.svg)](https://crates.io/crates/lan-mouse)  [![license](https://img.shields.io/crates/l/lan-mouse.svg)](https://github.com/feschber/lan-mouse/blob/main/Cargo.toml)

Lan Mouse is a *cross-platform* mouse and keyboard sharing software similar to universal-control on Apple devices.
It allows for using multiple PCs via a single set of mouse and keyboard.
This is also known as a Software KVM switch.

Goal of this project is to be an open-source alternative to proprietary tools like [Synergy 2/3](https://symless.com/synergy), [Share Mouse](https://www.sharemouse.com/de/)
and other open source tools like [Deskflow](https://github.com/deskflow/deskflow) or [Input Leap](https://github.com/input-leap) (Synergy fork).

Focus lies on performance, ease of use and a maintainable implementation that can be expanded to support additional backends for e.g. Android, iOS, ... in the future.

***blazingly fast™*** because it's written in rust.

- _Now with a Tauri desktop frontend_

The active Tauri migration target is Linux and Windows. macOS and NixOS
packaging work is paused, not removed; see [Tauri migration status](docs/tauri-migration-status.md)
for the remaining work and steps to resume it.

<picture>
    <source media="(prefers-color-scheme: dark)" srcset="/screenshots/dark.png?raw=true">
    <source media="(prefers-color-scheme: light)" srcset="/screenshots/light.png?raw=true">
    <img alt="Screenshot of Lan-Mouse" srcset="/screenshots/dark.png">
</picture>


## Encryption

Lan Mouse encrypts all network traffic using the DTLS implementation provided by [WebRTC.rs](https://github.com/webrtc-rs/webrtc).
There are currently no mitigations in place for timing side-channel attacks.

## Clipboard sharing in this fork

Clipboard sharing is enabled by default and can be paused in the app. Text (up to 256 KiB) and native clipboard images (encoded PNG, up to 8 MiB) are sent to every connected, authenticated peer that supports the corresponding format. An image copied directly from a drawing app or browser is an image clipboard item; an image file copied in Explorer or Files is a file clipboard item. File contents are transferred over TLS on TCP using the Lan Mouse port (4242 by default), so the firewall of every device has to allow TCP on that port as well. Windows offers remote files virtually and downloads them only when pasted in Explorer. Linux advertises remote file names first and downloads files into a temporary local directory only when a paste target requests their URIs; GTK3 uses the same runtime stack as Tauri's WebKit view. macOS currently uses the eager temporary-path fallback and is outside this migration's validation scope. On Wayland, the native clipboard watcher requires a compositor with the data-control protocol.

## Audio sharing

The client list includes per-peer audio modes: **Off**, **Send**, and **Receive**. Audio starts only when both authenticated peers choose complementary modes. Sending can include the selected system output and/or microphone; receiving plays system audio to the selected output and can expose the remote microphone as a local recording source. Audio uses 48 kHz Opus frames over the authenticated DTLS connection. Windows and Linux peers can send and receive system audio; microphone capture is also supported on both platforms. Receiving remote microphone audio as a recording device on Windows is pending the virtual microphone driver.

Linux uses a PulseAudio-compatible server, including PipeWire's PulseAudio service, and requires `pactl` plus the PulseAudio development library to build. Windows uses WASAPI for device capture and playback. Its remote microphone recording endpoint still requires a separate WDM/WaveRT driver package; that driver is not included yet, so Windows reports the microphone device as unavailable until the driver is implemented and installed. Other operating systems do not currently provide audio support. Older Lan Mouse peers continue to share input and clipboard data, but do not negotiate audio.

## OS Support

Current core backend support includes the following environments. The Tauri
desktop migration is active on Linux and Windows; macOS packaging is
deprioritized for this pass and can resume later, as described in the
[migration status](docs/tauri-migration-status.md).

- GNOME >= 45
- KDE Plasma >= 6.1
- Most wlroots based compositors, including Sway (>= 1.8), Hyprland and Wayfire
- Windows
- macOS core support (Tauri desktop packaging deferred)


### Caveats / Known Issues

> [!Important]
> - **X11** currently only has support for input emulation, i.e. can only be used on the receiving end.
>
> - **Sway / wlroots**: Wlroots based compositors without libei support on the receiving end currently do not handle modifier events on the client side.
> This results in CTRL / SHIFT / ALT / SUPER keys not working with a sending device that is NOT using the `layer-shell` backend
>
> - **Wayfire**: If you are using [Wayfire](https://github.com/WayfireWM/wayfire), make sure to use a recent version (must be newer than October 23rd) and **add `shortcuts-inhibit` to the list of plugins in your wayfire config!**
> Otherwise input capture will not work.
>
> - **Windows**: The mouse cursor will be invisible when sending input to a Windows system if
> there is no real mouse connected to the machine.

For more detailed information about os support see [Detailed OS Support](#detailed-os-support)

### Android & IOS

A proof of concept for an Android / IOS Application by [rohitsangwan01](https://github.com/rohitsangwan01) can be found [here](https://github.com/rohitsangwan01/lan-mouse-mobile).
It can be used as a remote control for any device supported by Lan Mouse.

## Installation

<details>
    <summary>Arch Linux</summary>

Lan Mouse can be installed from the [official repositories](https://archlinux.org/packages/extra/x86_64/lan-mouse/):

```sh
pacman -S lan-mouse
```

The prerelease version (following `main`) is available on the AUR:

```sh
paru -S lan-mouse-git
```
</details>


<details>
    <summary>Nix (OS)</summary>

- nixpkgs: [search.nixos.org](https://search.nixos.org/packages?channel=unstable&show=lan-mouse&from=0&size=50&sort=relevance&type=packages&query=lan-mouse)
- flake: [README.md](./nix/README.md)
- The Tauri migration's NixOS package is currently paused and has known
  dependency and offline-build work remaining; see the [migration status](docs/tauri-migration-status.md).
</details>

<details>
    <summary>Fedora</summary>
You can install Lan Mouse from the [Terra Repository](https://terra.fyralabs.com).


After enabling Terra:

```sh
dnf install lan-mouse
```
</details>

<details>
    <summary>MacOS</summary>

Tauri builds for macOS are paused during the current Linux and Windows migration
pass. Existing macOS core support has not been removed. See the
[migration status](docs/tauri-migration-status.md) before using a build from
this branch; the macOS bundle and native clipboard, tray, and privacy flows
need a dedicated verification pass before this migration can be resumed there.

</details>

<details>
    <summary>Windows</summary>

Lan Mouse can be installed from the [winget community repositories](https://github.com/microsoft/winget-pkgs/tree/master/manifests/f/feschber/LanMouse):

```sh
winget install lan-mouse
```

</details>

<details>
    <summary>Manual Installation</summary>

First make sure to [install the necessary dependencies](#installing-dependencies-for-development--compiling-from-source).

Precompiled release binaries for Windows and Linux are available in the [Lan Mouse Tauri releases](https://github.com/GustavoRFS/lan-mouse-tauri/releases). macOS Tauri bundles are paused during this migration pass; see the [migration status](docs/tauri-migration-status.md).
Windows releases include NSIS and MSI installers. The portable zip contains the executable; the WebView2 runtime must be installed separately when it is not already present. Signed Tauri builds can check for updates from GitHub Releases in General settings; supported update packages and release steps are documented in [Tauri updates](docs/tauri-updates.md). For other operating systems see [Installing Dependencies](#installing-dependencies-for-development--compiling-from-source).

Alternatively, build the desktop app from source (see below). The Rust-only daemon can still be built with `--no-default-features`.

### Installing desktop file, app icon and firewall rules (optional)
```sh
# install lan-mouse (replace path/to/ with the correct path)
sudo cp path/to/lan-mouse /usr/local/bin/

# install app icon
sudo mkdir -p /usr/local/share/icons/hicolor/scalable/apps
sudo cp icons/lan-mouse.svg /usr/local/share/icons/hicolor/scalable/apps/de.feschber.LanMouse.svg

# update icon cache
gtk-update-icon-cache /usr/local/share/icons/hicolor/

# install desktop entry
sudo mkdir -p /usr/local/share/applications
sudo cp de.feschber.LanMouse.desktop /usr/local/share/applications

# when using firewalld: install firewall rule
sudo cp firewall/lan-mouse.xml /etc/firewalld/services
# -> enable the service in firewalld settings
```

Instead of downloading from the releases, the `lan-mouse` binary
can be easily compiled via cargo or nix:

### Compiling and installing manually:
```sh
# install Node.js LTS and the native Tauri prerequisites for your OS first
npm --prefix ui ci
npm --prefix ui run tauri:build

# install lan-mouse
sudo cp target/release/lan-mouse /usr/local/bin/
```

### Compiling and installing via cargo:
```sh
# Build the frontend first so Tauri can embed its assets.
npm --prefix ui ci
npm --prefix ui run build
cargo install --path .
```

### Compiling and installing via nix:
```sh
# you can find the executable in result/bin/lan-mouse
nix-build
```
### Conditional compilation
Support for other platforms is omitted automatically based on the active
rust toolchain.

Additionally, available backends and frontends can be configured manually via
[cargo features](https://doc.rust-lang.org/cargo/reference/features.html).

E.g. if only support for sway is needed, the following command produces
an executable with support for only the `layer-shell` capture backend
and `wlroots` emulation backend:
```sh
cargo build --no-default-features --features layer_shell_capture,wlroots_emulation
```
For a detailed list of available features, checkout the [Cargo.toml](./Cargo.toml)
</details>



## Development

### Git pre-commit hook

This repository includes a local git hooks directory `.githooks/` with a `pre-commit` script that enforces formatting, lints, and tests before allowing a commit.  It is optional to enable it, but it will prevent you from committing code with failing unit tests or that needs clippy/fmt fixes. To enable the hook locally:

1. Make the hook executable:

```sh
chmod +x .githooks/pre-commit
```

2. Point git to the hooks directory (one-time per clone):

```sh
git config core.hooksPath .githooks
```

The `pre-commit` script runs `cargo fmt --all` (and fails if files were modified), `cargo clippy --workspace --all-targets --all-features -- -D warnings`, and `cargo test --workspace --all-features`.

### Dependencies & Compiling from Source
<details>
    <summary>MacOS</summary>

```sh
# Install dependencies
# Install Xcode Command Line Tools and Node.js LTS first
npm --prefix ui ci
npm --prefix ui run tauri:build
```

This build path is retained for later work but is currently outside the
Linux/Windows migration validation scope.
</details>

<details>
    <summary>Ubuntu and derivatives</summary>

```sh
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev libx11-dev libxtst-dev libpulse-dev pulseaudio-utils cmake
```
</details>

<details>
    <summary>Arch and derivatives</summary>

```sh
sudo pacman -S webkit2gtk-4.1 base-devel curl wget file openssl appmenu-gtk-module libappindicator-gtk3 librsvg xdotool libx11 libxtst libpulse cmake
```
</details>

<details>
    <summary>Fedora and derivatives</summary>

```sh
sudo dnf install webkit2gtk4.1-devel openssl-devel curl wget file libappindicator-gtk3-devel librsvg2-devel libxdo-devel libXtst-devel libX11-devel pulseaudio-libs-devel pulseaudio-utils cmake
```
</details>
<details>
    <summary>Nix</summary>

```sh
nix-shell .
```
</details>
<details>
    <summary>Nix (flake)</summary>

```sh
nix develop
```
</details>

<details>
    <summary>Windows</summary>

- Install [Rust with the MSVC toolchain](https://www.rust-lang.org/tools/install), [Node.js LTS](https://nodejs.org/), and the Visual Studio C++ Build Tools.
- Install the Microsoft Edge WebView2 Runtime if it is not already present.
- Run `npm --prefix ui ci` and then `npm --prefix ui run tauri:build`.
</details>

## Usage
<details>
    <summary>Tauri Desktop App</summary>

On Linux, the app starts in the system tray when the desktop provides a tray
host. Activate the tray icon to open the window; closing the window hides it,
and the tray menu's `Quit Lan Mouse` action exits the app. If the desktop has
no tray host, the window opens normally so Lan Mouse remains accessible.

On Windows the app shows its settings window and adds a tray menu with
`Open Lan Mouse` and `Quit`. On macOS the app remains available from the menu
bar item.

Clipboard sharing is enabled by default and can be paused from the General
section. Text, images, and copied files and folders are shared between directly
connected devices on Windows and Linux, see [Clipboard sharing in this
fork](#clipboard-sharing-in-this-fork).
On Wayland, clipboard monitoring requires a compositor that supports the
data-control protocol. The watcher remains active while the Lan Mouse window
is hidden in the tray.

To connect a device you want to control, simply click the `Add` button and enter the hostname
of the device.

On the *remote* device, authorize your *local* device for incoming traffic using the `Authorize` button
under the "Incoming Connections" section.
The fingerprint for authorization can be found under the general section of your *local* device.
It is of the form "aa:bb:cc:..."

Authorized devices can be persisted using the configuration file (see [Configuration](#configuration)).

If the device still can not be entered, make sure you have UDP port `4242` (or the one selected) opened up in your firewall.
</details>

<details>
    <summary>Command Line Interface</summary>

The cli interface can be accessed by passing `cli` as a commandline argument.
Use
```sh
lan-mouse cli help
```
 to list the available commands and
```sh
lan-mouse cli <cmd> help
```
for information on how to use a specific command.

</details>

<details>
    <summary>Daemon Mode</summary>

Lan Mouse can be launched in daemon mode to keep it running in the background (e.g. for use in a systemd-service).

To do so, use the `daemon` subcommand:

```sh
lan-mouse daemon
```
</details>

## Systemd Service

In order to start lan-mouse with a graphical session automatically,
the [systemd-service](service/lan-mouse.service) can be used:

Copy the file to `~/.config/systemd/user/` and enable the service:

```sh
cp service/lan-mouse.service ~/.config/systemd/user
systemctl --user daemon-reload
systemctl --user enable --now lan-mouse.service
```
> [!Important]
> Make sure to point `ExecStart=/usr/bin/lan-mouse daemon` to the actual `lan-mouse` binary (in case it is not under `/usr/bin`, e.g. when installed manually.


## Configuration
To automatically load clients on startup, the file `$XDG_CONFIG_HOME/lan-mouse/config.toml` is parsed.
`$XDG_CONFIG_HOME` defaults to `~/.config/`.

To create this file you can copy the following example config:

### Example config
> [!TIP]
> key symbols in the release bind are named according
> to their names in [input-event/src/scancode.rs#L172](input-event/src/scancode.rs#L176).
> This is bound to change

```toml
# example configuration

# configure release bind
release_bind = [ "KeyA", "KeyS", "KeyD", "KeyF" ]

# optional port (defaults to 4242)
port = 4242

# optional xkb layout of the virtual keyboard (wlroots emulation only), see below
# keyboard_layout = "es"
# keyboard_variant = ""

# list of authorized tls certificate fingerprints that
# are accepted for incoming traffic
[authorized_fingerprints]
"bc:05:ab:7a:a4:de:88:8c:2f:92:ac:bc:b8:49:b8:24:0d:44:b3:e6:a4:ef:d7:0b:6c:69:6d:77:53:0b:14:80" = "iridium"

# define a client on the right side with host name "iridium"
[[clients]]
# position (left | right | top | bottom)
position = "right"
# hostname
hostname = "iridium"
# activate this client immediately when lan-mouse is started
activate_on_startup = true
# optional per-client layout override sent to the receiver (es, br, or latam)
# keyboard_layout = "es"
# optional list of (known) ip addresses
ips = ["192.168.178.156"]

# define a client on the left side with IP address 192.168.178.189
[[clients]]
position = "left"
# The hostname is optional: When no hostname is specified,
# at least one ip address needs to be specified.
hostname = "thorium"
# ips for ethernet and wifi
ips = ["192.168.178.189", "192.168.178.172"]
# optional port
port = 4242
```

Where `left` can be either `left`, `right`, `top` or `bottom`.

### Per-monitor layout

Open the **Monitor layout** panel to see local displays and arrange displays from a compatible peer. Choose a peer and select **Discover** to request its output list over the authenticated connection. Remote displays appear as individual tiles; use the arrow buttons to move a tile one cell at a time. A cell represents one display regardless of its resolution, so crossing between machines enters at the midpoint of the selected display edge instead of matching pixel offsets.

The layout is saved in the top-level `monitor_grid` section of `config.toml` and synchronized with compatible peers. Local layout entries follow the current display catalog and keep their positions while their display IDs are present. Remote displays can keep their saved positions while unavailable and are skipped during routing. Peers without monitor grid support use their configured screen edge.

Turn off **Arrange monitors** in **General** to use each peer's screen edge without restarting the app. The saved layout is available when you turn it back on.

The default global shortcut to cycle through enabled computers is
`Ctrl+Alt+Right`. Change or clear it in **General**, or set a shortcut for a
specific computer in its connection settings. Shortcut switching uses Windows
capture or a Linux compositor that provides the Wayland virtual pointer
protocol. Linux shortcut registration also depends on the desktop session's
global shortcut support.
If the desktop is forwarding keyboard input to a peer, use the release
binding to return to this computer before using a global shortcut.

The editor writes entries in this form; fingerprints and monitor IDs come from the authenticated peer and its display catalog:

```toml
[monitor_grid]
revision = 3
origin_fingerprint = "local-certificate-fingerprint"

[[monitor_grid.entries]]
owner_fingerprint = "local-certificate-fingerprint"
monitor_id = "local-display-id"
position = { x = 0, y = 0 }

[[monitor_grid.entries]]
owner_fingerprint = "peer-certificate-fingerprint"
monitor_id = "DP-1"
position = { x = 1, y = 0 }
```

Per-monitor capture and entry placement are supported on Windows and on Hyprland with layer-shell capture and wlroots emulation. Other capture backends continue to use the legacy directional selector.

### Keyboard layout when sending to a wlroots computer
Lan Mouse forwards key *positions*, so the receiving machine decides which character each key
types. Expand a client in the Lan Mouse window and choose **keyboard layout**. The choice is saved for
that remote computer and sent before typing begins. **Automatic (Windows)** follows the active
input language of the app in focus on the sending computer; it recognizes Spanish (Spain), Spanish
(Latin America), and Portuguese (Brazil). If Windows is using another layout, or the sender runs
Linux or macOS, choose a layout manually.

The selector offers Spanish (Spain), Portuguese (Brazil), and Spanish (Latin America). This matters
when the source and destination layouts differ: for example, a Spanish keyboard in front of a `br`
desktop can make `ñ` come out as `ç`. The receiver applies the selected map through its virtual
keyboard when it uses the wlroots backend (Hyprland, Sway, and similar compositors). Other receiving
backends continue to use the receiving operating system's active layout.

Automatic detection reads the Windows input language of the focused app; it does not identify which
physical keyboard produced a key. If two keyboards with different layouts are used at the same time,
select the layout you want for that remote computer or switch the active Windows input language.

The top-level `keyboard_layout` option remains available as a receiver-side fallback. It is useful
for manual configuration or the `test-emulation` command:

```toml
keyboard_layout = "es"
# keyboard_variant = "dvorak"   # optional
```

The names are the ones from `xkbcli list` (the `layout` and `variant` fields). The global option
sets the receiver's initial virtual-keyboard map. A per-client layout temporarily overrides it
while that sender controls the receiver; leaving the remote restores the initial map. A layout XKB
does not know is logged as an error and the compositor's keymap is used instead. This option is
only used by the `wlroots` emulation backend.

## Roadmap
- [x] Tauri graphical frontend
- [x] respect xdg-config-home for config file location.
- [x] IP Address switching
- [x] Liveness tracking Automatically ungrab mouse when client unreachable
- [x] Liveness tracking: Automatically release keys, when server offline
- [x] MacOS KeyCode Translation
- [x] Libei Input Capture
- [x] MacOS Input Capture
- [x] Windows Input Capture
- [x] Encryption
- [ ] X11 Input Capture
- [ ] Latency measurement and visualization
- [ ] Bandwidth usage measurement and visualization
- [x] Clipboard text sharing (Windows and Linux)
- [ ] Clipboard image sharing
- [x] Clipboard file sharing


## Detailed OS Support

In order to use a device for sending events, an **input-capture** backend is required, while receiving events requires
a supported **input-emulation** *and* **input-capture** backend.

A suitable backend is chosen automatically based on the active desktop environment / compositor.

The following sections detail the emulation and capture backends provided by lan-mouse and their support in desktop environments / operating systems.

### Input Emulation Support

| Desktop / Backend         | wlroots                  | libei                    | remote-desktop portal    | windows                  |   macos                                | x11                |
|---------------------------|--------------------------|--------------------------|--------------------------|--------------------------|----------------------------------------|--------------------|
| Wayland (wlroots)         | :heavy_check_mark:       |                          |                          |                          |                                        |                    |
| Wayland (KDE)             |                          | :heavy_check_mark:       | :heavy_check_mark:       |                          |                                        |                    |
| Wayland (Gnome)           |                          | :heavy_check_mark:       | :heavy_check_mark:       |                          |                                        |                    |
| Windows                   |                          |                          |                          | :heavy_check_mark:       |                                        |                    |
| MacOS                     |                          |                          |                          |                          |   :heavy_check_mark:                   |                    |
| X11                       |                          |                          |                          |                          |                                        | :heavy_check_mark: |

- `wlroots`: This backend makes use of the [wlr-virtual-pointer-unstable-v1](https://wayland.app/protocols/wlr-virtual-pointer-unstable-v1) and [virtual-keyboard-unstable-v1](https://wayland.app/protocols/virtual-keyboard-unstable-v1) protocols and is supported by most wlroots based compositors.
- `libei`: This backend uses [libei](https://gitlab.freedesktop.org/libinput/libei) and is supported by GNOME >= 45 or KDE Plasma >= 6.1.
- `xdp`: This backend uses the [freedesktop remote-desktop-portal](https://flatpak.github.io/xdg-desktop-portal/#gdbus-org.freedesktop.portal.RemoteDesktop) and is supported on GNOME and Plasma.
- `x11`: Backend for X11 sessions.
- `windows`: Backend for Windows.
- `macos`: Backend for MacOS.



### Input Capture Support

| Desktop / Backend         | layer-shell              | libei                    | windows                  |   macos                                | x11 |
|---------------------------|--------------------------|--------------------------|--------------------------|----------------------------------------|-----|
| Wayland (wlroots)         | :heavy_check_mark:       |                          |                          |                                        |     |
| Wayland (KDE)             | :heavy_check_mark:       | :heavy_check_mark:       |                          |                                        |     |
| Wayland (Gnome)           |                          | :heavy_check_mark:       |                          |                                        |     |
| Windows                   |                          |                          | :heavy_check_mark:       |                                        |     |
| MacOS                     |                          |                          |                          |   :heavy_check_mark:                   |     |
| X11                       |                          |                          |                          |                                        | WIP |

- `layer-shell`: This backend creates a single pixel wide window on the edges of Displays to capture the cursor using the [layer-shell protocol](https://wayland.app/protocols/wlr-layer-shell-unstable-v1).
- `libei`: This backend uses [libei](https://gitlab.freedesktop.org/libinput/libei) and is supported by GNOME >= 45 or KDE Plasma >= 6.1.
- `windows`: Backend for input capture on Windows.
- `macos`: Backend for input capture on MacOS.
- `x11`: TODO (not yet supported)
