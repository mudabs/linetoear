import { useCallback, useEffect, useState } from "react";
import { api, errorText, onSettingsChanged, type AppInfo, type Settings } from "../lib/api";
import { General } from "./General";
import { Voices } from "./Voices";
import { Expressive } from "./Expressive";
import { Diagnostics } from "./Diagnostics";
import { About } from "./About";

const TABS = [
  { id: "general", label: "General" },
  { id: "voices", label: "Offline voices" },
  { id: "expressive", label: "Expressive (Azure)" },
  { id: "diagnostics", label: "Diagnostics" },
  { id: "about", label: "About" },
] as const;

export type TabId = (typeof TABS)[number]["id"];

export interface SectionProps {
  settings: Settings;
  info: AppInfo;
  update: (patch: Partial<Settings>) => Promise<void>;
  go: (tab: TabId) => void;
}

export function SettingsApp() {
  const [tab, setTab] = useState<TabId>("general");
  const [settings, setSettings] = useState<Settings | null>(null);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    Promise.all([api.getSettings(), api.appInfo(), api.modelStatus()])
      .then(([s, i, m]) => {
        setSettings(s);
        setInfo(i);
        if (s.provider === "kokoro" && !m.installed) setTab("voices");
      })
      .catch((e) => setError(errorText(e)));
    const un = onSettingsChanged(setSettings);
    return () => {
      un.then((f) => f());
    };
  }, []);

  const update = useCallback(
    async (patch: Partial<Settings>) => {
      if (!settings) return;
      const next = { ...settings, ...patch };
      setSettings(next);
      try {
        setSettings(await api.saveSettings(next));
        setError(null);
      } catch (e) {
        setError(errorText(e));
      }
    },
    [settings],
  );

  if (!settings || !info) {
    return <div className="loading">{error ?? "Loading…"}</div>;
  }

  const props: SectionProps = { settings, info, update, go: setTab };

  return (
    <div className="shell">
      <aside className="nav">
        <div className="brand">
          <img src="/brand.svg" alt="" width={34} height={34} />
          <div>
            <div className="brand-name">Line to Ear</div>
            <div className="brand-tag">Highlight text. Hear it aloud.</div>
          </div>
        </div>
        <nav aria-label="Settings sections">
          {TABS.map((t) => (
            <button key={t.id} className={tab === t.id ? "nav-item active" : "nav-item"} aria-current={tab === t.id ? "page" : undefined} onClick={() => setTab(t.id)}>
              {t.label}
            </button>
          ))}
        </nav>
        <div className="nav-foot">v{info.version}</div>
      </aside>
      <main className="content">
        {error && (
          <div className="banner error" role="alert">
            {error}
          </div>
        )}
        {tab === "general" && <General {...props} />}
        {tab === "voices" && <Voices {...props} />}
        {tab === "expressive" && <Expressive {...props} />}
        {tab === "diagnostics" && <Diagnostics {...props} />}
        {tab === "about" && <About {...props} />}
      </main>
    </div>
  );
}
