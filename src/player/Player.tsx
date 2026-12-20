import { useCallback, useEffect, useState } from "react";
import { api, onPlayerState, type PlayerState } from "../lib/api";
import { formatSpeed } from "../lib/format";
import { Icon } from "./icons";

const EMPTY: PlayerState = {
  sessionId: 0,
  status: "idle",
  index: 0,
  total: 0,
  sentence: "",
  provider: "",
  cloud: false,
  speed: 1,
  source: null,
  error: null,
  hint: null,
};

const STATUS_TEXT: Record<PlayerState["status"], string> = {
  idle: "Ready",
  loading: "Warming up the voice…",
  buffering: "Preparing…",
  playing: "Reading",
  paused: "Paused",
  done: "Done",
  error: "Couldn't read that",
  empty: "Nothing to read",
};

/** Sentence progress: one segment per sentence (or a bar for long texts). */
function Progress({ index, total, status }: { index: number; total: number; status: PlayerState["status"] }) {
  if (total <= 0) return <div className="rail" aria-hidden />;
  const doneCount = status === "done" ? total : index;
  if (total > 28) {
    const pct = Math.min(100, ((doneCount + (status === "done" ? 0 : 0.5)) / total) * 100);
    return (
      <div className="rail" aria-hidden>
        <div className="rail-fill" style={{ width: `${pct}%` }} />
      </div>
    );
  }
  return (
    <div className="segments" aria-hidden>
      {Array.from({ length: total }, (_, i) => (
        <span
          key={i}
          className={i < doneCount ? "seg done" : i === index && status !== "done" ? `seg now ${status}` : "seg"}
        />
      ))}
    </div>
  );
}

function Glyph({ status }: { status: PlayerState["status"] }) {
  if (status === "error") return <Icon name="alert" />;
  if (status === "empty") return <Icon name="cursor" />;
  if (status === "done") return <Icon name="check" />;
  return (
    <span className={`bars ${status}`} aria-hidden>
      <i />
      <i />
      <i />
      <i />
    </span>
  );
}

export function Player() {
  const [s, setS] = useState<PlayerState>(EMPTY);
  const [keys, setKeys] = useState<Record<string, string>>({});

  useEffect(() => {
    api.playerState().then(setS).catch(() => {});
    api
      .appInfo()
      .then((info) => setKeys(Object.fromEntries(info.playbackKeys.map(([k, a]) => [a, k.replace("Equal", "=").replace("Minus", "−")]))))
      .catch(() => {});
    const un = onPlayerState(setS);
    return () => {
      un.then((f) => f());
    };
  }, []);

  const cmd = useCallback((c: Parameters<typeof api.player>[0], v?: number) => {
    api.player(c, v).catch(() => {});
  }, []);

  // Keyboard support when the player has focus (e.g. via screen reader / click).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === " " || e.key === "k") {
        e.preventDefault();
        cmd("toggle");
      } else if (e.key === "ArrowLeft" || e.key === "r") cmd("replay");
      else if (e.key === "Escape") cmd("stop");
      else if (e.key === "+" || e.key === "=" || e.key === "ArrowUp") cmd("faster");
      else if (e.key === "-" || e.key === "ArrowDown") cmd("slower");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [cmd]);

  const active = s.status === "playing" || s.status === "paused" || s.status === "buffering" || s.status === "loading";
  const tip = (label: string, action: string) => (keys[action] ? `${label} (${keys[action]})` : label);
  const message = s.status === "error" ? s.error?.message : s.status === "empty" ? s.hint : null;

  return (
    <main className={`card state-${s.status}`} data-tauri-drag-region aria-live="polite">
      <div className="glyph" data-tauri-drag-region>
        <Glyph status={s.status} />
      </div>

      <section className="body" data-tauri-drag-region>
        <div className="meta" data-tauri-drag-region>
          <span className="status">{STATUS_TEXT[s.status]}</span>
          {s.provider && s.status !== "empty" && (
            <span className={s.cloud ? "badge cloud" : "badge"} title={s.cloud ? "This text is sent to Microsoft Azure to synthesise speech" : "Speech is generated on this PC"}>
              {s.cloud ? <Icon name="cloud" /> : <Icon name="chip" />}
              {s.cloud ? "Azure · sent to cloud" : s.provider}
            </span>
          )}
          {s.source === "fallback" && <span className="badge">offline fallback</span>}
          {s.total > 1 && active && (
            <span className="count">
              {s.index + 1}/{s.total}
            </span>
          )}
        </div>
        {message ? (
          <p className="message">{message}</p>
        ) : (
          <p className="sentence" title={s.sentence}>
            {s.sentence || "\u00a0"}
          </p>
        )}
        <Progress index={s.index} total={s.total} status={s.status} />
      </section>

      <nav className="controls" aria-label="Playback">
        {s.status === "error" || s.status === "empty" ? (
          <>
            {s.error?.offerLocal && (
              <button className="pill primary" onClick={() => api.playLocally().catch(() => {})}>
                Play locally
              </button>
            )}
            {s.error?.openSettings && (
              <button className="pill" onClick={() => cmd("settings")}>
                Settings
              </button>
            )}
            <button className="icon-btn" onClick={() => cmd("dismiss")} title="Close" aria-label="Close">
              <Icon name="close" />
            </button>
          </>
        ) : (
          <>
            <button className="icon-btn" onClick={() => cmd("replay")} disabled={!active} title={tip("Replay sentence", "replay")} aria-label="Replay sentence">
              <Icon name="replay" />
            </button>
            <button
              className="icon-btn main"
              onClick={() => cmd("toggle")}
              disabled={!active}
              title={tip(s.status === "paused" ? "Resume" : "Pause", "togglePause")}
              aria-label={s.status === "paused" ? "Resume" : "Pause"}
            >
              <Icon name={s.status === "paused" ? "play" : "pause"} />
            </button>
            <button className="icon-btn" onClick={() => cmd("stop")} title={tip("Stop", "stop")} aria-label="Stop">
              <Icon name="stop" />
            </button>
            <div className="speed" role="group" aria-label="Speed">
              <button onClick={() => cmd("slower")} title={tip("Slower", "speedDown")} aria-label="Slower">
                −
              </button>
              <span aria-live="polite">{formatSpeed(s.speed)}</span>
              <button onClick={() => cmd("faster")} title={tip("Faster", "speedUp")} aria-label="Faster">
                +
              </button>
            </div>
          </>
        )}
      </nav>
    </main>
  );
}
