import { useEffect, useReducer, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { isPermissionGranted, sendNotification } from "@tauri-apps/plugin-notification";
import { ConnectionList } from "./components/ConnectionList";
import { GeneralSettings } from "./components/GeneralSettings";
import { StatusPanel } from "./components/StatusPanel";
import { listenFrontendEvents, sendRequest } from "./lib/lanMouse";
import { initialFrontendState, reduceFrontendState } from "./state/frontendState";
import { AuthorizationPanel } from "./components/AuthorizationPanel";
import { MonitorGridEditor } from "./components/MonitorGridEditor";
import { MacPrivacyPanel } from "./components/MacPrivacyPanel";

export function App() {
  const [state, dispatch] = useReducer(reduceFrontendState, initialFrontendState);
  const [hostname, setHostname] = useState("");
  const lastNotified = useRef(0);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void invoke<string>("local_hostname").then((value) => { if (!disposed) setHostname(value); }).catch((error: unknown) => console.warn("Could not read local hostname", error));
    void listenFrontendEvents((event) => dispatch({ type: "service_event", event })).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
      return sendRequest("Sync");
    }).then(() => sendRequest("EnumerateAudioDevices")).catch((error: unknown) => dispatch({ type: "service_event", event: { Error: String(error) } }));
    return () => { disposed = true; unlisten?.(); };
  }, []);

  useEffect(() => {
    const notice = state.notices[state.notices.length - 1];
    if (!notice || notice.id <= lastNotified.current) return;
    lastNotified.current = notice.id;
    if (document.visibilityState === "visible") return;
    void isPermissionGranted().then((granted) => {
      if (granted) sendNotification({ title: notice.title, body: notice.detail });
    }).catch((error: unknown) => console.debug("Could not send desktop notification", error));
  }, [state.notices]);

  return (
    <main className="app-shell">
      <header className="topbar"><div className="brand-mark" aria-hidden="true"><span>LM</span></div><div className="brand-copy"><p className="eyebrow">SOFTWARE KVM</p><h1>Lan Mouse</h1><p>One keyboard and mouse, across your computers.</p></div><span className={`connection-pill ${state.serviceConnected ? "online" : "offline"}`}><i />{state.serviceConnected ? "Ready" : "Starting service"}</span></header>
      {state.notices.length > 0 && <div className="notice-stack" aria-live="polite">{state.notices.slice(-3).map((notice) => <div key={notice.id} className={`notice ${notice.kind}`}><span className="notice-mark">{notice.kind === "error" ? "!" : notice.kind === "warning" ? "⚠" : "i"}</span><div><strong>{notice.title}</strong><p>{notice.detail}</p></div></div>)}</div>}
      <div className="dashboard-grid"><div className="main-column"><ConnectionList state={state} /><MonitorGridEditor state={state} /></div><aside className="side-column"><StatusPanel state={state} /><MacPrivacyPanel state={state} /><GeneralSettings state={state} hostname={hostname} /><AuthorizationPanel state={state} onDismiss={(fingerprint) => dispatch({ type: "dismiss_authorization", fingerprint })} /></aside></div>
      <footer className="app-footer"><span>Local network</span><span>·</span><span>Authenticated device connections</span></footer>
    </main>
  );
}
