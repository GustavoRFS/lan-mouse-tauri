import type {
  AudioDevice,
  AudioPeerStatus,
  ClientConfig,
  ClientHandle,
  ClientState,
  FrontendEvent,
  MonitorDescriptor,
  MonitorGrid,
  RemoteFileOffer,
  Status,
} from "../types/ipc";

export interface ClientEntry {
  handle: ClientHandle;
  config: ClientConfig;
  state: ClientState;
}

export interface Notice {
  id: number;
  title: string;
  detail: string;
  kind: "info" | "warning" | "error";
}

export interface FrontendState {
  serviceConnected: boolean;
  hasSnapshot: boolean;
  clients: ClientEntry[];
  port: number | null;
  portError: string | null;
  captureStatus: Status | null;
  emulationStatus: Status | null;
  authorizedKeys: Record<string, string>;
  publicKeyFingerprint: string | null;
  clipboardSharing: boolean | null;
  audioDevices: AudioDevice[];
  audioPeerStatus: Record<ClientHandle, AudioPeerStatus>;
  monitorGrid: MonitorGrid | null;
  monitorGridEnabled: boolean;
  nextScreenShortcut: string | null;
  localMonitorCatalog: MonitorDescriptor[];
  remoteMonitorCatalogs: Record<string, MonitorDescriptor[]>;
  clipboardText: { update_id: number[]; text: string } | null;
  clipboardImage: { update_id: number[]; png_base64: string } | null;
  clipboardFiles: { update_id: number[]; offer: RemoteFileOffer } | null;
  pendingAuthorization: string[];
  notices: Notice[];
}

export type FrontendAction =
  | { type: "service_event"; event: FrontendEvent }
  | { type: "dismiss_authorization"; fingerprint: string };

export const initialFrontendState: FrontendState = {
  serviceConnected: false,
  hasSnapshot: false,
  clients: [],
  port: null,
  portError: null,
  captureStatus: null,
  emulationStatus: null,
  authorizedKeys: {},
  publicKeyFingerprint: null,
  clipboardSharing: null,
  audioDevices: [],
  audioPeerStatus: {},
  monitorGrid: null,
  monitorGridEnabled: true,
  nextScreenShortcut: "Ctrl+Alt+Right",
  localMonitorCatalog: [],
  remoteMonitorCatalogs: {},
  clipboardText: null,
  clipboardImage: null,
  clipboardFiles: null,
  pendingAuthorization: [],
  notices: [],
};

function upsertClient(clients: ClientEntry[], entry: ClientEntry): ClientEntry[] {
  const index = clients.findIndex((client) => client.handle === entry.handle);
  if (index === -1) return [...clients, entry];
  return clients.map((client, i) => (i === index ? entry : client));
}

function addNotice(
  state: FrontendState,
  title: string,
  detail: string,
  kind: Notice["kind"] = "info",
): Notice[] {
  const id = state.notices.length ? state.notices[state.notices.length - 1].id + 1 : 1;
  return [...state.notices.slice(-3), { id, title, detail, kind }];
}

/** Apply one unchanged service event to the UI snapshot. */
export function reduceFrontendState(state: FrontendState, action: FrontendAction): FrontendState {
  if (action.type === "dismiss_authorization") {
    return { ...state, pendingAuthorization: state.pendingAuthorization.filter((fp) => fp !== action.fingerprint) };
  }
  const event = action.event;
  const connected = { ...state, serviceConnected: true };

  if ("Created" in event) {
    const [handle, config, clientState] = event.Created;
    return { ...connected, clients: upsertClient(state.clients, { handle, config, state: clientState }) };
  }
  if ("NoSuchClient" in event) {
    return { ...connected, notices: addNotice(state, "Connection no longer exists", `Client ${event.NoSuchClient}`, "warning") };
  }
  if ("State" in event) {
    const [handle, config, clientState] = event.State;
    return { ...connected, clients: upsertClient(state.clients, { handle, config, state: clientState }) };
  }
  if ("Deleted" in event) {
    const audioPeerStatus = { ...state.audioPeerStatus };
    delete audioPeerStatus[event.Deleted];
    return { ...connected, clients: state.clients.filter((client) => client.handle !== event.Deleted), audioPeerStatus };
  }
  if ("PortChanged" in event) {
    const [port, error] = event.PortChanged;
    return {
      ...connected,
      port,
      portError: error,
      notices: error ? addNotice(state, "Could not change port", error, "error") : state.notices,
    };
  }
  if ("Enumerate" in event) {
    return {
      ...connected,
      hasSnapshot: true,
      clients: event.Enumerate.map(([handle, config, clientState]) => ({ handle, config, state: clientState })),
    };
  }
  if ("Error" in event) {
    const closed = event.Error.includes("service connection closed");
    return {
      ...state,
      serviceConnected: !closed,
      notices: addNotice(state, closed ? "Service disconnected" : "Lan Mouse", event.Error, "error"),
    };
  }
  if ("CaptureStatus" in event) return { ...connected, captureStatus: event.CaptureStatus };
  if ("EmulationStatus" in event) return { ...connected, emulationStatus: event.EmulationStatus };
  if ("AuthorizedUpdated" in event) {
    return {
      ...connected,
      authorizedKeys: event.AuthorizedUpdated,
      pendingAuthorization: state.pendingAuthorization.filter((fp) => !(fp in event.AuthorizedUpdated)),
    };
  }
  if ("PublicKeyFingerprint" in event) return { ...connected, publicKeyFingerprint: event.PublicKeyFingerprint };
  if ("DeviceConnected" in event) {
    return { ...connected, notices: addNotice(state, "Device connected", `${event.DeviceConnected.addr} · ${event.DeviceConnected.fingerprint}`) };
  }
  if ("DeviceEntered" in event) {
    return { ...connected, notices: addNotice(state, "Incoming device", `${event.DeviceEntered.fingerprint} entered from ${event.DeviceEntered.addr}`) };
  }
  if ("IncomingDisconnected" in event) {
    return { ...connected, notices: addNotice(state, "Device disconnected", event.IncomingDisconnected) };
  }
  if ("ConnectionAttempt" in event) {
    const fingerprint = event.ConnectionAttempt.fingerprint;
    return {
      ...connected,
      pendingAuthorization: state.pendingAuthorization.includes(fingerprint) ? state.pendingAuthorization : [...state.pendingAuthorization, fingerprint],
      notices: addNotice(state, "Authorization required", fingerprint, "warning"),
    };
  }
  if ("ClipboardSharing" in event) return { ...connected, clipboardSharing: event.ClipboardSharing };
  if ("ClipboardUpdate" in event) return { ...connected, clipboardText: event.ClipboardUpdate };
  if ("ClipboardImageUpdate" in event) return { ...connected, clipboardImage: event.ClipboardImageUpdate };
  if ("ClipboardFileOffer" in event) return { ...connected, clipboardFiles: event.ClipboardFileOffer };
  if ("MonitorGridUpdated" in event) return { ...connected, monitorGrid: event.MonitorGridUpdated };
  if ("MonitorGridEnabled" in event) return { ...connected, monitorGridEnabled: event.MonitorGridEnabled };
  if ("NextScreenShortcut" in event) return { ...connected, nextScreenShortcut: event.NextScreenShortcut };
  if ("LocalMonitorCatalog" in event) return { ...connected, localMonitorCatalog: event.LocalMonitorCatalog };
  if ("RemoteMonitorCatalog" in event) {
    return {
      ...connected,
      remoteMonitorCatalogs: {
        ...state.remoteMonitorCatalogs,
        [event.RemoteMonitorCatalog.owner_fingerprint]: event.RemoteMonitorCatalog.monitors,
      },
    };
  }
  if ("AudioDevices" in event) return { ...connected, audioDevices: event.AudioDevices };
  if ("AudioPeerStatus" in event) {
    return {
      ...connected,
      audioPeerStatus: { ...state.audioPeerStatus, [event.AudioPeerStatus.handle]: event.AudioPeerStatus.status },
    };
  }
  return connected;
}
