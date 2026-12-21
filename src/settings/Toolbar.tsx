import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { SidebarIcon } from "./icons";

interface Props {
  collapsed: boolean;
  onToggleSidebar: () => void;
}

/** Replaces the native title bar. Tauri handles dragging and double-click on `data-tauri-drag-region`. */
export function Toolbar({ collapsed, onToggleSidebar }: Props) {
  const maximized = useMaximized();
  const toggleLabel = collapsed ? "Expand sidebar" : "Collapse sidebar";
  const maximizeLabel = maximized ? "Restore" : "Maximize";

  return (
    <header className="toolbar" data-tauri-drag-region>
      <button className="tool-btn" onClick={onToggleSidebar} aria-label={toggleLabel} aria-expanded={!collapsed} aria-controls="sidebar" title={toggleLabel}>
        <SidebarIcon />
      </button>
      <div className="window-controls">
        <button aria-label="Minimize" title="Minimize" onClick={() => void getCurrentWindow().minimize()}>
          <svg viewBox="0 0 10 10" aria-hidden="true">
            <path d="M0 5.5h10" />
          </svg>
        </button>
        <button aria-label={maximizeLabel} title={maximizeLabel} onClick={() => void getCurrentWindow().toggleMaximize()}>
          <svg viewBox="0 0 10 10" aria-hidden="true">
            {maximized ? <path d="M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2" /> : <path d="M.5.5h9v9h-9z" />}
          </svg>
        </button>
        <button className="close" aria-label="Close" title="Close" onClick={() => void getCurrentWindow().close()}>
          <svg viewBox="0 0 10 10" aria-hidden="true">
            <path d="M.5.5l9 9M9.5.5l-9 9" />
          </svg>
        </button>
      </div>
    </header>
  );
}

function useMaximized(): boolean {
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    const win = getCurrentWindow();
    const refresh = () => {
      win
        .isMaximized()
        .then(setMaximized)
        .catch(() => {});
    };
    refresh();
    const un = win.onResized(refresh);
    return () => {
      un.then((f) => f());
    };
  }, []);
  return maximized;
}
