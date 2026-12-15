import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { FrontendState } from "../state/frontendState";

export function MacPrivacyPanel({ state }: { state: FrontendState }) {
  const isMac = navigator.platform.toLowerCase().includes("mac");
  const [granted, setGranted] = useState(false);
  useEffect(() => {
    if (!isMac) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<boolean>("accessibility-state-changed", ({ payload }) => setGranted(payload)).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    });
    void invoke<boolean>("macos_accessibility_granted").then((value) => { if (!disposed) setGranted(value); }).catch(() => {});
    return () => { disposed = true; unlisten?.(); };
  }, [isMac]);

  if (!isMac) return null;
  const needsRestart = granted && (state.captureStatus !== "Enabled" || state.emulationStatus !== "Enabled");
  return <section className={`surface privacy-panel ${granted && !needsRestart ? "privacy-ready" : "privacy-warning"}`}>
    <div className="panel-heading"><div><p className="eyebrow">MACOS PERMISSIONS</p><h2>Accessibility</h2></div><span className="privacy-state">{needsRestart ? "Restart required" : granted ? "Granted" : "Required"}</span></div>
    <div className="privacy-content"><p>{needsRestart ? "Permission is granted. Restart Lan Mouse so input capture and emulation can reconnect." : granted ? "Lan Mouse can capture and emulate input." : "Grant Accessibility permission to share mouse and keyboard input."}</p>
      {needsRestart ? <button className="button primary" onClick={() => void invoke("restart_after_accessibility_grant")}>Relaunch Lan Mouse</button> : !granted && <button className="button primary" onClick={() => void invoke("open_macos_accessibility_settings")}>Open Privacy Settings</button>}
    </div>
  </section>;
}
