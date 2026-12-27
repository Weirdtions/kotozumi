import { create } from "zustand";

import { DEFAULT_LANGUAGE, translate, useI18nStore } from "../i18n";
import { api, syncApi, engineMessage, toAppError } from "../lib/tauri";
import type {
  AppInfo,
  AppSettings,
  JitenKeyStatus,
  PlatformInfo,
  RefreshProgress,
  RefreshSummary,
  RunningGame,
  SessionEvent,
  SyncOutcome,
  SyncStatus,
  Vn,
  VnFilter,
  VnInput,
} from "../types/models";

export type ToastTone = "info" | "success" | "warning" | "error";

export interface Toast {
  id: number;
  tone: ToastTone;
  title: string;
  detail?: string;
}

const DEFAULT_FILTER: VnFilter = {
  search: "",
  minDifficulty: null,
  maxDifficulty: null,
  minCoverage: null,
  maxCoverage: null,
  sort: "coverageDesc",
};

const EMPTY_SETTINGS: AppSettings = {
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

let nextToastId = 1;

interface LibraryState {
  vns: Vn[];
  filter: VnFilter;
  launching: Record<number, boolean>;
  running: Record<number, RunningGame>;
  platform: PlatformInfo | null;
  appInfo: AppInfo | null;
  settings: AppSettings;
  keyStatus: JitenKeyStatus | null;
  syncStatus: SyncStatus | null;

  bootstrapping: boolean;
  loadingLibrary: boolean;
  syncing: boolean;
  refreshingIds: Record<number, boolean>;
  libraryRefresh: RefreshProgress | null;
  toasts: Toast[];

  bootstrap: () => Promise<void>;
  loadLibrary: (override?: VnFilter) => Promise<void>;
  setFilter: (patch: Partial<VnFilter>) => void;
  resetFilters: () => void;

  createVn: (input: VnInput) => Promise<Vn>;
  updateVn: (id: number, input: VnInput) => Promise<Vn>;
  linkVnExecutable: (id: number, exePath: string) => Promise<Vn>;
  deleteVn: (id: number) => Promise<void>;
  launchVn: (id: number) => Promise<void>;
  openReaderWindow: () => Promise<void>;
  refreshVn: (id: number) => Promise<void>;
  refreshLibrary: () => Promise<RefreshSummary | null>;

  loadSyncStatus: () => Promise<SyncStatus | null>;
  syncNow: () => Promise<SyncOutcome | null>;

  saveSettings: (settings: AppSettings) => Promise<void>;
  saveJitenKey: (key: string) => Promise<JitenKeyStatus>;
  testJitenKey: () => Promise<JitenKeyStatus>;
  deleteJitenKey: () => Promise<void>;

  handleSettingsUpdated: (settings: AppSettings) => void;
  handleSyncStatusUpdated: (status: SyncStatus) => void;
  handleSessionEvent: (event: SessionEvent) => void;
  handleRefreshProgress: (progress: RefreshProgress) => void;
  pushToast: (toast: Omit<Toast, "id">) => void;
  dismissToast: (id: number) => void;
}

export const useLibraryStore = create<LibraryState>((set, get) => ({
  vns: [],
  filter: { ...DEFAULT_FILTER },
  launching: {},
  running: {},
  platform: null,
  appInfo: null,
  settings: { ...EMPTY_SETTINGS },
  keyStatus: null,
  syncStatus: null,

  bootstrapping: true,
  loadingLibrary: false,
  syncing: false,
  refreshingIds: {},
  libraryRefresh: null,
  toasts: [],

  pushToast: (toast) => {
    const id = nextToastId++;
    set((s) => ({ toasts: [...s.toasts.slice(-4), { ...toast, id }] }));
    const duration = toast.tone === "error" ? 6500 : 4200;
    window.setTimeout(() => {
      get().dismissToast(id);
    }, duration);
  },

  dismissToast: (id) => {
    set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
  },

  bootstrap: async () => {
    set({ bootstrapping: true });
    try {
      const [platform, appInfo, settings, keyStatus, runningList, vns, syncStatus] =
        await Promise.all([
          api.getPlatformInfo(),
          api.getAppInfo(),
          api.getSettings(),
          api.jitenKeyStatus().catch(() => ({
            configured: false,
            masked: null,
            valid: null,
            message: translate("toast.keyringUnavailable"),
          })),
          api.getRunningVns(),
          api.listVns(get().filter),
          syncApi.getStatus().catch(() => null),
        ]);

      useI18nStore.getState().setLanguage(settings.uiLanguage);

      const running: Record<number, RunningGame> = {};
      for (const item of runningList) {
        running[item.vnId] = item;
      }

      set({
        platform,
        appInfo,
        settings,
        keyStatus,
        syncStatus,
        running,
        vns,
        bootstrapping: false,
      });
    } catch (err) {
      const e = toAppError(err);
      set({ bootstrapping: false });
      get().pushToast({ tone: "error", title: translate("toast.bootError"), detail: e.message });
    }
  },

  loadLibrary: async (override) => {
    const filter = override ?? get().filter;
    set({ loadingLibrary: true });
    try {
      const vns = await api.listVns(filter);
      set({ vns, loadingLibrary: false });
    } catch (err) {
      const e = toAppError(err);
      set({ loadingLibrary: false });
      get().pushToast({
        tone: "error",
        title: translate("toast.loadLibraryError"),
        detail: e.message,
      });
    }
  },

  setFilter: (patch) => {
    const next = { ...get().filter, ...patch };
    set({ filter: next });
    void get().loadLibrary(next);
  },

  resetFilters: () => {
    const next: VnFilter = { ...DEFAULT_FILTER, sort: get().filter.sort };
    set({ filter: next });
    void get().loadLibrary(next);
  },

  createVn: async (input) => {
    const result = await api.createVn(input);
    await get().loadLibrary();
    if (result.warning) {
      get().pushToast({
        tone: "warning",
        title: translate("toast.vnAddedWarning"),
        detail: result.warning,
      });
    } else {
      get().pushToast({
        tone: "success",
        title: translate("toast.vnAdded", { title: result.vn.title }),
      });
    }
    return result.vn;
  },

  updateVn: async (id, input) => {
    const result = await api.updateVn(id, input);
    await get().loadLibrary();
    if (result.warning) {
      get().pushToast({
        tone: "warning",
        title: translate("toast.vnUpdatedWarning"),
        detail: result.warning,
      });
    } else {
      get().pushToast({
        tone: "success",
        title: translate("toast.vnUpdated", { title: result.vn.title }),
      });
    }
    return result.vn;
  },

  linkVnExecutable: async (id, exePath) => {
    try {
      const updated = await api.linkVnExecutable(id, exePath);
      set((s) => ({
        vns: s.vns.map((v) => (v.id === id ? updated : v)),
      }));
      get().pushToast({
        tone: "success",
        title: translate("toast.exeLinked", { title: updated.title }),
      });
      return updated;
    } catch (err) {
      const e = toAppError(err);
      get().pushToast({
        tone: "error",
        title: translate("toast.exeLinkError"),
        detail: e.message,
      });
      throw e;
    }
  },

  loadSyncStatus: async () => {
    try {
      const status = await syncApi.getStatus();
      set({ syncStatus: status });
      return status;
    } catch {
      return null;
    }
  },

  syncNow: async () => {
    set({ syncing: true });
    try {
      const outcome = await syncApi.syncNow();
      await Promise.all([get().loadLibrary(), get().loadSyncStatus()]);
      const freshSettings = await api.getSettings().catch(() => null);
      if (freshSettings) {
        useI18nStore.getState().setLanguage(freshSettings.uiLanguage);
        set({ settings: freshSettings });
      }
      set({ syncing: false });
      get().pushToast({
        tone: "success",
        title: outcome.pushed
          ? translate("toast.syncSuccess", { rev: outcome.revision })
          : translate("toast.syncUpToDate", { rev: outcome.revision }),
        detail: translate("toast.syncDetail", {
          vns: outcome.stats.vnsTotal,
          sessions: outcome.stats.sessionsTotal,
          words: outcome.stats.knownWordsTotal,
        }),
      });
      return outcome;
    } catch (err) {
      const e = toAppError(err);
      set({ syncing: false });
      get().pushToast({
        tone: "error",
        title: translate("toast.syncFailed"),
        detail: e.message,
      });
      return null;
    }
  },

  deleteVn: async (id) => {
    const target = get().vns.find((v) => v.id === id);
    try {
      await api.deleteVn(id);
      set((s) => ({ vns: s.vns.filter((v) => v.id !== id) }));
      get().pushToast({
        tone: "info",
        title: target
          ? translate("toast.vnDeleted", { title: target.title })
          : translate("toast.vnDeletedGeneric"),
      });
    } catch (err) {
      const e = toAppError(err);
      get().pushToast({
        tone: "error",
        title: translate("toast.vnDeleteError"),
        detail: e.message,
      });
      throw e;
    }
  },

  launchVn: async (id) => {
    if (get().launching[id]) return;
    set(s => ({launching: {...s.launching, [id]: true}}));
    try {
      const game = await api.launchVn(id);
      set((s) => ({ running: { ...s.running, [id]: game } }));
    } catch (err) {
      const e = toAppError(err);
      get().pushToast({
        tone: "error",
        title: translate("toast.launchError"),
        detail: engineMessage(e.message),
      });
    } finally {
      set(s => ({launching: {...s.launching, [id]: false}}));
    }
  },

  openReaderWindow: async () => {
    try {
      await api.openReaderWindow();
    } catch (err) {
      const e = toAppError(err);
      get().pushToast({
        tone: "error",
        title: translate("toast.openReaderError"),
        detail: e.message,
      });
    }
  },

  refreshVn: async (id) => {
    set((s) => ({ refreshingIds: { ...s.refreshingIds, [id]: true } }));
    try {
      const updated = await api.refreshVnMetadata(id);
      set((s) => {
        const next = { ...s.refreshingIds };
        delete next[id];
        return {
          refreshingIds: next,
          vns: s.vns.map((v) => (v.id === id ? updated : v)),
        };
      });
      await get().loadLibrary();
      get().pushToast({
        tone: "success",
        title: translate("toast.vnRefreshed", { title: updated.title }),
      });
    } catch (err) {
      const e = toAppError(err);
      set((s) => {
        const next = { ...s.refreshingIds };
        delete next[id];
        return { refreshingIds: next };
      });
      get().pushToast({
        tone: "error",
        title: translate("toast.jitenRefreshError"),
        detail: e.message,
      });
    }
  },

  refreshLibrary: async () => {
    set({
      libraryRefresh: { current: 0, total: 0, vnId: null, title: null, error: null, done: false },
    });
    try {
      const summary = await api.refreshLibraryMetadata();
      await get().loadLibrary();
      set({ libraryRefresh: null });
      if (summary.total === 0) {
        get().pushToast({
          tone: "info",
          title: translate("toast.noJitenLinkedTitle"),
          detail: translate("toast.noJitenLinkedDetail"),
        });
      } else if (summary.aborted) {
        get().pushToast({
          tone: "warning",
          title: translate("toast.syncAborted", {
            updated: summary.updated,
            total: summary.total,
          }),
          detail: summary.aborted,
        });
      } else if (summary.failed.length > 0) {
        get().pushToast({
          tone: "warning",
          title: translate("toast.syncPartialTitle", {
            updated: summary.updated,
            total: summary.total,
          }),
          detail: translate("toast.syncPartialDetail", { failed: summary.failed.length }),
        });
      } else {
        get().pushToast({
          tone: "success",
          title: translate("toast.syncDone", { updated: summary.updated }),
        });
      }
      return summary;
    } catch (err) {
      const e = toAppError(err);
      set({ libraryRefresh: null });
      get().pushToast({
        tone: "error",
        title: translate("toast.syncError"),
        detail: e.message,
      });
      return null;
    }
  },

  saveSettings: async (settings) => {
    try {
      const saved = await api.updateSettings(settings);
      useI18nStore.getState().setLanguage(saved.uiLanguage);
      set({ settings: saved });
      get().pushToast({ tone: "success", title: translate("toast.settingsSaved") });
    } catch (err) {
      const e = toAppError(err);
      get().pushToast({
        tone: "error",
        title: translate("toast.settingsSaveError"),
        detail: e.message,
      });
      throw e;
    }
  },

  saveJitenKey: async (key) => {
    const status = await api.setJitenKey(key);
    set({ keyStatus: status });
    if (status.valid === true) {
      get().pushToast({ tone: "success", title: translate("toast.keySavedValid") });
    } else {
      get().pushToast({
        tone: "warning",
        title: translate("toast.keySavedUnverified"),
        detail: status.message ?? translate("toast.keySavedUnverifiedDetail"),
      });
    }
    return status;
  },

  testJitenKey: async () => {
    const status = await api.testJitenKey();
    set({ keyStatus: status });
    if (!status.configured) {
      get().pushToast({ tone: "info", title: translate("toast.keyMissing") });
    } else if (status.valid === true) {
      get().pushToast({ tone: "success", title: translate("toast.keyValid") });
    } else if (status.valid === false) {
      get().pushToast({
        tone: "error",
        title: translate("toast.keyInvalid"),
        detail: status.message ?? undefined,
      });
    } else {
      get().pushToast({
        tone: "warning",
        title: translate("toast.keyCheckWarning"),
        detail: status.message ?? undefined,
      });
    }
    return status;
  },

  deleteJitenKey: async () => {
    const status = await api.deleteJitenKey();
    set({ keyStatus: status });
    get().pushToast({ tone: "info", title: translate("toast.keyDeleted") });
  },

  handleSettingsUpdated: (settings) => {
    useI18nStore.getState().setLanguage(settings.uiLanguage);
    set({ settings });
  },

  handleSyncStatusUpdated: (syncStatus) => {
    set({ syncStatus });
    void get().loadLibrary();
  },

  handleSessionEvent: (event) => {
    if (event.status === "started") {
      set((s) => ({
        running: {
          ...s.running,
          [event.vnId]: {
            vnId: event.vnId,
            sessionId: event.sessionId,
            pid: s.running[event.vnId]?.pid ?? null,
            startedAt: event.startedAt,
          },
        },
        vns: s.vns.map((v) => (v.id === event.vnId ? { ...v, lastPlayedAt: event.startedAt } : v)),
      }));
    } else {
      set((s) => {
        const next = { ...s.running };
        delete next[event.vnId];
        return { running: next };
      });
      void get().loadLibrary();
    }
  },

  handleRefreshProgress: (progress) => {
    set({ libraryRefresh: progress.done ? null : progress });
  },
}));
