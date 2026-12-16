export type ClientHandle = number;
export type Position = "left" | "right" | "top" | "bottom";
export type Status = "Disabled" | "Enabled";
export type AudioMode = "off" | "send" | "receive";
export type AudioDeviceDirection = "capture" | "playback";

export interface AudioConfig {
  mode: AudioMode;
  send_system_audio: boolean;
  system_capture_device: string | null;
  send_microphone: boolean;
  microphone_capture_device: string | null;
  playback_device: string | null;
  receive_microphone: boolean;
}

export interface AudioDevice {
  id: string;
  name: string;
  direction: AudioDeviceDirection;
}

export type AudioPeerStatus =
  | "off"
  | "waiting_for_peer"
  | "starting"
  | "active"
  | { device_unavailable: string }
  | { error: string };

export interface ClientConfig {
  hostname: string | null;
  fix_ips: string[];
  port: number;
  pos: Position;
  cmd: string | null;
  leave_cmd: string | null;
  keyboard_layout: string | null;
  switch_shortcut: string | null;
  audio: AudioConfig;
}

export interface ClientState {
  active: boolean;
  active_addr: string | null;
  alive: boolean;
  dns_ips: string[];
  ips: string[];
  has_pressed_keys: boolean;
  resolving: boolean;
  peer_commit: number[] | null;
  peer_fingerprint: string | null;
  monitor_grid_version: number | null;
}

export interface MonitorLocation {
  x: number;
  y: number;
}

export interface MonitorDescriptor {
  id: string;
  label: string;
  width: number;
  height: number;
  native_position?: MonitorLocation;
}

export interface GridPosition {
  x: number;
  y: number;
}

export interface MonitorGridEntry {
  owner_fingerprint: string;
  monitor_id: string;
  position: GridPosition;
}

export interface MonitorGrid {
  revision: number;
  origin_fingerprint: string;
  entries: MonitorGridEntry[];
}

export interface RemoteFileOffer {
  host: string;
  addr: string;
  fingerprint: string;
  token: number[];
  item_count: number;
  names: string[];
}

export type FrontendEvent =
  | { Created: [ClientHandle, ClientConfig, ClientState] }
  | { NoSuchClient: ClientHandle }
  | { State: [ClientHandle, ClientConfig, ClientState] }
  | { Deleted: ClientHandle }
  | { PortChanged: [number, string | null] }
  | { Enumerate: [ClientHandle, ClientConfig, ClientState][] }
  | { Error: string }
  | { CaptureStatus: Status }
  | { EmulationStatus: Status }
  | { AuthorizedUpdated: Record<string, string> }
  | { PublicKeyFingerprint: string }
  | { DeviceConnected: { addr: string; fingerprint: string } }
  | { DeviceEntered: { fingerprint: string; addr: string; pos: Position } }
  | { IncomingDisconnected: string }
  | { ConnectionAttempt: { fingerprint: string } }
  | { ClipboardSharing: boolean }
  | { ClipboardUpdate: { update_id: number[]; text: string } }
  | { ClipboardImageUpdate: { update_id: number[]; png_base64: string } }
  | { ClipboardFileOffer: { update_id: number[]; offer: RemoteFileOffer } }
  | { MonitorGridUpdated: MonitorGrid }
  | { MonitorGridEnabled: boolean }
  | { NextScreenShortcut: string | null }
  | { LocalMonitorCatalog: MonitorDescriptor[] }
  | { RemoteMonitorCatalog: { owner_fingerprint: string; monitors: MonitorDescriptor[] } }
  | { AudioDevices: AudioDevice[] }
  | { AudioPeerStatus: { handle: ClientHandle; status: AudioPeerStatus } };

export type FrontendRequest =
  | { Activate: [ClientHandle, boolean] }
  | "Create"
  | { ChangePort: number }
  | { Delete: ClientHandle }
  | "Enumerate"
  | { ResolveDns: ClientHandle }
  | { UpdateHostname: [ClientHandle, string | null] }
  | { UpdatePort: [ClientHandle, number] }
  | { UpdatePosition: [ClientHandle, Position] }
  | { UpdateKeyboardLayout: [ClientHandle, string | null] }
  | { UpdateFixIps: [ClientHandle, string[]] }
  | "EnableCapture"
  | "EnableEmulation"
  | "Sync"
  | { AuthorizeKey: [string, string] }
  | { RemoveAuthorizedKey: string }
  | { UpdateEnterHook: [ClientHandle, string | null] }
  | { UpdateLeaveHook: [ClientHandle, string | null] }
  | { UpdateAudioConfig: [ClientHandle, AudioConfig] }
  | "EnumerateAudioDevices"
  | "SaveConfiguration"
  | { SetClipboardSharing: boolean }
  | { ClipboardText: string }
  | { ClipboardImage: string }
  | { ClipboardFiles: string[] }
  | { DiscoverMonitors: ClientHandle }
  | { UpdateMonitorGrid: MonitorGrid }
  | { SetMonitorGridEnabled: boolean }
  | { SetNextScreenShortcut: string | null }
  | { SetClientSwitchShortcut: [ClientHandle, string | null] };
