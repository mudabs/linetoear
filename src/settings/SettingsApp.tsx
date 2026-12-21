import { useCallback, useEffect, useState } from "react";
import { api, errorText, onSettingsChanged, type AppInfo, type Settings } from "../lib/api";
import { General } from "./General";
import { Voices } from "./Voices";
import { Expressive } from "./Expressive";
import { Diagnostics } from "./Diagnostics";
import { About } from "./About";
import { Sidebar, type TabId } from "./Sidebar";
import { Toolbar } from "./Toolbar";
import { loadCollapsed, saveCollapsed } from "./sidebarState";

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
  const [collapsed, setCollapsed] = useState(loadCollapsed);

  const toggleSidebar = () => {
    setCollapsed(!collapsed);
    saveCollapsed(!collapsed);
  };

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

  const props: SectionProps | null = settings && info && { settings, info, update, go: setTab };

  return (
    <div className={collapsed ? "shell collapsed" : "shell"}>
      <Toolbar collapsed={collapsed} onToggleSidebar={toggleSidebar} />
      <Sidebar tab={tab} collapsed={collapsed} onSelect={setTab} />
      {/* Keyed by tab so every page opens scrolled to its heading. */}
      <main className="content" key={tab}>
        {error && (
          <div className="banner error" role="alert">
            {error}
          </div>
        )}
        {!props && !error && <div className="loading">Loading…</div>}
        {props && tab === "general" && <General {...props} />}
        {props && tab === "voices" && <Voices {...props} />}
        {props && tab === "expressive" && <Expressive {...props} />}
        {props && tab === "diagnostics" && <Diagnostics {...props} />}
        {props && tab === "about" && <About {...props} />}
      </main>
    </div>
  );
}
