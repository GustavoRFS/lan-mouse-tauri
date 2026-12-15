# Clipboard Sharing Design

## Goal

Share clipboard content between Lan Mouse peers on Windows and Linux. Plain text, native clipboard images, and copied files and folders are supported.

## User behavior

- A visible “Share clipboard” control in the Tauri frontend enables or pauses synchronization. It is enabled by default and its value is saved in the Lan Mouse configuration.
- While enabled, a local plain-text clipboard change is sent to every directly connected, authenticated peer. This includes accepted incoming sessions whose fingerprints are authorized and connected outgoing client sessions. Pointer-capture selection does not restrict clipboard recipients.
- A received text update replaces the local clipboard text. The update is not relayed to other peers. Lan Mouse does not keep clipboard history or send a clipboard snapshot on startup or when a peer reconnects; only changes observed while sharing is enabled are sent.
- Disabling sharing stops outgoing synchronization and prevents incoming updates from changing the local clipboard. It does not clear the current clipboard.
- Clipboard content is sent only over the existing authenticated DTLS peer sessions. Peers that do not advertise clipboard protocol support are not sent clipboard payloads.
- Clipboard text is UTF-8 and limited to 256 KiB per update. Only plain text is read; file URI lists are not flattened into text. Invalid, incomplete, duplicate, or oversized messages are ignored. A failure to send to one peer does not prevent delivery to other peers.
- Native image copies are encoded as PNG and limited to 8 MiB per update. An image file copied in a file manager remains a file clipboard item. Images are sent only to peers that advertise image support.
- Files and folders copied in a file manager are offered to peers without a size limit. On Windows, Explorer receives OLE virtual files and downloads them only when pasted, with its progress dialog; applications that only accept local paths cannot paste them. On Linux, GTK3 advertises the names immediately and transfers file contents into a temporary folder only when a paste target requests the file URIs. The GTK3 selection callback pumps the GLib main loop while the requested transfer completes. Downloaded files stay alive until the clipboard offer is replaced or Lan Mouse exits. macOS currently materializes files before publishing paths; that adapter is outside the active migration scope. A failed transfer shows a notification with the cause. See `docs/superpowers/specs/2026-10-21-clipboard-file-transfer-design.md`.

## Architecture

- The Tauri Rust adapter uses native clipboard APIs through `clipboard-rs`; its watcher remains active while the settings window is hidden. On Wayland this requires a compositor that supports the data-control protocol. Linux publishes lazy file targets through GTK3 selection callbacks, sharing the GTK generation already used by Tauri's WebKit runtime. The settings UI remains Tauri. The watcher suppresses change notifications caused by applying a remote update.
- The Tauri webview uses native Tauri commands and events. The Rust adapter connects to the service through the existing local IPC, and text is bounded before it crosses that interface.
- The daemon distributes local updates over its existing outgoing and incoming DTLS sessions. Incoming clipboard events are applied by the Tauri adapter without forwarding them to other peers.
- Clipboard wire messages use a separate, versioned variable-length frame format. The fixed-size `ProtoEvent` format remains for mouse and keyboard input. Clipboard frames are at most 1200 bytes, split into chunks, tagged with a 128-bit update ID, reassembled with a 256 KiB text or 8 MiB image per-update limit and 32 MiB global memory cap, and acknowledged so lost chunks can be retried. At most 64 incomplete updates are held globally; incomplete transfers expire after 30 seconds, and newer updates from the same origin supersede older pending updates.
- File contents do not use the DTLS session. A file offer carries a token; the pasting device fetches the files from the copying device's daemon with TLS on TCP, on the same port number as the DTLS listener, and accepts only the certificate of the DTLS session the offer arrived on.
- A small capability message is exchanged after connection establishment. Older versions ignore the unknown capability message and never receive clipboard payload frames.
- The same update ID is retained during retries and remembered in a 128-entry deduplication cache for 10 minutes. Applying a remote update does not emit a new local clipboard update, preventing echo loops.

## Stages

1. **Text:** native clipboard monitoring, persistent enable switch (default on), local IPC, capability negotiation, bounded reliable text frames, delivery to directly connected peers, duplicate/echo handling, and documentation.
2. **Images:** identify and preserve the supported image MIME representation, transfer binary payloads using bounded chunks and checksums, and publish the received image to the local clipboard.
3. **Files:** announce copied files and folders, publish them as native clipboard file items that fetch their manifest and contents from the copying device on paste, and report failed transfers.

Image and file clipboard formats and binary lifetime requirements differ from UTF-8 text. File transfer needs its own limits and cleanup behavior.
