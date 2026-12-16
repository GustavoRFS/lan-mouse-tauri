import { useEffect, useEffectEvent, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

export function UpdatePanel() {
  const [supported, setSupported] = useState(false);
  const [update, setUpdate] = useState<Update | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const panel = useRef<HTMLDivElement>(null);
  const operationInProgress = useRef(false);

  useEffect(() => {
    void invoke<boolean>("updater_supported").then(setSupported).catch((error: unknown) => {
      console.warn("Could not determine whether this installation supports updates", error);
    });
  }, []);

  const checkForUpdates = async () => {
    if (operationInProgress.current) return;
    operationInProgress.current = true;
    setBusy(true);
    setMessage("Checking for updates…");
    try {
      await update?.close();
      setUpdate(null);
      const available = await check();
      if (available) {
        setUpdate(available);
        setMessage(`Version ${available.version} is available.`);
      } else {
        setMessage("Lan Mouse is up to date.");
      }
    } catch (error) {
      setMessage(`Could not check for updates: ${String(error)}`);
    } finally {
      operationInProgress.current = false;
      setBusy(false);
    }
  };

  const installUpdate = async () => {
    if (!update || operationInProgress.current) return;
    operationInProgress.current = true;
    setBusy(true);
    setMessage("Preparing update…");
    try {
      let downloaded = 0;
      let contentLength: number | undefined;
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          contentLength = event.data.contentLength;
          setMessage("Downloading update…");
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          if (contentLength) {
            const percent = Math.min(100, Math.round((downloaded / contentLength) * 100));
            setMessage(`Downloading update… ${percent}%`);
          }
        } else {
          setMessage("Installing update…");
        }
      });
      await update.close();
      setUpdate(null);
      setMessage("Update installed. Restarting Lan Mouse…");
      await relaunch();
    } catch (error) {
      setMessage(`Could not install the update: ${String(error)}`);
    } finally {
      operationInProgress.current = false;
      setBusy(false);
    }
  };

  const checkFromTray = useEffectEvent(() => {
    panel.current?.focus();
    if (supported) void checkForUpdates();
  });

  useEffect(() => {
    const listener = listen("tray-check-updates", () => checkFromTray());
    void listener.catch((error: unknown) => console.warn("Could not listen for update checks from the tray", error));
    return () => { void listener.then((unlisten) => unlisten(), () => {}); };
  }, []);

  return (
    <div ref={panel} className="update-setting" tabIndex={-1} aria-live="polite">
      <div className="update-copy">
        <strong>Software updates</strong>
        <small>{supported ? message || "Check GitHub Releases for a signed update." : "In-app updates are available for AppImage and Windows NSIS installs."}</small>
      </div>
      {supported && update ? (
        <button className="button subtle" onClick={() => void installUpdate()} disabled={busy}>
          {busy ? "Installing…" : `Install ${update.version}`}
        </button>
      ) : supported ? (
        <button className="button subtle" onClick={() => void checkForUpdates()} disabled={busy}>
          {busy ? "Checking…" : "Check"}
        </button>
      ) : null}
    </div>
  );
}
