import { useEffect, useMemo, useRef, useState } from "react";
import type { DragEvent } from "react";
import { sendRequest } from "../lib/lanMouse";
import type { FrontendState } from "../state/frontendState";
import type { GridPosition, MonitorDescriptor, MonitorGridEntry } from "../types/ipc";

interface Props { state: FrontendState }

interface MonitorDrag {
  entry: MonitorGridEntry;
  position: GridPosition;
  pointerX: number;
  pointerY: number;
  cellWidth: number;
  cellHeight: number;
}

export function MonitorGridEditor({ state }: Props) {
  const peers = state.clients.filter((client) => client.config.hostname || client.state.peer_fingerprint);
  const [selectedHandle, setSelectedHandle] = useState<number | null>(null);
  const [message, setMessage] = useState("");
  const gridElement = useRef<HTMLDivElement | null>(null);
  const monitorDrag = useRef<MonitorDrag | null>(null);
  const owner = state.publicKeyFingerprint ?? state.monitorGrid?.origin_fingerprint ?? "";

  useEffect(() => {
    if (selectedHandle === null || !peers.some((peer) => peer.handle === selectedHandle)) {
      setSelectedHandle(peers[0]?.handle ?? null);
    }
  }, [selectedHandle, state.clients]);

  useEffect(() => {
    if (!state.monitorGridEnabled || !state.monitorGrid || !owner) return;
    const entries = [...state.monitorGrid.entries];
    let changed = false;
    for (const monitor of state.localMonitorCatalog) {
      if (entries.some((entry) => entry.owner_fingerprint === owner && entry.monitor_id === monitor.id)) continue;
      if (entries.length >= 256) break;
      entries.push({ owner_fingerprint: owner, monitor_id: monitor.id, position: nextPosition(entries) });
      changed = true;
    }
    for (const [fingerprint, monitors] of Object.entries(state.remoteMonitorCatalogs)) {
      if (fingerprint === owner) continue;
      for (const monitor of monitors) {
        if (entries.some((entry) => entry.owner_fingerprint === fingerprint && entry.monitor_id === monitor.id)) continue;
        if (entries.length >= 256) break;
        entries.push({ owner_fingerprint: fingerprint, monitor_id: monitor.id, position: nextPosition(entries) });
        changed = true;
      }
    }
    if (changed) {
      setMessage("Adding discovered displays to the saved layout…");
      void sendRequest({ UpdateMonitorGrid: { ...state.monitorGrid, revision: state.monitorGrid.revision + 1, origin_fingerprint: owner, entries } });
    }
  }, [state.monitorGridEnabled, state.monitorGrid, state.localMonitorCatalog, state.remoteMonitorCatalogs, owner]);

  const displayByOwner = useMemo(() => {
    const map = new Map<string, Map<string, MonitorDescriptor>>();
    map.set(owner, new Map(state.localMonitorCatalog.map((monitor) => [monitor.id, monitor] as const)));
    for (const [fingerprint, monitors] of Object.entries(state.remoteMonitorCatalogs)) {
      map.set(fingerprint, new Map(monitors.map((monitor) => [monitor.id, monitor] as const)));
    }
    return map;
  }, [owner, state.localMonitorCatalog, state.remoteMonitorCatalogs]);

  const initializeGrid = () => {
    if (!owner || state.localMonitorCatalog.length === 0) {
      setMessage("Local display information is not available yet.");
      return;
    }
    const xPositions = [...new Set(state.localMonitorCatalog.flatMap((monitor) => monitor.native_position ? [monitor.native_position.x] : []))].sort((a, b) => a - b);
    const yPositions = [...new Set(state.localMonitorCatalog.flatMap((monitor) => monitor.native_position ? [monitor.native_position.y] : []))].sort((a, b) => a - b);
    const entries: MonitorGridEntry[] = [];
    for (const monitor of [...state.localMonitorCatalog].sort((a, b) => a.id.localeCompare(b.id))) {
      const native = monitor.native_position;
      const position = native
        ? { x: xPositions.indexOf(native.x), y: yPositions.indexOf(native.y) }
        : { x: entries.reduce((max, entry) => Math.max(max, entry.position.x), -1) + 1, y: 0 };
      while (entries.some((entry) => entry.position.x === position.x && entry.position.y === position.y)) position.x += 1;
      entries.push({ owner_fingerprint: owner, monitor_id: monitor.id, position });
    }
    void sendRequest({ UpdateMonitorGrid: { revision: 1, origin_fingerprint: owner, entries } });
    setMessage("Creating layout from the local display arrangement…");
  };

  const moveTo = (entry: MonitorGridEntry, position: GridPosition) => {
    if (!state.monitorGrid || entry.owner_fingerprint === owner) return;
    if (position.x === entry.position.x && position.y === entry.position.y) return;
    if (state.monitorGrid.entries.some((other) => other !== entry && other.position.x === position.x && other.position.y === position.y)) {
      setMessage("That grid cell is already occupied.");
      return;
    }
    const entries = state.monitorGrid.entries.map((other) => other.owner_fingerprint === entry.owner_fingerprint && other.monitor_id === entry.monitor_id ? { ...other, position } : other);
    void sendRequest({ UpdateMonitorGrid: { ...state.monitorGrid, revision: state.monitorGrid.revision + 1, origin_fingerprint: owner, entries } });
    setMessage("Saving and synchronizing display layout…");
  };

  const move = (entry: MonitorGridEntry, direction: "left" | "right" | "up" | "down") => {
    const delta: GridPosition = direction === "left" ? { x: -1, y: 0 } : direction === "right" ? { x: 1, y: 0 } : direction === "up" ? { x: 0, y: -1 } : { x: 0, y: 1 };
    moveTo(entry, { x: entry.position.x + delta.x, y: entry.position.y + delta.y });
  };

  const startDrag = (event: DragEvent<HTMLElement>, entry: MonitorGridEntry) => {
    if ((event.target as HTMLElement).closest("button")) {
      event.preventDefault();
      return;
    }
    const grid = gridElement.current;
    if (!grid) return;
    const tile = event.currentTarget.getBoundingClientRect();
    const style = window.getComputedStyle(grid);
    const columnGap = Number.parseFloat(style.columnGap) || 0;
    const rowGap = Number.parseFloat(style.rowGap) || 0;
    monitorDrag.current = {
      entry,
      position: { ...entry.position },
      pointerX: event.clientX,
      pointerY: event.clientY,
      cellWidth: tile.width + columnGap,
      cellHeight: tile.height + rowGap,
    };
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", `${entry.owner_fingerprint}:${entry.monitor_id}`);
  };

  const allowDrop = (event: DragEvent<HTMLDivElement>) => {
    if (!monitorDrag.current) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "move";
  };

  const dropMonitor = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    const drag = monitorDrag.current;
    monitorDrag.current = null;
    if (!drag || drag.cellWidth === 0 || drag.cellHeight === 0) return;
    const position = {
      x: drag.position.x + Math.round((event.clientX - drag.pointerX) / drag.cellWidth),
      y: drag.position.y + Math.round((event.clientY - drag.pointerY) / drag.cellHeight),
    };
    moveTo(drag.entry, position);
  };

  const selectedPeer = peers.find((peer) => peer.handle === selectedHandle);
  const grid = state.monitorGrid;

  if (!state.monitorGridEnabled) {
    return (
      <section className="surface monitor-panel">
        <div className="panel-heading"><div><p className="eyebrow">DISPLAY ROUTING</p><h2>Monitor layout</h2></div></div>
        <p className="monitor-routing-notice">Monitor grid routing is off. Pointer switching uses each computer’s configured screen edge.</p>
      </section>
    );
  }

  return (
    <section className="surface monitor-panel">
      <div className="panel-heading"><div><p className="eyebrow">DISPLAY ROUTING</p><h2>Monitor layout</h2></div></div>
      <div className="monitor-controls">
        <label className="field-block"><span>Discover displays from</span><select value={selectedHandle ?? ""} onChange={(event) => setSelectedHandle(event.currentTarget.value ? Number(event.currentTarget.value) : null)} disabled={!peers.length}><option value="">Select a computer</option>{peers.map((peer) => <option key={peer.handle} value={peer.handle}>{peer.config.hostname || peer.state.peer_fingerprint || `Client ${peer.handle}`}{peer.state.peer_fingerprint && !peer.state.monitor_grid_version ? " · legacy" : ""}</option>)}</select></label>
        <button className="button subtle" disabled={!selectedPeer || Boolean(selectedPeer.state.peer_fingerprint && !selectedPeer.state.monitor_grid_version)} onClick={() => {
          if (!selectedPeer) return;
          void sendRequest({ DiscoverMonitors: selectedPeer.handle });
          setMessage(`Discovering displays on ${selectedPeer.config.hostname || "peer"}…`);
        }}>Discover</button>
      </div>
      {!grid ? <div className="monitor-empty"><p>No saved arrangement yet.</p><button className="button primary" disabled={!owner || !state.localMonitorCatalog.length} onClick={initializeGrid}>Create from local displays</button></div> : <>
        <div className="monitor-grid-visual" ref={gridElement} onDragOver={allowDrop} onDrop={dropMonitor}>{grid.entries.length === 0 ? <p className="monitor-empty-label">No displays in this layout.</p> : (() => {
          const minX = Math.min(...grid.entries.map((entry) => entry.position.x));
          const minY = Math.min(...grid.entries.map((entry) => entry.position.y));
          return grid.entries.map((entry) => {
          const local = entry.owner_fingerprint === owner;
          const monitor = displayByOwner.get(entry.owner_fingerprint)?.get(entry.monitor_id);
          const peerName = local ? "This computer" : peers.find((peer) => peer.state.peer_fingerprint === entry.owner_fingerprint)?.config.hostname || entry.owner_fingerprint.slice(0, 12);
          return <article className={`monitor-tile ${local ? "local" : "remote"} ${monitor ? "" : "unavailable"}`} key={`${entry.owner_fingerprint}:${entry.monitor_id}`} style={{ gridColumn: entry.position.x - minX + 1, gridRow: entry.position.y - minY + 1 }} draggable={!local} onDragStart={!local ? (event) => startDrag(event, entry) : undefined} onDragEnd={() => { monitorDrag.current = null; }}>
            <span className="monitor-tag">{local ? "LOCAL" : "REMOTE"}</span><strong>{monitor?.label ?? entry.monitor_id}</strong><small>{monitor ? `${monitor.width} × ${monitor.height}` : "Unavailable · saved position kept"}</small><small>{peerName}</small>
            {!local && <div className="move-controls" aria-label={`Move ${entry.monitor_id}`}><button aria-label="Move left" onClick={() => move(entry, "left")}>←</button><button aria-label="Move up" onClick={() => move(entry, "up")}>↑</button><button aria-label="Move down" onClick={() => move(entry, "down")}>↓</button><button aria-label="Move right" onClick={() => move(entry, "right")}>→</button></div>}
            <span className="grid-coordinate">{entry.position.x}, {entry.position.y}</span>
          </article>;
          });
        })()}</div>
        <div className="monitor-footer"><span>Revision {grid.revision} · {grid.entries.length} display{grid.entries.length === 1 ? "" : "s"}</span><button className="button subtle" onClick={() => void sendRequest("Sync")}>Refresh</button></div>
      </>}
      {message && <p className="monitor-message" aria-live="polite">{message}</p>}
    </section>
  );
}

function nextPosition(entries: MonitorGridEntry[]): GridPosition {
  const x = entries.reduce((max, entry) => Math.max(max, entry.position.x), -1) + 1;
  if (!entries.some((entry) => entry.position.x === x && entry.position.y === 0)) return { x, y: 0 };
  for (let offset = 1; offset <= entries.length + 1; offset++) {
    if (!entries.some((entry) => entry.position.x === x + offset && entry.position.y === 0)) return { x: x + offset, y: 0 };
  }
  return { x: 0, y: entries.length + 1 };
}
