import type { ComponentType } from "react";
import { AboutIcon, DiagnosticsIcon, ExpressiveIcon, GeneralIcon, VoicesIcon } from "./icons";

export type TabId = "general" | "voices" | "expressive" | "diagnostics" | "about";

interface Item {
  id: TabId;
  label: string;
  Icon: ComponentType;
}

const PRIMARY: Item[] = [
  { id: "general", label: "General", Icon: GeneralIcon },
  { id: "voices", label: "Offline Voices", Icon: VoicesIcon },
  { id: "expressive", label: "Expressive (Azure)", Icon: ExpressiveIcon },
];

const SECONDARY: Item[] = [
  { id: "diagnostics", label: "Diagnostics", Icon: DiagnosticsIcon },
  { id: "about", label: "About", Icon: AboutIcon },
];

interface Props {
  tab: TabId;
  collapsed: boolean;
  onSelect: (tab: TabId) => void;
}

export function Sidebar({ tab, collapsed, onSelect }: Props) {
  const items = (list: Item[]) =>
    list.map(({ id, label, Icon }) => (
      <li key={id}>
        {/* The label stays in the DOM when collapsed, so it still names the button. */}
        <button className="nav-item" aria-current={tab === id ? "page" : undefined} onClick={() => onSelect(id)}>
          <Icon />
          <span className="nav-label">{label}</span>
        </button>
        {collapsed && (
          <span className="nav-tip" aria-hidden="true">
            {label}
          </span>
        )}
      </li>
    ));

  return (
    <aside className="sidebar" id="sidebar">
      <div className="brand">
        <img src="/brand.svg" alt="" width={24} height={24} />
        <span className="brand-name">Line to Ear</span>
      </div>
      <nav aria-label="Settings sections">
        <ul>{items(PRIMARY)}</ul>
        <ul>{items(SECONDARY)}</ul>
      </nav>
    </aside>
  );
}
