// Typed bridge to the Rust core. Field names mirror the serde (camelCase) types.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Provider = "sample" | "kokoro" | "azure";

export interface Settings {
  readShortcut: string;
  clipboardShortcut: string;
  provider: Provider;
  kokoroVoice: string;
  azureRegion: string;
  azureVoice: string;
  azureStyle: string;
  azureConsent: boolean;
  autoFallbackLocal: boolean;
  speed: number;
  preloadModel: boolean;
  playbackHotkeys: boolean;
}

export type Status =
  | "idle"
  | "loading"
  | "buffering"
  | "playing"
  | "paused"
  | "done"
  | "error"
  | "empty";

export type ReadSource = "selection" | "clipboard" | "preview" | "fallback";

export interface PlayerError {
  message: string;
  offerLocal: boolean;
  openSettings: boolean;
}

export interface PlayerState {
  sessionId: number;
  status: Status;
  index: number;
  total: number;
  sentence: string;
  provider: string;
  cloud: boolean;
  speed: number;
  source: ReadSource | null;
  error: PlayerError | null;
  hint: string | null;
}

export interface ShortcutStatus {
  requested: string;
  active: string | null;
  error: string | null;
}

export interface ShortcutsStatus {
  read: ShortcutStatus;
  clipboard: ShortcutStatus;
}

export interface KokoroVoice {
  id: string;
  name: string;
  accent: string;
  gender: string;
}

export interface AppInfo {
  version: string;
  firstRun: boolean;
  auditionSentence: string;
  kokoroVoices: KokoroVoice[];
  featuredAzureVoices: string[];
  playbackKeys: [string, string][];
  logDir: string | null;
}

export interface ModelStatus {
  installed: boolean;
  loaded: boolean;
  lastLoadMs: number | null;
  title: string;
  downloadBytes: number;
  diskBytes: number;
  license: string;
  downloading: boolean;
}

export interface ModelProgress {
  stage: "downloading" | "verifying" | "extracting" | "done" | "ready" | "error" | "cancelled";
  received: number;
  total: number;
  message: string | null;
}

export interface AzureStatus {
  hasKey: boolean;
  maskedKey: string | null;
}

export interface AzureVoice {
  shortName: string;
  displayName: string;
  locale: string;
  gender: string;
  styleList: string[];
}

export interface VoiceDeliveries {
  voice: AzureVoice;
  deliveries: string[];
}

export interface TtsError {
  kind: "notConfigured" | "unauthorized" | "quotaExceeded" | "unavailable" | "failed";
  message: string;
}

export interface LatencyRecord {
  atUnixMs: number;
  provider: string;
  source: string;
  cold: boolean;
  firstSentenceChars: number;
  captureMs: number | null;
  firstAudioQueuedMs: number;
  firstSamplePlayedMs: number;
  leadingSilenceMs: number;
  speechAudibleMs: number;
}

export type PlayerCommand =
  | "toggle"
  | "replay"
  | "stop"
  | "dismiss"
  | "speed"
  | "faster"
  | "slower"
  | "settings";

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  setShortcut: (which: "read" | "clipboard", accel: string) =>
    invoke<ShortcutsStatus>("set_shortcut", { which, accel }),
  shortcutStatus: () => invoke<ShortcutsStatus>("get_shortcut_status"),
  playerState: () => invoke<PlayerState>("get_player_state"),
  player: (cmd: PlayerCommand, value?: number) => invoke<void>("player_command", { cmd, value }),
  readText: (text: string) => invoke<number>("read_text", { text }),
  trigger: (action: "selection" | "clipboard") => invoke<void>("trigger", { action }),
  playLocally: () => invoke<number>("play_locally"),
  previewKokoro: (voice: string) => invoke<number>("preview_kokoro", { voice }),
  previewSample: () => invoke<number>("preview_sample"),
  stopPreview: () => invoke<void>("stop_preview"),
  azureStatus: () => invoke<AzureStatus>("azure_status"),
  azureSetKey: (key: string) => invoke<AzureStatus>("azure_set_key", { key }),
  azureClearKey: () => invoke<AzureStatus>("azure_clear_key"),
  azureVoices: () => invoke<VoiceDeliveries[]>("azure_voices"),
  azureAudition: (voice: string, style: string) =>
    invoke<number>("azure_audition", { voice, style }),
  modelStatus: () => invoke<ModelStatus>("model_status"),
  downloadModel: () => invoke<void>("download_model"),
  cancelDownload: () => invoke<void>("cancel_download"),
  deleteModel: () => invoke<void>("delete_model"),
  unloadModel: () => invoke<void>("unload_model"),
  latencyRecords: () => invoke<LatencyRecord[]>("latency_records"),
};

export function onPlayerState(cb: (s: PlayerState) => void): Promise<UnlistenFn> {
  return listen<PlayerState>("player-state", (e) => cb(e.payload));
}

export function onModelProgress(cb: (p: ModelProgress) => void): Promise<UnlistenFn> {
  return listen<ModelProgress>("model-progress", (e) => cb(e.payload));
}

export function onSettingsChanged(cb: (s: Settings) => void): Promise<UnlistenFn> {
  return listen<Settings>("settings-changed", (e) => cb(e.payload));
}

/** Errors from commands arrive as strings or as serialized TtsError objects. */
export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return "Something went wrong.";
}
