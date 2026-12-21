const KEY = "settings.sidebarCollapsed";

/** Sidebar state is a view preference, so it lives in the webview's own storage. */
export function loadCollapsed(): boolean {
  try {
    return localStorage.getItem(KEY) === "1";
  } catch {
    return false;
  }
}

export function saveCollapsed(collapsed: boolean): void {
  try {
    localStorage.setItem(KEY, collapsed ? "1" : "0");
  } catch {
    // Storage unavailable: the choice still applies until the app exits.
  }
}
