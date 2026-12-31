// The only bridge between React and the Rust backend.
import { relaunch } from "@tauri-apps/plugin-process";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { open, save } from "@tauri-apps/plugin-dialog";
import { translate } from "../i18n";

import type {
  AppError,
  DeviceFlowStart,
  DictionaryMatch,
  DictionaryPreferences,
  DictionaryStatus,
  GitHubAuthPollResult,
  ImportMode,
  ImportOutcome,
  MiningSettings,
  OpenOnboardingEvent,
  PortableExportSummary,
  RecordingStatus,
  MediaPreview,
  MineResult,
  CapturableWindow,
  KnownState,
  AppInfo,
  AppSettings,
  JitenDeckPreview,
  JitenKeyStatus,
  PlatformInfo,
  ReaderLineEvent,
  ReadingSession,
  RefreshProgress,
  RefreshSummary,
  RunningGame,
  SaveVnResult,
  SessionEvent,
  StatsOverview,
  SyncOutcome,
  SyncStatus,
  TelemetrySnapshot,
  TexthookProbeResult,
  TextLine,
  TexthookStatusEvent,
  Vn,
  VnFilter,
  VnInput,
} from "../types/models";

function isAppError(value: unknown): value is AppError {
  return (
    typeof value === "object" &&
    value !== null &&
    "kind" in value &&
    "message" in value
  );
}

/** Normalises anything thrown by `invoke` into a typed `AppError`. */
export function toAppError(err: unknown): AppError {
  if (isAppError(err)) return err;
  return {
    kind: "tauri",
    message: err instanceof Error ? err.message : String(err),
  };
}

async function call<T>(
  cmd: string,
  args?: Record<string, unknown>,
): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (err) {
    throw toAppError(err);
  }
}

/** Detects whether the current Webview is the secondary `reader` panel. */
export function isReaderWindow(): boolean {
  if (new URLSearchParams(window.location.search).get("window") === "reader") {
    return true;
  }
  try {
    return getCurrentWebviewWindow().label === "reader";
  } catch {
    return false;
  }
}

export const api = {
  // Library
  listVns: (filter: VnFilter) => call<Vn[]>("list_vns", { filter }),
  getVn: (id: number) => call<Vn>("get_vn", { id }),
  createVn: (input: VnInput) => call<SaveVnResult>("create_vn", { input }),
  updateVn: (id: number, input: VnInput) =>
    call<SaveVnResult>("update_vn", { id, input }),
  linkVnExecutable: (id: number, exePath: string) =>
    call<Vn>("link_vn_executable", { id, exePath }),
  deleteVn: (id: number) => call<void>("delete_vn", { id }),
  listSessions: (vnId: number) =>
    call<ReadingSession[]>("list_sessions", { vnId }),
  suggestTitle: (exePath: string) => call<string>("suggest_title", { exePath }),

  // Jiten
  jitenSearch: (query: string) =>
    call<JitenDeckPreview[]>("jiten_search", { query }),
  refreshVnMetadata: (id: number) => call<Vn>("refresh_vn_metadata", { id }),
  refreshLibraryMetadata: () =>
    call<RefreshSummary>("refresh_library_metadata"),

  // Launcher
  launchVn: (id: number) => call<RunningGame>("launch_vn", { id }),
  getRunningVns: () => call<RunningGame[]>("get_running_vns"),

  // Reader & Texthooker (Phase 2)
  openReaderWindow: () => call<void>("open_reader_window"),
  setReaderAlwaysOnTop: (alwaysOnTop: boolean) =>
    call<AppSettings>("set_reader_always_on_top", { alwaysOnTop }),
  testTexthookConnection: (url: string) =>
    call<TexthookProbeResult>("test_texthook_connection", { url }),
  openOnboardingGuide: (step = 1) =>
    call<void>("open_onboarding_guide", { step }),
  texthookConnect: (url?: string | null) =>
    call<TexthookStatusEvent>("texthook_connect", { url: url ?? null }),
  texthookDisconnect: () => call<TexthookStatusEvent>("texthook_disconnect"),
  texthookStatus: () => call<TexthookStatusEvent>("texthook_status"),
  getTelemetryState: () => call<TelemetrySnapshot>("get_telemetry_state"),
  bindReaderSession: (vnId: number | null) =>
    call<TelemetrySnapshot>("bind_reader_session", { vnId }),
  listRecentLines: (vnId?: number | null, limit = 200) =>
    call<TextLine[]>("list_recent_lines", { vnId: vnId ?? null, limit }),
  deleteTextLine: (lineId: number) =>
    call<TextLine>("delete_text_line", { lineId }),

  // Statistics (Phase 2)
  getStatsOverview: () => call<StatsOverview>("get_stats_overview"),

  // Settings
  getSettings: () => call<AppSettings>("get_settings"),
  updateSettings: (settings: AppSettings) =>
    call<AppSettings>("update_settings", { settings }),
  getPlatformInfo: () => call<PlatformInfo>("get_platform_info"),
  getAppInfo: () => call<AppInfo>("get_app_info"),
  jitenKeyStatus: () => call<JitenKeyStatus>("jiten_key_status"),
  setJitenKey: (key: string) => call<JitenKeyStatus>("set_jiten_key", { key }),
  testJitenKey: () => call<JitenKeyStatus>("test_jiten_key"),
  deleteJitenKey: () => call<JitenKeyStatus>("delete_jiten_key"),
} as const;

export const events = {
  onSessionUpdated: (cb: (e: SessionEvent) => void): Promise<UnlistenFn> =>
    listen<SessionEvent>("vn-session-updated", (e) => cb(e.payload)),
  onRefreshProgress: (cb: (e: RefreshProgress) => void): Promise<UnlistenFn> =>
    listen<RefreshProgress>("jiten-refresh-progress", (e) => cb(e.payload)),
  onTexthookStatusChanged: (
    cb: (e: TexthookStatusEvent) => void,
  ): Promise<UnlistenFn> =>
    listen<TexthookStatusEvent>("texthook-status-changed", (e) =>
      cb(e.payload),
    ),
  onReaderLineReceived: (
    cb: (e: ReaderLineEvent) => void,
  ): Promise<UnlistenFn> =>
    listen<ReaderLineEvent>("reader-line-received", (e) => cb(e.payload)),
  onTelemetryUpdated: (
    cb: (e: TelemetrySnapshot) => void,
  ): Promise<UnlistenFn> =>
    listen<TelemetrySnapshot>("telemetry-updated", (e) => cb(e.payload)),
  onSettingsUpdated: (
    cb: (e: AppSettings) => void,
  ): Promise<UnlistenFn> =>
    listen<AppSettings>("settings-updated", (e) => cb(e.payload)),
  onOpenOnboarding: (
    cb: (e: OpenOnboardingEvent) => void,
  ): Promise<UnlistenFn> =>
    listen<OpenOnboardingEvent>("open-onboarding", (e) => cb(e.payload)),
  onSyncStatusUpdated: (
    cb: (e: SyncStatus) => void,
  ): Promise<UnlistenFn> =>
    listen<SyncStatus>("sync-status-updated", (e) => cb(e.payload)),
} as const;

export const syncApi = {
  getStatus: () => call<SyncStatus>("get_sync_status"),
  syncNow: () => call<SyncOutcome>("sync_now"),
  configureFolder: (path: string | null) =>
    call<SyncStatus>("configure_sync_folder", { path }),
  githubAuthStart: (clientIdOverride?: string | null) =>
    call<DeviceFlowStart>("github_auth_start", {
      clientIdOverride: clientIdOverride ?? null,
    }),
  githubAuthPoll: (deviceCode: string, clientIdOverride?: string | null) =>
    call<GitHubAuthPollResult>("github_auth_poll", {
      deviceCode,
      clientIdOverride: clientIdOverride ?? null,
    }),
  githubAuthLogout: () => call<SyncStatus>("github_auth_logout"),
  exportBackup: (path: string) =>
    call<PortableExportSummary>("export_portable_backup", { path }),
  importBackup: (path: string, mode: ImportMode) =>
    call<ImportOutcome>("import_portable_backup", { path, mode }),
} as const;

export const dialogs = {
  /** Native picker for a game executable. Returns `null` if cancelled. */
  pickExecutable: async (windowsOnly: boolean): Promise<string | null> => {
    const result = await open({
      multiple: false,
      directory: false,
      title: translate("dialog.pickExecutableTitle"),
      filters: windowsOnly
        ? [
            {
              name: translate("dialog.filterWindowsExe"),
              extensions: ["exe", "bat", "lnk"],
            },
          ]
        : [
            {
              name: translate("dialog.filterExecutable"),
              extensions: ["exe", "bat", "lnk", "sh", "AppImage", "x86_64"],
            },
            { name: translate("dialog.filterAllFiles"), extensions: ["*"] },
          ],
    });
    return typeof result === "string" ? result : null;
  },
  pickDirectory: async (title: string): Promise<string | null> => {
    const result = await open({ multiple: false, directory: true, title });
    return typeof result === "string" ? result : null;
  },
  saveBackup: async (): Promise<string | null> => {
    const stamp = new Date().toISOString().slice(0, 10);
    const result = await save({
      title: translate("dialog.exportBackupTitle"),
      defaultPath: `kotozumi-backup-${stamp}.kotozumi.json`,
      filters: [
        {
          name: translate("dialog.filterBackup"),
          extensions: ["json"],
        },
      ],
    });
    return typeof result === "string" ? result : null;
  },
  pickBackup: async (): Promise<string | null> => {
    const result = await open({
      multiple: false,
      directory: false,
      title: translate("dialog.importBackupTitle"),
      filters: [
        {
          name: translate("dialog.filterBackup"),
          extensions: ["json"],
        },
      ],
    });
    return typeof result === "string" ? result : null;
  },
} as const;

/** Local cover path → URL served by Tauri's asset protocol, with optional cache-busting key. */
export function coverSrc(
  path: string | null,
  cacheKey?: string | null,
): string | null {
  if (!path) return null;
  const base = convertFileSrc(path);
  return cacheKey ? `${base}?v=${encodeURIComponent(cacheKey)}` : base;
}

export const dictionary = {
  unknown: (text: string) => call<[number, number][]>("unknown_ranges", { text }),
  lookup: (text: string, charOffset: number) =>
    call<{ start: number; matches: DictionaryMatch[] }>("lookup_term", { text, charOffset }),
  mark: (lemma: string, reading: string, state: KnownState) =>
    call<void>("set_word_known_state", { lemma, reading, state }),
  status: () => call<DictionaryStatus>("dictionary_status"),
  preferences: () => call<DictionaryPreferences>("dictionary_preferences"),
  save: (prefs: DictionaryPreferences) =>
    call<void>("save_dictionary_preferences", { prefs }),
  select: (frequency: boolean) =>
    open({
      multiple: false,
      directory: false,
      filters: [
        frequency
          ? {
              name: translate("dialog.filterFrequencies"),
              extensions: ["csv", "zip"],
            }
          : { name: translate("dialog.filterYomitan"), extensions: ["zip"] },
      ],
    }),
  install: (path: string) => call<number>("import_dictionary", { path }),
  ranks: (path: string | null, vn: boolean) =>
    call<number>("import_frequencies", { path, vn }),
  ping: (url: string) => call<number>("anki_ping", { url }),
  decks: (url: string) => call<string[]>("anki_list_decks", { url }),
  models: (url: string) =>
    call<Record<string, string[]>>("anki_list_models", { url }),
  syncAnki: () => call<number>("sync_known_words_from_anki"),
  syncJiten: () => call<number>("sync_known_words_from_jiten"),
  onProgress: (cb: (n: number) => void) =>
    listen<number>("dict-import-progress", (e) => cb(e.payload)),
  onHover: (cb: (enabled: boolean) => void) =>
    listen<boolean>("dictionary-hover", (e) => cb(e.payload)),
  onWords: (cb: () => void) => listen("known-words-changed", cb),
};

export interface Suggestion {
  lineId: number;
  offset: number;
  count: number;
  example: string;
  entry: DictionaryMatch;
}

export interface StudyReport {
  lines: number;
  names: { spelling: string; reading: string; count: number; example: string }[];
  suggestions: Suggestion[];
}

export const haruhi = {
  report: (vnId: number) => call<StudyReport>("haruhi_report", { vnId }),
  save: (vnId: number, { lineId, offset, entry }: Suggestion) =>
    call<void>("save_suggestion", { vnId, lineId, offset, expression: entry.expression, reading: entry.reading }),
};

export interface SavedExample {
  key: string;
  entry: DictionaryMatch;
  offset: number;
  text: string;
  capturedAt: string;
}

export const mining = {
  pending: () => call<SavedExample[]>("mining_queue"),
  remove: (key: string) => call<void>("remove_example", { key }),
  onQueue: (cb: () => void) => listen("mining-queue-changed", cb),
  settings: () => call<MiningSettings>("mining_settings"),
  save: (settings: MiningSettings) =>
    call<void>("save_mining_settings", { settings }),
  status: (enabled?: boolean) =>
    call<RecordingStatus>("recording_status", { enabled: enabled ?? null }),
  windows: () => call<CapturableWindow[]>("list_capturable_windows"),
  pin: (id: string | null) => call<void>("set_capture_window", { id }),
  opus: () => call<boolean>("has_opus"),
  preview: (settings: MiningSettings, lineId: number | null = null) =>
    call<MediaPreview>("preview_mine_media", { settings, lineId }),
  mine: (request: {
    textOnly?: boolean;
    lineId: number;
    text: string;
    capturedAt: string;
    offset: number;
    entry: DictionaryMatch;
  }) => call<MineResult>("mine_to_anki", { request }),
  onMined: (
    cb: (e: { expression: string; reading: string; state: KnownState }) => void,
  ) => listen<Parameters<typeof cb>[0]>("word-mined", (e) => cb(e.payload)),
};

export interface SteamGame {
  appId: number;
  name: string;
  installDir: string;
  executables: string[];
  prefix: string | null;
  prefixExists: boolean;
  proton: string | null;
  steamRoot: string;
}
export const games = {
  scan: () => call<SteamGame[]>("scan_steam"),
  detect: (path: string) => call<string>("detect_pe", { path }),
};
export function engineMessage(message: string) {
  const [reason] = message.split("\n");
  switch (reason) {
    case "steamMissing": case "steamTimeout": case "steamRunning":
      return translate(`engine.${reason}`);
    default: return message;
  }
}

export interface OcrOptions { key: "shift" | "control" | "alt" | "off"; enabled: boolean; top: number; bottom: number }
export const expandLibrary = () => getCurrentWebviewWindow().maximize();
export const dialogue = {
  configure: (sessionId:number, options?: OcrOptions) =>
    call<OcrOptions>("configure_auto_ocr", {sessionId, options: options ?? null}),
  status: (cb: (payload:[number,string])=>void) =>
    listen<[number,string]>("ocr-status", event => cb(event.payload)),
  read: (sessionId: number, top: number, bottom: number) =>
    call<string>("read_dialogue", { sessionId, top, bottom }),
  accept: (sessionId: number, text: string) => call<void>("accept_dialogue", { sessionId, text }),
};

export interface UpdateInfo {
  channel: "deb" | "pacman" | "aur" | "appimage" | "windows" | "manual";
  enabled: boolean;
  version: string;
}

export const updates = {
  info: () => call<UpdateInfo>("update_info"),
  check: () => call<string | null>("check_update"),
  install: async (version: string) => {
    await call<void>("install_update", { version });
    await relaunch();
  },
};
