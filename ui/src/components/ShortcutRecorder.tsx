import { useState } from "react";
import type { KeyboardEvent } from "react";

interface Props {
  label: string;
  value: string | null;
  onChange: (value: string | null) => void;
}

const modifierKeys = new Set(["Control", "Alt", "Shift", "Meta"]);

function shortcutKey(key: string): string | null {
  const names: Record<string, string> = {
    ArrowLeft: "Left",
    ArrowRight: "Right",
    ArrowUp: "Up",
    ArrowDown: "Down",
    Enter: "Enter",
    Escape: "Escape",
    " ": "Space",
    Tab: "Tab",
    Backspace: "Backspace",
    Delete: "Delete",
    Home: "Home",
    End: "End",
    PageUp: "PageUp",
    PageDown: "PageDown",
    Insert: "Insert",
    "+": "Plus",
  };
  if (names[key]) return names[key];
  if (/^F(?:[1-9]|1[0-2])$/.test(key)) return key;
  if ([...key].length === 1) return key;
  return null;
}

export function ShortcutRecorder({ label, value, onChange }: Props) {
  const [recording, setRecording] = useState(false);

  const record = (event: KeyboardEvent<HTMLInputElement>) => {
    const modifiers = [
      event.ctrlKey ? "Ctrl" : null,
      event.altKey ? "Alt" : null,
      event.shiftKey ? "Shift" : null,
      event.metaKey ? "Super" : null,
    ].filter((modifier): modifier is string => modifier !== null);
    if (event.key === "Tab" && !event.ctrlKey && !event.altKey && !event.metaKey) return;

    event.preventDefault();
    event.stopPropagation();

    if (modifiers.length === 0) {
      if (event.key === "Backspace" || event.key === "Delete") onChange(null);
      if (event.key === "Escape" || event.key === "Backspace" || event.key === "Delete") {
        event.currentTarget.blur();
      }
      return;
    }
    if (modifierKeys.has(event.key)) return;

    const key = shortcutKey(event.key);
    if (!key) return;
    onChange([...modifiers, /^[a-z]$/.test(key) ? key.toUpperCase() : key].join("+"));
    event.currentTarget.blur();
  };

  return (
    <div className="shortcut-recorder">
      <input
        aria-label={label}
        readOnly
        value={recording ? "Press a modifier + key" : value ?? ""}
        placeholder="Click, then press a shortcut"
        onFocus={() => setRecording(true)}
        onBlur={() => setRecording(false)}
        onKeyDown={record}
      />
      <button
        className="button subtle"
        type="button"
        aria-label={`Clear ${label.toLowerCase()}`}
        disabled={!value}
        onClick={() => onChange(null)}
      >
        Clear
      </button>
    </div>
  );
}
