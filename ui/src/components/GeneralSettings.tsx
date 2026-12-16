import { useEffect, useState } from "react";
import { isPermissionGranted, requestPermission } from "@tauri-apps/plugin-notification";
import { sendRequest } from "../lib/lanMouse";
import type { FrontendState } from "../state/frontendState";
import { UpdatePanel } from "./UpdatePanel";
import { ShortcutRecorder } from "./ShortcutRecorder";

interface Props { state: FrontendState; hostname: string }

export function GeneralSettings({ state, hostname }: Props) {
  const [portDraft, setPortDraft] = useState("");
  const [portDirty, setPortDirty] = useState(false);
  const [notificationsAllowed, setNotificationsAllowed] = useState(false);
  useEffect(() => {
    if (state.port !== null) setPortDraft(String(state.port));
  }, [state.port]);
  useEffect(() => { void isPermissionGranted().then(setNotificationsAllowed).catch(() => {}); }, []);

  const copy = async (value: string | null) => {
    if (!value) return;
    try { await navigator.clipboard.writeText(value); } catch (error) { console.warn("Clipboard unavailable", error); }
  };
  const submitPort = () => {
    if (!portDirty) return;
    setPortDirty(false);
    const port = Number(portDraft);
    if (Number.isInteger(port) && port > 0 && port <= 65535) void sendRequest({ ChangePort: port });
    else setPortDraft(String(state.port ?? 4242));
  };

  return (
    <section className="surface general-settings">
      <div className="panel-heading">
        <div><p className="eyebrow">THIS COMPUTER</p><h2>General</h2></div>
        <span className={`service-pill ${state.serviceConnected ? "online" : "offline"}`}><i />{state.serviceConnected ? "Service online" : "Connecting"}</span>
      </div>
      <div className="general-grid">
        <div className="field-block"><label>Computer name</label><button className="copy-value" onClick={() => void copy(hostname)} disabled={!hostname}><span>{hostname || "Detecting computer name…"}</span><span className="copy-icon">Copy</span></button></div>
        <div className="field-block"><label>Listening port</label><div className="port-editor"><input aria-label="Listening port" type="number" min="1" max="65535" value={portDraft} placeholder="4242" onChange={(event) => { setPortDirty(true); setPortDraft(event.currentTarget.value); }} onBlur={submitPort} onKeyDown={(event) => event.key === "Enter" && event.currentTarget.blur()} /><span className="field-hint">TCP + UDP</span></div>{state.portError && <small className="field-error">{state.portError}</small>}</div>
        <div className="field-block fingerprint-field"><label>Device fingerprint</label><button className="copy-value fingerprint-value" onClick={() => void copy(state.publicKeyFingerprint)} disabled={!state.publicKeyFingerprint}><span>{state.publicKeyFingerprint || "Waiting for certificate…"}</span><span className="copy-icon">Copy</span></button></div>
        <label className="toggle-row clipboard-toggle"><span><strong>Share clipboard</strong><small>Synchronize copied items with trusted devices</small></span><input type="checkbox" checked={state.clipboardSharing ?? false} disabled={state.clipboardSharing === null} onChange={(event) => void sendRequest({ SetClipboardSharing: event.currentTarget.checked })} /></label>
        <label className="toggle-row setting-divider"><span><strong>Arrange monitors</strong><small>Route pointer movement using the shared monitor grid</small></span><input type="checkbox" checked={state.monitorGridEnabled} onChange={(event) => void sendRequest({ SetMonitorGridEnabled: event.currentTarget.checked })} /></label>
        <div className="shortcut-setting"><div><strong>Next computer shortcut</strong><small>Switch to the next active computer in your layout</small></div><ShortcutRecorder label="Next computer shortcut" value={state.nextScreenShortcut} onChange={(shortcut) => void sendRequest({ SetNextScreenShortcut: shortcut })} /><small id="next-computer-shortcut-hint" className="field-hint">Use a modifier and a key. Press Backspace or Delete to clear.</small></div>
        <div className="notification-setting"><span><strong>Desktop notifications</strong><small>{notificationsAllowed ? "Notifications are enabled" : "Show connection and transfer alerts outside this window"}</small></span>{!notificationsAllowed && <button className="button subtle" onClick={() => void requestPermission().then((permission) => setNotificationsAllowed(permission === "granted"))}>Enable</button>}</div>
        <UpdatePanel />
      </div>
    </section>
  );
}
