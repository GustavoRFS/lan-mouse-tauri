import { useEffect, useState } from "react";
import { sendRequest } from "../lib/lanMouse";
import type { FrontendState } from "../state/frontendState";

interface Props {
  state: FrontendState;
  onDismiss(fingerprint: string): void;
}

export function AuthorizationPanel({ state, onDismiss }: Props) {
  const pendingFingerprint = state.pendingAuthorization[0] ?? null;
  const [description, setDescription] = useState("");
  const [fingerprint, setFingerprint] = useState("");
  const [manualOpen, setManualOpen] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (pendingFingerprint) {
      setFingerprint(pendingFingerprint);
      setDescription("");
      setError("");
    }
  }, [pendingFingerprint]);

  const authorize = () => {
    const cleanFingerprint = fingerprint.trim();
    const cleanDescription = description.trim();
    if (!cleanFingerprint || !cleanDescription) {
      setError("Enter a name and a certificate fingerprint.");
      return;
    }
    void sendRequest({ AuthorizeKey: [cleanDescription, cleanFingerprint] }).then(() => {
      setManualOpen(false);
      setDescription("");
      if (pendingFingerprint === cleanFingerprint) onDismiss(cleanFingerprint);
    }).catch((reason: unknown) => setError(String(reason)));
  };

  return <>
    <section className="surface authorization-panel">
      <div className="panel-heading"><div><p className="eyebrow">TRUST</p><h2>Authorized devices</h2></div><button className="button subtle" onClick={() => { setFingerprint(""); setDescription(""); setManualOpen((open) => !open); }}>＋ Add</button></div>
      {manualOpen && <div className="authorization-form">
        <label className="field-block"><span>Device name</span><input value={description} onChange={(event) => setDescription(event.currentTarget.value)} placeholder="My laptop" /></label>
        <label className="field-block"><span>Certificate fingerprint</span><textarea value={fingerprint} onChange={(event) => setFingerprint(event.currentTarget.value)} rows={3} placeholder="Paste the fingerprint shared by the other device" /></label>
        {error && <p className="field-error">{error}</p>}
        <div className="form-actions"><button className="button subtle" onClick={() => setManualOpen(false)}>Cancel</button><button className="button primary" onClick={authorize}>Authorize device</button></div>
      </div>}
      {Object.keys(state.authorizedKeys).length === 0 ? <p className="authorization-empty">No devices are trusted yet. Each side must authorize the other device.</p> : <div className="authorized-list">{Object.entries(state.authorizedKeys).map(([key, name]) => <div className="authorized-item" key={key}><div><strong>{name || "Unnamed device"}</strong><code>{key}</code></div><button className="button danger" onClick={() => void sendRequest({ RemoveAuthorizedKey: key })}>Remove</button></div>)}</div>}
    </section>

    {pendingFingerprint && <div className="modal-backdrop" role="presentation">
      <section className="authorization-dialog" role="dialog" aria-modal="true" aria-labelledby="authorization-title">
        <div className="dialog-icon">⌁</div><p className="eyebrow">NEW DEVICE</p><h2 id="authorization-title">Authorize this computer?</h2>
        <p className="dialog-copy">A device is requesting an encrypted connection. Confirm its fingerprint using a trusted channel before authorizing.</p>
        <label className="field-block"><span>Device name</span><input autoFocus value={description} onChange={(event) => setDescription(event.currentTarget.value)} placeholder="Computer name" /></label>
        <label className="field-block"><span>Certificate fingerprint</span><textarea value={fingerprint} onChange={(event) => setFingerprint(event.currentTarget.value)} rows={4} /></label>
        {error && <p className="field-error">{error}</p>}
        <div className="form-actions"><button className="button subtle" onClick={() => onDismiss(pendingFingerprint)}>Not now</button><button className="button primary" onClick={authorize}>Authorize</button></div>
      </section>
    </div>}
  </>;
}
