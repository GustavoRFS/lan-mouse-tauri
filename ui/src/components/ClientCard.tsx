import { useEffect, useState } from "react";
import { sendRequest } from "../lib/lanMouse";
import type { ClientEntry, FrontendState } from "../state/frontendState";
import type { Position } from "../types/ipc";
import { AudioSettings } from "./AudioSettings";
import { ShortcutRecorder } from "./ShortcutRecorder";

interface Props { client: ClientEntry; frontend: FrontendState }
const positions: Position[] = ["left", "right", "top", "bottom"];

export function ClientCard({ client, frontend }: Props) {
  const [hostname, setHostname] = useState(client.config.hostname ?? "");
  const [port, setPort] = useState(String(client.config.port));
  useEffect(() => setHostname(client.config.hostname ?? ""), [client.config.hostname]);
  useEffect(() => setPort(String(client.config.port)), [client.config.port]);

  const title = client.config.hostname || client.state.dns_ips[0] || client.state.ips[0] || "New connection";
  const peerStatus = client.state.resolving ? "Resolving" : client.state.alive ? "Available" : "Not connected";
  const commit = client.state.peer_commit?.map((byte) => String.fromCharCode(byte)).join("") ?? "unknown";
  const saveHostname = () => void sendRequest({ UpdateHostname: [client.handle, hostname.trim() || null] });
  const savePort = () => {
    const value = Number(port);
    if (Number.isInteger(value) && value > 0 && value <= 65535) void sendRequest({ UpdatePort: [client.handle, value] });
    else setPort(String(client.config.port));
  };

  return (
    <details className={`client-card ${client.state.active ? "client-active" : ""}`}>
      <summary className="client-summary">
        <span className="client-switch" onClick={(event) => event.stopPropagation()}><input aria-label={`Enable ${title}`} type="checkbox" checked={client.state.active} onChange={(event) => void sendRequest({ Activate: [client.handle, event.currentTarget.checked] })} /></span>
        <span className="client-main-label"><strong>{title}</strong><small>{client.config.pos} edge · {peerStatus}{client.state.active_addr ? ` · ${client.state.active_addr}` : ""}</small></span>
        <span className={`client-badge ${client.state.active ? "active" : "inactive"}`}>{client.state.active ? "Active" : "Inactive"}</span>
        {client.state.resolving && <span className="spinner" aria-label="Resolving host" />}
        <span className="chevron" aria-hidden="true">⌄</span>
      </summary>
      <div className="client-content">
        <div className="client-fields">
          <label className="field-block"><span>Hostname or address</span><input value={hostname} placeholder="computer.local" onChange={(event) => setHostname(event.currentTarget.value)} onBlur={saveHostname} onKeyDown={(event) => event.key === "Enter" && event.currentTarget.blur()} /></label>
          <label className="field-block port-field"><span>Port</span><input type="number" min="1" max="65535" value={port} onChange={(event) => setPort(event.currentTarget.value)} onBlur={savePort} onKeyDown={(event) => event.key === "Enter" && event.currentTarget.blur()} /></label>
          <label className="field-block"><span>Screen edge</span><select value={client.config.pos} onChange={(event) => void sendRequest({ UpdatePosition: [client.handle, event.currentTarget.value as Position] })}>{positions.map((position) => <option key={position} value={position}>{position[0].toUpperCase() + position.slice(1)}</option>)}</select></label>
          <label className="field-block"><span>Keyboard layout</span><select value={client.config.keyboard_layout ?? ""} onChange={(event) => void sendRequest({ UpdateKeyboardLayout: [client.handle, event.currentTarget.value || null] })}><option value="">Automatic (Windows)</option><option value="es">Spanish (Spain)</option><option value="br">Portuguese (Brazil)</option><option value="latam">Spanish (Latin America)</option></select></label>
        </div>
        <div className="shortcut-setting peer-shortcut-setting"><div><strong>Switch to this computer</strong><small>Optional global shortcut for this peer</small></div><ShortcutRecorder label={`Shortcut for ${title}`} value={client.config.switch_shortcut} onChange={(shortcut) => void sendRequest({ SetClientSwitchShortcut: [client.handle, shortcut] })} /><small className="field-hint">Use a modifier and a key. Press Backspace or Delete to clear.</small></div>
        <div className="client-meta"><div><span>Resolved addresses</span><strong>{client.state.ips.length ? client.state.ips.join(" · ") : "No addresses resolved"}</strong></div><div><span>Peer version</span><strong className={client.state.peer_commit ? "" : "muted"}>{commit}</strong></div><button className="button subtle" onClick={() => void sendRequest({ ResolveDns: client.handle })} disabled={client.state.resolving}>Resolve DNS</button></div>
        <div className="subsection-heading"><div><p className="eyebrow">PER PEER</p><h3>Audio</h3></div></div>
        <AudioSettings config={client.config.audio} devices={frontend.audioDevices} status={frontend.audioPeerStatus[client.handle]} onChange={(audio) => void sendRequest({ UpdateAudioConfig: [client.handle, audio] })} />
        <div className="client-footer"><span>Peer fingerprint: {client.state.peer_fingerprint ?? "Not authenticated"}</span><button className="button danger" onClick={() => void sendRequest({ Delete: client.handle })}>Remove computer</button></div>
      </div>
    </details>
  );
}
