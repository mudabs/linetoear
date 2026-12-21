import { useCallback, useEffect, useState } from "react";
import { api, errorText, onPlayerState, type AzureStatus, type VoiceDeliveries } from "../lib/api";
import { azureVoiceName, deliveryLabel } from "../lib/format";
import type { SectionProps } from "./SettingsApp";

type Conn = { state: "idle" } | { state: "testing" } | { state: "ok"; voices: VoiceDeliveries[] } | { state: "error"; message: string };

/** Natural and Sad first (the audition pair), then the rest alphabetically. */
function orderDeliveries(list: string[]): string[] {
  const first = ["natural", "sad"].filter((d) => list.includes(d));
  return [...first, ...list.filter((d) => !first.includes(d)).sort()];
}

export function Expressive({ settings, info, update }: SectionProps) {
  const [status, setStatus] = useState<AzureStatus | null>(null);
  const [key, setKey] = useState("");
  const [region, setRegion] = useState(settings.azureRegion);
  const [conn, setConn] = useState<Conn>({ state: "idle" });
  const [busy, setBusy] = useState<string | null>(null);
  const [auditionError, setAuditionError] = useState<string | null>(null);

  const test = useCallback(async () => {
    setConn({ state: "testing" });
    try {
      const voices = await api.azureVoices();
      setConn({ state: "ok", voices });
    } catch (e) {
      setConn({ state: "error", message: errorText(e) });
    }
  }, []);

  useEffect(() => {
    api.azureStatus().then((s) => {
      setStatus(s);
      if (s.hasKey) test();
    });
    const un = onPlayerState((s) => {
      if (s.source !== "preview") return;
      if (["done", "idle", "error"].includes(s.status)) setBusy(null);
      if (s.status === "error" && s.error) setAuditionError(s.error.message);
    });
    return () => {
      un.then((f) => f());
    };
  }, [test]);

  const saveKey = async () => {
    try {
      if (region.trim() && region.trim() !== settings.azureRegion) await update({ azureRegion: region.trim().toLowerCase() });
      setStatus(await api.azureSetKey(key));
      setKey("");
      await test();
    } catch (e) {
      setConn({ state: "error", message: errorText(e) });
    }
  };

  const voices = conn.state === "ok" ? conn.voices : [];
  const selected = voices.find((v) => v.voice.shortName === settings.azureVoice) ?? voices[0];
  const deliveries = selected ? orderDeliveries(selected.deliveries) : ["natural"];
  const hasSad = deliveries.includes("sad");

  const audition = async (style: string) => {
    if (!selected) return;
    setAuditionError(null);
    setBusy(style);
    try {
      await api.azureAudition(selected.voice.shortName, style);
    } catch (e) {
      setBusy(null);
      setAuditionError(errorText(e));
    }
  };

  return (
    <div className="section">
      <header>
        <h1>Expressive voices</h1>
        <p className="lede">Use your own Azure Speech resource for voices with emotional delivery — like the same line read naturally, or sadly.</p>
      </header>

      <div className="banner info privacy">
        <strong>What leaves your PC:</strong> when Azure is the active voice, the text you read is sent to Microsoft Azure Speech in the region you choose. Offline voices never send anything. The
        player shows a blue <em>“sent to cloud”</em> badge whenever Azure is used.
        <label className="toggle-row inline">
          <span>I understand — allow sending selected text to Azure</span>
          <input type="checkbox" role="switch" checked={settings.azureConsent} onChange={(e) => update({ azureConsent: e.target.checked })} />
        </label>
      </div>

      <div className="group">
        <h2>Azure Speech resource</h2>
        <div className="rows">
          <div className="field">
            <div className="field-text">
              <div className="field-label">Region</div>
              <div className="field-desc">Where your Speech resource lives, e.g. eastus.</div>
            </div>
            <input
              className="input"
              value={region}
              onChange={(e) => setRegion(e.target.value)}
              onBlur={() => region.trim() && update({ azureRegion: region.trim().toLowerCase() })}
              spellCheck={false}
              aria-label="Azure region"
            />
          </div>
          <div className="field">
            <div className="field-text">
              <div className="field-label">Speech key</div>
              <div className="field-desc">{status?.hasKey ? `Stored in Windows Credential Manager (${status.maskedKey}).` : "Stored in Windows Credential Manager — never in a file."}</div>
            </div>
            <div className="row">
              <input
                className="input"
                type="password"
                autoComplete="off"
                spellCheck={false}
                placeholder={status?.hasKey ? "Replace key…" : "Paste key 1 or key 2"}
                value={key}
                onChange={(e) => setKey(e.target.value)}
                aria-label="Azure Speech key"
              />
              <button className="btn primary" disabled={!key.trim()} onClick={saveKey}>
                Save
              </button>
              {status?.hasKey && (
                <button
                  className="btn subtle"
                  onClick={async () => {
                    setStatus(await api.azureClearKey());
                    setConn({ state: "idle" });
                  }}
                >
                  Remove
                </button>
              )}
            </div>
          </div>
          <div className="row conn">
            <button className="btn" disabled={!status?.hasKey || conn.state === "testing"} onClick={test}>
              {conn.state === "testing" ? "Testing…" : "Test connection"}
            </button>
            {conn.state === "ok" && <span className="ok">Connected · {voices.length} voices available</span>}
            {conn.state === "error" && <span className="field-error">{conn.message}</span>}
          </div>
        </div>
      </div>

      {conn.state === "ok" && selected && (
        <>
          <div className="group">
            <h2>Voice &amp; delivery</h2>
            <div className="rows">
              <div className="field">
                <div className="field-text">
                  <div className="field-label">Voice</div>
                  <div className="field-desc">Ava first; Aria and Davis add more styles such as Friendly and Excited.</div>
                </div>
                <select className="input" value={selected.voice.shortName} onChange={(e) => update({ azureVoice: e.target.value, azureStyle: "natural" })} aria-label="Azure voice">
                  {voices.map((v) => (
                    <option key={v.voice.shortName} value={v.voice.shortName}>
                      {azureVoiceName(v.voice.shortName)} — {v.voice.gender}, {v.deliveries.length - 1} styles
                    </option>
                  ))}
                </select>
              </div>
              <div className="field">
                <div className="field-text">
                  <div className="field-label">Delivery</div>
                  <div className="field-desc">Only styles this voice supports are listed.</div>
                </div>
                <select
                  className="input"
                  value={deliveries.includes(settings.azureStyle) ? settings.azureStyle : "natural"}
                  onChange={(e) => update({ azureStyle: e.target.value })}
                  aria-label="Delivery style"
                >
                  {deliveries.map((d) => (
                    <option key={d} value={d}>
                      {deliveryLabel(d)}
                    </option>
                  ))}
                </select>
              </div>
            </div>
          </div>

          <div className="group">
            <h2>Audition</h2>
            <div className="panel audition">
              <blockquote>“{info.auditionSentence}”</blockquote>
              <p className="field-desc">The same sentence, word for word, in each delivery of {azureVoiceName(selected.voice.shortName)}.</p>
              {!hasSad && (
                <div className="banner warn">{azureVoiceName(selected.voice.shortName)} doesn’t list a Sad style, so only its supported deliveries are shown. Try Aria or Davis for more emotions.</div>
              )}
              <div className="audition-grid">
                {deliveries.slice(0, hasSad ? 2 : 1).map((d) => (
                  <button key={d} className={busy === d ? "audition-btn playing" : "audition-btn"} onClick={() => (busy === d ? api.stopPreview() : audition(d))}>
                    <span className="audition-label">{deliveryLabel(d)}</span>
                    <span className="field-desc">{busy === d ? "Playing… (click to stop)" : "Play"}</span>
                  </button>
                ))}
              </div>
              {deliveries.length > 2 && (
                <details className="more">
                  <summary>More deliveries ({deliveries.length - (hasSad ? 2 : 1)})</summary>
                  <div className="chip-row">
                    {deliveries.slice(hasSad ? 2 : 1).map((d) => (
                      <button key={d} className={busy === d ? "chip playing" : "chip"} onClick={() => audition(d)}>
                        {deliveryLabel(d)}
                      </button>
                    ))}
                  </div>
                </details>
              )}
              {auditionError && <div className="field-error">{auditionError}</div>}
            </div>
          </div>
        </>
      )}

      <div className="group">
        <h2>If Azure is unavailable</h2>
        <div className="rows">
          <label className="toggle-row">
            <span>
              <strong>Continue with the offline voice automatically</strong>
              <span className="field-desc">When the key is rejected, the free quota is used up, or there's no connection. Otherwise the player offers a “Play locally” button.</span>
            </span>
            <input type="checkbox" role="switch" checked={settings.autoFallbackLocal} onChange={(e) => update({ autoFallbackLocal: e.target.checked })} />
          </label>
        </div>
      </div>
    </div>
  );
}
