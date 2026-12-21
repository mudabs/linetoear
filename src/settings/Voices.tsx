import { useCallback, useEffect, useState } from "react";
import { api, errorText, onModelProgress, onPlayerState, type ModelProgress, type ModelStatus } from "../lib/api";
import { formatBytes, formatMs } from "../lib/format";
import type { SectionProps } from "./SettingsApp";

export function Voices({ settings, info, update }: SectionProps) {
  const [model, setModel] = useState<ModelStatus | null>(null);
  const [progress, setProgress] = useState<ModelProgress | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [previewing, setPreviewing] = useState<string | null>(null);

  const refresh = useCallback(() => {
    api
      .modelStatus()
      .then(setModel)
      .catch((e) => setError(errorText(e)));
  }, []);

  useEffect(() => {
    refresh();
    const un1 = onModelProgress((p) => {
      setProgress(p);
      if (p.stage === "error") setError(p.message);
      if (["done", "ready", "error", "cancelled"].includes(p.stage)) refresh();
    });
    const un2 = onPlayerState((s) => {
      if (s.source !== "preview") return;
      if (["done", "idle", "error"].includes(s.status)) setPreviewing(null);
      if (s.status === "error" && s.error) setError(s.error.message);
      if (s.status === "playing") refresh();
    });
    return () => {
      un1.then((f) => f());
      un2.then((f) => f());
    };
  }, [refresh]);

  const downloading = model?.downloading || (progress && ["downloading", "verifying", "extracting"].includes(progress.stage));
  const pct = progress && progress.total ? Math.round((progress.received / progress.total) * 100) : 0;

  const preview = async (id: string) => {
    setError(null);
    if (previewing === id) {
      await api.stopPreview();
      setPreviewing(null);
      return;
    }
    setPreviewing(id);
    try {
      await api.previewKokoro(id);
    } catch (e) {
      setPreviewing(null);
      setError(errorText(e));
    }
  };

  return (
    <div className="section">
      <header>
        <h1>Offline Voices</h1>
        <p className="lede">Kokoro 82M runs on your CPU. After a one-time download, reading works with no internet connection.</p>
      </header>

      {error && <div className="banner error">{error}</div>}

      <div className="group">
        <h2>Voice model</h2>
        <div className="rows">
          <div className="field">
            <div className="field-text">
              <div className="field-label">{model?.title ?? "Kokoro"}</div>
              <div className="field-desc">
                {model?.installed
                  ? `Installed · ${formatBytes(model.diskBytes)} on disk${model.loaded ? ` · loaded${model.lastLoadMs ? ` in ${formatMs(model.lastLoadMs)}` : ""}` : " · loads on first read"}`
                  : `Not installed · ${formatBytes(model?.downloadBytes ?? 0)} download`}
              </div>
            </div>
            <div className="row">
              {!model?.installed && !downloading && (
                <button
                  className="btn primary"
                  onClick={() => {
                    setError(null);
                    setProgress({ stage: "downloading", received: 0, total: model?.downloadBytes ?? 0, message: null });
                    api.downloadModel().catch((e) => setError(errorText(e)));
                  }}
                >
                  Download voices
                </button>
              )}
              {downloading && (
                <button className="btn" onClick={() => api.cancelDownload()}>
                  Cancel
                </button>
              )}
              {model?.installed && !downloading && (
                <button
                  className="btn subtle"
                  onClick={() => {
                    if (confirm("Remove the offline voice model? You can download it again later.")) {
                      api
                        .deleteModel()
                        .then(refresh)
                        .catch((e) => setError(errorText(e)));
                    }
                  }}
                >
                  Remove
                </button>
              )}
            </div>
          </div>
          {downloading && progress && (
            <div className="progress-row">
              <div className="progress" role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100}>
                <div className="progress-bar" style={{ width: `${progress.stage === "downloading" ? pct : 100}%` }} />
                <div className="progress-label">
                  {progress.stage === "downloading" && `Downloading… ${formatBytes(progress.received)} of ${formatBytes(progress.total)} (${pct}%)`}
                  {progress.stage === "verifying" && "Verifying checksum…"}
                  {progress.stage === "extracting" && "Unpacking…"}
                </div>
              </div>
            </div>
          )}
        </div>
        <div className="field-desc fine">Source: k2-fsa/sherpa-onnx release of Kokoro v1.0 · {model?.license}. Stored in your user profile, not in the app folder.</div>
      </div>

      <div className="group">
        <h2>Voice</h2>
        <div className="rows">
          <div className="voice-rows" role="radiogroup" aria-label="Offline voice">
            {info.kokoroVoices.map((v) => (
              <div key={v.id} className={settings.kokoroVoice === v.id ? "voice checked" : "voice"}>
                <button className="voice-pick" role="radio" aria-checked={settings.kokoroVoice === v.id} onClick={() => update({ kokoroVoice: v.id })}>
                  <span>
                    <strong>{v.name}</strong>
                    <span className="field-desc">
                      {v.accent} · {v.gender}
                    </span>
                  </span>
                  <span className="radio-dot" />
                </button>
                <button className="btn small" disabled={!model?.installed} onClick={() => preview(v.id)} aria-label={`Preview ${v.name}`}>
                  {previewing === v.id ? "Stop" : "Preview"}
                </button>
              </div>
            ))}
          </div>
          <label className="toggle-row">
            <span>
              <strong>Keep the voice warm</strong>
              <span className="field-desc">Load the model when Line to Ear starts so the first read begins quickly (uses ~0.5 GB RAM).</span>
            </span>
            <input type="checkbox" role="switch" checked={settings.preloadModel} onChange={(e) => update({ preloadModel: e.target.checked })} />
          </label>
        </div>
      </div>
    </div>
  );
}
