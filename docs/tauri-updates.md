# Tauri updates

Lan Mouse uses the Tauri updater plugin and GitHub Releases as a static update
server. The desktop app checks for updates when the user selects **General →
Software updates → Check**. Available updates are downloaded, signature-checked,
installed, and followed by an app restart.

## Supported update packages

The release workflow publishes signed updater packages for:

- Windows x86_64, using the NSIS setup executable.
- Linux x86_64 and aarch64, using AppImage.

The release workflow continues to publish the other existing packages (including
Debian and MSI installers), but those package formats are not updater targets.
macOS and NixOS are out of scope for this phase only; their support is deferred
and can be resumed later. This does not remove their existing code or support
from the repository.

## Release process

1. Keep the versions in `tauri.conf.json`, `Cargo.toml`, and `ui/package.json`
   aligned.
2. For a public stable release, push a `v<version>` tag matching the version in
   `tauri.conf.json` (for example, `v0.11.0`). The release workflow rejects a
   mismatched tag.
3. GitHub Actions builds signed AppImage and NSIS packages, then creates
   `latest.json` with the package URLs and signatures. The manifest and packages
   are attached to the GitHub Release.
4. The app reads
   `https://github.com/GustavoRFS/lan-mouse-tauri/releases/latest/download/latest.json`.
   GitHub's `latest` URL selects the most recent non-prerelease release, so
development prereleases do not become production updates. This repository does
not have a published release yet; update checks become available after the first
stable Tauri tag is built and published.

`scripts/generate_updater_manifest.py` fails the release if a package or its
signature is missing. It uses the same tag and asset names as the release
workflow.

## Signing key

Tauri verifies every update with the public key in `tauri.conf.json`. The matching
private key is available to release builds only through the repository Actions
secret `TAURI_SIGNING_PRIVATE_KEY`; never commit the key or expose its value in
logs. Keep a separate secure backup of the private key (by default the Tauri
signer stores it at `%USERPROFILE%\.tauri\lan-mouse-updater.key` on Windows or
`~/.tauri/lan-mouse-updater.key` on Linux/macOS). Losing the private key prevents
publishing trusted updates to installations using this public key.

The first Tauri release is a new installation channel. Existing GTK packages do
not have the Tauri updater and therefore must first be replaced by a Tauri
installer; later Tauri releases can use the in-app updater.
