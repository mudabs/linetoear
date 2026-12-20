import { useState } from "react";
import { acceleratorFromEvent, keycaps } from "../lib/format";
import type { ShortcutStatus } from "../lib/api";

interface Props {
  label: string;
  description: string;
  status: ShortcutStatus;
  onChange: (accel: string) => Promise<string | null>; // returns error text
}

export function Keycaps({ accel }: { accel: string }) {
  return (
    <span className="keycaps">
      {keycaps(accel).map((k, i) => (
        <kbd key={i}>{k}</kbd>
      ))}
    </span>
  );
}

export function ShortcutField({ label, description, status, onChange }: Props) {
  const [recording, setRecording] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [pending, setPending] = useState<string | null>(null);

  const onKeyDown = async (e: React.KeyboardEvent) => {
    if (!recording) return;
    e.preventDefault();
    if (e.key === "Escape" && !e.ctrlKey && !e.altKey) {
      setRecording(false);
      setPending(null);
      return;
    }
    const accel = acceleratorFromEvent(e.nativeEvent);
    if (!accel) return;
    setPending(accel);
    setRecording(false);
    const err = await onChange(accel);
    setError(err);
    setPending(null);
  };

  const active = status.active;
  const fellBack = active && status.error && active !== status.requested;

  return (
    <div className="field">
      <div className="field-text">
        <div className="field-label">{label}</div>
        <div className="field-desc">{description}</div>
        {fellBack && (
          <div className="field-warn">
            {status.requested} was unavailable ({status.error}), so {active} is in use instead.
          </div>
        )}
        {!active && status.error && <div className="field-error">{status.error} — record a different shortcut.</div>}
        {error && <div className="field-error">{error}</div>}
      </div>
      <button
        className={recording ? "shortcut recording" : "shortcut"}
        onClick={() => {
          setError(null);
          setRecording((r) => !r);
        }}
        onKeyDown={onKeyDown}
        onBlur={() => setRecording(false)}
        aria-label={`${label}: ${active ?? "not set"}. Activate to record a new shortcut.`}
      >
        {recording ? <span className="recording-hint">Press keys… (Esc to cancel)</span> : <Keycaps accel={pending ?? active ?? "Not set"} />}
      </button>
    </div>
  );
}
