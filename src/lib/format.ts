// Small pure helpers shared by both windows (unit-tested).

export function formatBytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return "0 MB";
  const mb = n / (1024 * 1024);
  if (mb >= 1024) return `${(mb / 1024).toFixed(1)} GB`;
  return `${mb >= 100 ? Math.round(mb) : mb.toFixed(1)} MB`;
}

export function formatSpeed(s: number): string {
  return `${(Math.round(s * 100) / 100).toFixed(s * 10 === Math.round(s * 10) ? 1 : 2)}×`;
}

export function formatMs(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms)) return "—";
  return ms >= 1000 ? `${(ms / 1000).toFixed(2)} s` : `${Math.round(ms)} ms`;
}

/** "customerservice" → "Customer service", "natural" → "Natural". */
export function deliveryLabel(style: string): string {
  const known: Record<string, string> = {
    customerservice: "Customer service",
    "narration-professional": "Narration (professional)",
    "narration-relaxed": "Narration (relaxed)",
    "newscast-casual": "Newscast (casual)",
    "newscast-formal": "Newscast (formal)",
    "documentary-narration": "Documentary narration",
    "chat-casual": "Chat (casual)",
  };
  if (known[style]) return known[style];
  const spaced = style.replace(/[-_]/g, " ").replace(/([a-z])([A-Z])/g, "$1 $2");
  return spaced.charAt(0).toUpperCase() + spaced.slice(1).toLowerCase();
}

/** "en-US-AvaNeural" → "Ava". */
export function azureVoiceName(shortName: string): string {
  const last = shortName.split("-").pop() ?? shortName;
  return last.replace(/(Multilingual)?Neural$/, "") || shortName;
}

const KEY_NAMES: Record<string, string> = {
  " ": "Space",
  "=": "Equal",
  "+": "Equal",
  "-": "Minus",
  ",": "Comma",
  ".": "Period",
  "/": "Slash",
  ";": "Semicolon",
};

/**
 * Turn a keydown event into an accelerator like "Ctrl+Alt+R".
 * Returns null while only modifiers are held.
 */
export function acceleratorFromEvent(e: {
  key: string;
  code?: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}): string | null {
  if (["Control", "Alt", "Shift", "Meta", "AltGraph", "OS"].includes(e.key)) return null;
  let key: string;
  if (e.code && /^Key[A-Z]$/.test(e.code)) key = e.code.slice(3);
  else if (e.code && /^Digit[0-9]$/.test(e.code)) key = e.code.slice(5);
  else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(e.key)) key = e.key;
  else if (KEY_NAMES[e.key]) key = KEY_NAMES[e.key];
  else if (e.key.length === 1) key = e.key.toUpperCase();
  else key = e.key; // ArrowLeft, Home, ...
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Win");
  parts.push(key);
  return parts.join("+");
}

/** "Ctrl+Alt+Equal" → ["Ctrl", "Alt", "="] for keycap display. */
export function keycaps(accel: string): string[] {
  const pretty: Record<string, string> = { Equal: "=", Minus: "−", Comma: ",", Period: "." };
  return accel.split("+").map((k) => pretty[k] ?? k);
}
