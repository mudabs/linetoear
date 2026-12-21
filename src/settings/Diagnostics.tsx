import { useCallback, useEffect, useState } from "react";
import { api, onPlayerState, type LatencyRecord } from "../lib/api";
import { formatMs } from "../lib/format";
import type { SectionProps } from "./SettingsApp";

export function Diagnostics({ info }: SectionProps) {
  const [rows, setRows] = useState<LatencyRecord[]>([]);
  const [note, setNote] = useState<string | null>(null);

  const refresh = useCallback(() => {
    api.latencyRecords().then((r) => setRows([...r].reverse()));
  }, []);

  useEffect(() => {
    refresh();
    const un = onPlayerState((s) => {
      if (s.status === "playing") setTimeout(refresh, 300);
    });
    return () => {
      un.then((f) => f());
    };
  }, [refresh]);

  return (
    <div className="section">
      <header>
        <h1>Diagnostics</h1>
        <p className="lede">Time from pressing the shortcut to hearing speech, measured where the audio device pulls the first non-silent sample.</p>
      </header>
      <div className="row">
        <button
          className="btn"
          onClick={async () => {
            await api.unloadModel();
            setNote("Model unloaded — the next offline read is a cold start.");
          }}
        >
          Unload model (measure a cold start)
        </button>
        <button className="btn subtle" onClick={refresh}>
          Refresh
        </button>
      </div>
      {note && <div className="banner info">{note}</div>}
      <div className="group">
        <h2>Recent reads</h2>
        <div className="panel table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th>When</th>
                <th>Voice</th>
                <th>Start</th>
                <th>Capture</th>
                <th>Audio queued</th>
                <th>Speech audible</th>
              </tr>
            </thead>
            <tbody>
              {rows.length === 0 && (
                <tr>
                  <td colSpan={6} className="empty">
                    No reads yet. Highlight some text and press your shortcut.
                  </td>
                </tr>
              )}
              {rows.map((r) => (
                <tr key={r.atUnixMs}>
                  <td>{new Date(r.atUnixMs).toLocaleTimeString()}</td>
                  <td>{r.provider}</td>
                  <td>{r.cold ? <span className="tag cold">cold</span> : <span className="tag warm">warm</span>}</td>
                  <td>{formatMs(r.captureMs)}</td>
                  <td>{formatMs(r.firstAudioQueuedMs)}</td>
                  <td>
                    <strong>{formatMs(r.speechAudibleMs)}</strong>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
      {info.logDir && <p className="field-desc fine">Every measurement is also appended to latency.jsonl in {info.logDir}</p>}
    </div>
  );
}
