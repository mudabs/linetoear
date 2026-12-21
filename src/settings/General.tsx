import { useEffect, useState } from "react";
import { api, errorText, type Provider, type ShortcutsStatus } from "../lib/api";
import { formatSpeed } from "../lib/format";
import type { SectionProps } from "./SettingsApp";
import { Keycaps, ShortcutField } from "./ShortcutField";

const PROVIDERS: { id: Provider; title: string; desc: string }[] = [
  { id: "kokoro", title: "Offline · Kokoro", desc: "Natural voices generated on this PC. Nothing leaves your computer." },
  { id: "azure", title: "Expressive · Azure", desc: "Emotional deliveries via your Azure Speech key. Text is sent to Microsoft." },
  { id: "sample", title: "Sample tones", desc: "A hum instead of speech — for trying the player without a voice." },
];

export function General({ settings, info, update, go }: SectionProps) {
  const [shortcuts, setShortcuts] = useState<ShortcutsStatus | null>(null);
  const [tryText, setTryText] = useState("Line to Ear reads what you highlight. Select a sentence anywhere, press the shortcut, and listen.");

  useEffect(() => {
    api
      .shortcutStatus()
      .then(setShortcuts)
      .catch(() => {});
  }, []);

  const rebind = (which: "read" | "clipboard") => async (accel: string) => {
    try {
      setShortcuts(await api.setShortcut(which, accel));
      return null;
    } catch (e) {
      return errorText(e);
    }
  };

  return (
    <div className="section">
      <header>
        <h1>General</h1>
        <p className="lede">Highlight text in any app, press your shortcut, and Line to Ear reads it aloud in a small player that never steals focus.</p>
      </header>

      <div className="group">
        <h2>Shortcuts</h2>
        <div className="rows">
          {shortcuts && (
            <>
              <ShortcutField label="Read selection" description="Reads the highlighted text in the app you're using." status={shortcuts.read} onChange={rebind("read")} />
              <ShortcutField
                label="Read clipboard"
                description="For apps that don't share their selection: copy (Ctrl+C), then press this."
                status={shortcuts.clipboard}
                onChange={rebind("clipboard")}
              />
            </>
          )}
          <label className="toggle-row">
            <span>
              <strong>Playback keys while reading</strong>
              <span className="field-desc playback-keys">
                {info.playbackKeys.map(([k, a]) => (
                  <span key={a}>
                    <Keycaps accel={k} /> {labelFor(a)}
                  </span>
                ))}
              </span>
            </span>
            <input type="checkbox" role="switch" checked={settings.playbackHotkeys} onChange={(e) => update({ playbackHotkeys: e.target.checked })} />
          </label>
        </div>
      </div>

      <div className="group">
        <h2>Voice</h2>
        <div className="rows">
          <div className="radio-rows" role="radiogroup" aria-label="Voice provider">
            {PROVIDERS.map((p) => (
              <button
                key={p.id}
                role="radio"
                aria-checked={settings.provider === p.id}
                className={settings.provider === p.id ? "radio-row checked" : "radio-row"}
                onClick={() => update({ provider: p.id })}
              >
                <span>
                  <strong>{p.title}</strong>
                  <span className="field-desc">{p.desc}</span>
                </span>
                <span className="radio-dot" />
              </button>
            ))}
          </div>
          {settings.provider === "azure" && !settings.azureConsent && (
            <div className="banner warn">
              Azure isn't confirmed yet.{" "}
              <button className="link" onClick={() => go("expressive")}>
                Finish setup
              </button>
            </div>
          )}
          <div className="field">
            <div className="field-text">
              <div className="field-label">Speed</div>
              <div className="field-desc">Applies to the next sentence while reading.</div>
            </div>
            <div className="slider">
              <input type="range" min={0.5} max={2} step={0.05} value={settings.speed} onChange={(e) => update({ speed: Number(e.target.value) })} aria-label="Speed" />
              <output>{formatSpeed(settings.speed)}</output>
            </div>
          </div>
        </div>
      </div>

      <div className="group">
        <h2>Try it</h2>
        <textarea className="try" value={tryText} onChange={(e) => setTryText(e.target.value)} rows={3} aria-label="Text to read" />
        <div className="row">
          <button className="btn primary" onClick={() => api.readText(tryText).catch(() => {})}>
            Read this
          </button>
          <button className="btn" onClick={() => api.player("stop")}>
            Stop
          </button>
        </div>
      </div>
    </div>
  );
}

function labelFor(action: string): string {
  return (
    (
      {
        togglePause: "pause / resume",
        replay: "replay sentence",
        stop: "stop",
        speedUp: "faster",
        speedDown: "slower",
      } as Record<string, string>
    )[action] ?? action
  );
}
