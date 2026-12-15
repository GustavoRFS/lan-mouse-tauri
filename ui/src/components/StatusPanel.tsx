import { sendRequest } from "../lib/lanMouse";
import type { FrontendState } from "../state/frontendState";

interface Props { state: FrontendState }

function StatusRow({ title, status, request }: { title: string; status: string | null; request: "EnableCapture" | "EnableEmulation" }) {
  const enabled = status === "Enabled";
  return (
    <div className={`status-row ${enabled ? "ok" : status ? "warning" : "pending"}`}>
      <span className="status-dot" />
      <div className="status-copy"><strong>{title}</strong><small>{enabled ? "Enabled" : status ? "Disabled · required for device connections" : "Waiting for service state"}</small></div>
      {status && !enabled && <button className="button subtle" onClick={() => void sendRequest(request)}>Re-enable</button>}
    </div>
  );
}

export function StatusPanel({ state }: Props) {
  return (
    <section className="surface status-panel">
      <div className="panel-heading compact-heading"><div><p className="eyebrow">INPUT</p><h2>Capture status</h2></div></div>
      <div className="status-grid"><StatusRow title="Input capture" status={state.captureStatus} request="EnableCapture" /><StatusRow title="Input emulation" status={state.emulationStatus} request="EnableEmulation" /></div>
    </section>
  );
}
