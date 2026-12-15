import { sendRequest } from "../lib/lanMouse";
import type { FrontendState } from "../state/frontendState";
import { ClientCard } from "./ClientCard";

export function ConnectionList({ state }: { state: FrontendState }) {
  return (
    <section className="surface connections-panel">
      <div className="panel-heading"><div><p className="eyebrow">NETWORK</p><h2>Connections</h2></div><button className="button primary" onClick={() => void sendRequest("Create")}>＋ Add computer</button></div>
      {!state.hasSnapshot ? (
        <div className="list-state"><span className="spinner large" /><p>Loading saved connections…</p></div>
      ) : state.clients.length === 0 ? (
        <div className="list-state empty-connections"><div className="empty-icon">↔</div><strong>No computers configured</strong><p>Add another computer to share your mouse and keyboard.</p><button className="button primary" onClick={() => void sendRequest("Create")}>Add your first computer</button></div>
      ) : <div className="client-list">{state.clients.map((client) => <ClientCard key={client.handle} client={client} frontend={state} />)}</div>}
    </section>
  );
}
