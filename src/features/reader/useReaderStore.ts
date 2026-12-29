import { create } from "zustand";

import { DEFAULT_LANGUAGE, useI18nStore } from "../../i18n";
import { api, engine, toAppError } from "../../lib/tauri";
import type {
  AppSettings,
  ReaderLineEvent,
  TelemetrySnapshot,
  TexthookStatusEvent,
  Vn,
} from "../../types/models";

export interface ReaderLine {
  /** Stable React key (`line-{dbId}` or `ephemeral-{seq}`). */
  key: string;
  /** Positive SQLite id when persisted; `0` when unbound/ephemeral. */
  id: number;
  vnId: number | null;
  sessionId: number | null;
  content: string;
  charCount: number;
  capturedAt: string;
}

const MAX_RENDERED_LINES = 2000;

const DEFAULT_SETTINGS: AppSettings = {
  defaultWineBinary: null,
  defaultWinePrefix: null,
  globalLaunchArgs: null,
  uiLanguage: DEFAULT_LANGUAGE,
  texthookWsUrl: "ws://127.0.0.1:2333",
  texthookDedupMs: 200,
  afkTimeoutSecs: 60,
  autoOpenReader: true,
  readerFontSize: 20,
  readerLineHeight: 1.7,
  readerFontFamily: "sans",
  readerAlwaysOnTop: false,
  onboardingCompleted: true,
  onboardingVersion: 0,
  dailyCharGoal: null,
  syncMode: "local",
  syncFolderPath: null,
  syncAutoEnabled: false,
  syncLastAt: null,
  syncGithubUser: null,
  syncGithubGistId: null,
  syncGithubClientId: null,
};

const DEFAULT_STATUS: TexthookStatusEvent = {
  status: "disconnected",
  url: "ws://127.0.0.1:2333",
  message: null,
};

const DEFAULT_TELEMETRY: TelemetrySnapshot = {
  vnId: null,
  sessionId: null,
  source: "none",
  charsRead: 0,
  linesRead: 0,
  activeSeconds: 0,
  cpm: 0,
  cph: 0,
  pausedAfk: false,
  afkTimeoutSecs: 60,
  lastActivityAt: null,
};

let ephemeralSeq = 1;

function toReaderLine(event: ReaderLineEvent): ReaderLine {
  const key = event.id > 0 ? `line-${event.id}` : `ephemeral-${ephemeralSeq++}`;
  return {
    key,
    id: event.id,
    vnId: event.vnId,
    sessionId: event.sessionId,
    content: event.content,
    charCount: event.charCount,
    capturedAt: event.capturedAt,
  };
}

interface ReaderState {
  lines: ReaderLine[];
  vns: Vn[];
  settings: AppSettings;
  wsStatus: TexthookStatusEvent;
  telemetry: TelemetrySnapshot;
  bootstrapping: boolean;
  loadingHistory: boolean;
  errorMessage: string | null;
  engineFailure: string | null;
  restarting: boolean;
  restartEngine: () => Promise<void>;

  bootstrap: () => Promise<void>;
  refreshVns: () => Promise<void>;
  loadHistory: (limit?: number, vnIdOverride?: number | null) => Promise<void>;
  appendLine: (event: ReaderLineEvent) => void;
  deleteLine: (line: ReaderLine) => Promise<void>;

  bindSession: (vnId: number | null) => Promise<void>;
  toggleConnection: () => Promise<void>;
  reconnect: () => Promise<void>;
  connectWithUrl: (url: string) => Promise<void>;
  toggleAlwaysOnTop: () => Promise<void>;
  updateTypography: (
    patch: Partial<Pick<AppSettings, "readerFontSize" | "readerLineHeight" | "readerFontFamily">>,
  ) => Promise<void>;

  setSettings: (settings: AppSettings) => void;
  setWsStatus: (status: TexthookStatusEvent) => void;
  setTelemetry: (snapshot: TelemetrySnapshot) => void;
  clearError: () => void;
}

export const useReaderStore = create<ReaderState>((set, get) => ({
  lines: [],
  vns: [],
  settings: { ...DEFAULT_SETTINGS },
  wsStatus: { ...DEFAULT_STATUS },
  telemetry: { ...DEFAULT_TELEMETRY },
  bootstrapping: true,
  loadingHistory: false,
  errorMessage: null,

  engineFailure: null,
  restarting: false,
  restartEngine: async () => {
    const { telemetry, restarting } = get();
    if (!telemetry.vnId || restarting) return;
    set({ restarting: true, engineFailure: null });
    try {
      await engine.restart(telemetry.vnId);
    } catch (error) {
      if (get().telemetry.sessionId === telemetry.sessionId)
        set({ engineFailure: toAppError(error).message });
    } finally {
      set({ restarting: false });
    }
  },
  clearError: () => set({ errorMessage: null }),

  bootstrap: async () => {
    set({ bootstrapping: true, errorMessage: null });
    try {
      const [vns, settings, wsStatus, telemetry] = await Promise.all([
        api.listVns({ sort: "lastPlayed" }),
        api.getSettings(),
        api.texthookStatus(),
        api.getTelemetryState(),
      ]);

      useI18nStore.getState().setLanguage(settings.uiLanguage);

      const history = await api.listRecentLines(telemetry.vnId, 200);
      set({
        vns,
        settings,
        wsStatus,
        telemetry,
        lines: history.map((row) => ({
          key: `line-${row.id}`,
          id: row.id,
          vnId: row.vnId,
          sessionId: row.sessionId,
          content: row.content,
          charCount: row.charCount,
          capturedAt: row.capturedAt,
        })),
        bootstrapping: false,
      });
    } catch (err) {
      set({ bootstrapping: false, errorMessage: toAppError(err).message });
    }
  },

  refreshVns: async () => {
    try {
      const vns = await api.listVns({ sort: "lastPlayed" });
      set({ vns });
    } catch {
      // Non-fatal background refresh
    }
  },

  loadHistory: async (limit = 200, vnIdOverride) => {
    const vnId = vnIdOverride !== undefined ? vnIdOverride : get().telemetry.vnId;
    set({ loadingHistory: true, errorMessage: null });
    try {
      const history = await api.listRecentLines(vnId, limit);
      set({
        lines: history.map((row) => ({
          key: `line-${row.id}`,
          id: row.id,
          vnId: row.vnId,
          sessionId: row.sessionId,
          content: row.content,
          charCount: row.charCount,
          capturedAt: row.capturedAt,
        })),
        loadingHistory: false,
      });
    } catch (err) {
      set({ loadingHistory: false, errorMessage: toAppError(err).message });
    }
  },

  appendLine: (event) => {
    set((s) => {
      if (event.id > 0 && s.lines.some((l) => l.id === event.id)) {
        return s;
      }
      const next = [...s.lines, toReaderLine(event)];
      return {
        lines: next.length > MAX_RENDERED_LINES ? next.slice(next.length - MAX_RENDERED_LINES) : next,
      };
    });
  },

  deleteLine: async (line) => {
    if (line.id <= 0) {
      set((s) => ({ lines: s.lines.filter((l) => l.key !== line.key) }));
      return;
    }
    try {
      await api.deleteTextLine(line.id);
      set((s) => ({ lines: s.lines.filter((l) => l.id !== line.id) }));
    } catch (err) {
      set({ errorMessage: toAppError(err).message });
    }
  },

  bindSession: async (vnId) => {
    set({ errorMessage: null });
    try {
      const snapshot = await api.bindReaderSession(vnId);
      set({ telemetry: snapshot });
      await get().loadHistory(200, snapshot.vnId);
    } catch (err) {
      set({ errorMessage: toAppError(err).message });
    }
  },

  toggleConnection: async () => {
    const cur = get().wsStatus.status;
    set({ errorMessage: null });
    try {
      if (cur === "disconnected") {
        const next = await api.texthookConnect();
        set({ wsStatus: next });
      } else {
        const next = await api.texthookDisconnect();
        set({ wsStatus: next });
      }
    } catch (err) {
      set({ errorMessage: toAppError(err).message });
    }
  },

  reconnect: async () => {
    set({ errorMessage: null });
    try {
      const next = await api.texthookConnect();
      set({ wsStatus: next });
    } catch (err) {
      set({ errorMessage: toAppError(err).message });
    }
  },

  connectWithUrl: async (url) => {
    set({ errorMessage: null });
    try {
      const next = await api.texthookConnect(url);
      set((s) => ({
        wsStatus: next,
        settings: { ...s.settings, texthookWsUrl: next.url },
      }));
    } catch (err) {
      set({ errorMessage: toAppError(err).message });
    }
  },

  toggleAlwaysOnTop: async () => {
    const nextValue = !get().settings.readerAlwaysOnTop;
    try {
      const saved = await api.setReaderAlwaysOnTop(nextValue);
      set({ settings: saved });
    } catch (err) {
      set({ errorMessage: toAppError(err).message });
    }
  },

  updateTypography: async (patch) => {
    const optimistic = { ...get().settings, ...patch };
    set({ settings: optimistic });
    try {
      const saved = await api.updateSettings(optimistic);
      set({ settings: saved });
    } catch (err) {
      set({ errorMessage: toAppError(err).message });
    }
  },

  setSettings: (settings) => {
    useI18nStore.getState().setLanguage(settings.uiLanguage);
    set({ settings });
  },

  setWsStatus: (wsStatus) => set(wsStatus.status === "connected" ? {wsStatus, engineFailure: null} : {wsStatus}),

  setTelemetry: (telemetry) => {
    const prevVn = get().telemetry.vnId;
    set(telemetry.sessionId !== get().telemetry.sessionId ? {telemetry, engineFailure: null} : {telemetry});
    if (telemetry.vnId !== prevVn) {
      void get().loadHistory(200, telemetry.vnId);
    }
  },
}));
