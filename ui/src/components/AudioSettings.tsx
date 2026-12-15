import type { AudioConfig, AudioDevice, AudioPeerStatus } from "../types/ipc";

interface Props {
  config: AudioConfig;
  devices: AudioDevice[];
  status?: AudioPeerStatus;
  onChange(config: AudioConfig): void;
}

function statusLabel(status?: AudioPeerStatus): string {
  if (!status || status === "off") return "Off";
  if (status === "waiting_for_peer") return "Waiting for peer";
  if (status === "starting") return "Starting audio";
  if (status === "active") return "Streaming";
  if ("device_unavailable" in status) return `Device unavailable: ${status.device_unavailable}`;
  if ("error" in status) return `Audio error: ${status.error}`;
  return "Unknown";
}

function DeviceSelect({
  label,
  value,
  devices,
  onChange,
}: {
  label: string;
  value: string | null;
  devices: AudioDevice[];
  onChange(value: string | null): void;
}) {
  const available = devices.filter((device) => device.direction === "capture");
  const selectedMissing = value && !available.some((device) => device.id === value);
  return (
    <label className="field-block audio-device">
      <span>{label}</span>
      <select value={value ?? ""} onChange={(event) => onChange(event.currentTarget.value || null)}>
        <option value="">System default</option>
        {selectedMissing && <option value={value!}>{value} · unavailable</option>}
        {available.map((device) => <option key={device.id} value={device.id}>{device.name}</option>)}
      </select>
    </label>
  );
}

export function AudioSettings({ config, devices, status, onChange }: Props) {
  const update = (patch: Partial<AudioConfig>) => onChange({ ...config, ...patch });
  const captureDevices = devices.filter((device) => device.direction === "capture");
  const playbackDevices = devices.filter((device) => device.direction === "playback");
  const hasStatusError = status !== undefined && typeof status === "object" &&
    ("error" in status || "device_unavailable" in status);

  return (
    <div className="audio-settings">
      <label className="field-block">
        <span>Audio sharing</span>
        <select value={config.mode} onChange={(event) => update({ mode: event.currentTarget.value as AudioConfig["mode"] })}>
          <option value="off">Off</option><option value="send">Send to this computer</option><option value="receive">Receive from this computer</option>
        </select>
      </label>
      {config.mode === "send" && <>
        <label className="toggle-row compact"><span>Send system audio</span><input type="checkbox" checked={config.send_system_audio} onChange={(event) => update({ send_system_audio: event.currentTarget.checked })} /></label>
        {config.send_system_audio && <DeviceSelect label="Output to capture" value={config.system_capture_device} devices={captureDevices} onChange={(system_capture_device) => update({ system_capture_device })} />}
        <label className="toggle-row compact"><span>Send microphone</span><input type="checkbox" checked={config.send_microphone} onChange={(event) => update({ send_microphone: event.currentTarget.checked })} /></label>
        {config.send_microphone && <DeviceSelect label="Microphone to capture" value={config.microphone_capture_device} devices={captureDevices} onChange={(microphone_capture_device) => update({ microphone_capture_device })} />}
      </>}
      {config.mode === "receive" && <>
        <label className="field-block audio-device"><span>Local playback device</span><select value={config.playback_device ?? ""} onChange={(event) => update({ playback_device: event.currentTarget.value || null })}>
          <option value="">System default</option>
          {config.playback_device && !playbackDevices.some((device) => device.id === config.playback_device) && <option value={config.playback_device}>{config.playback_device} · unavailable</option>}
          {playbackDevices.map((device) => <option key={device.id} value={device.id}>{device.name}</option>)}
        </select></label>
        <label className="toggle-row compact"><span>Make remote microphone available</span><input type="checkbox" checked={config.receive_microphone} onChange={(event) => update({ receive_microphone: event.currentTarget.checked })} /></label>
      </>}
      <p className={`audio-status ${hasStatusError ? "error" : ""}`}><span>Status</span><strong>{statusLabel(status)}</strong></p>
    </div>
  );
}
