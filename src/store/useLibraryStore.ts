import { create } from "zustand";

import { api, toAppError } from "../lib/tauri";
import type {
  AppInfo,
  AppSettings,
  JitenKeyStatus,
  PlatformInfo,
  RefreshProgress,
  RefreshSummary,
  RunningGame,
  SessionEvent,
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
  texthookWsUrl: "ws://127.0.0.1:2333",
  texthookDedupMs: 200,
  afkTimeoutSecs: 60,
  autoOpenReader: true,
  readerFontSize: 20,
  readerLineHeight: 1.7,
  readerFontFamily: "sans",
  readerAlwaysOnTop: false,
};

let nextToastId = 1;

interface LibraryState {
  vns: Vn[];
  filter: VnFilter;
  running: Record<number, RunningGame>;
  platform: PlatformInfo | null;
  appInfo: AppInfo | null;
  settings: AppSettings;
  keyStatus: JitenKeyStatus | null;

  bootstrapping: boolean;
  loadingLibrary: boolean;
  refreshingIds: Record<number, boolean>;
  libraryRefresh: RefreshProgress | null;
  toasts: Toast[];

  bootstrap: () => Promise<void>;
  loadLibrary: (override?: VnFilter) => Promise<void>;
  setFilter: (patch: Partial<VnFilter>) => void;
  resetFilters: () => void;

  createVn: (input: VnInput) => Promise<Vn>;
  updateVn: (id: number, input: VnInput) => Promise<Vn>;
  deleteVn: (id: number) => Promise<void>;
  launchVn: (id: number) => Promise<void>;
  openReaderWindow: () => Promise<void>;
  refreshVn: (id: number) => Promise<void>;
  refreshLibrary: () => Promise<RefreshSummary | null>;

  saveSettings: (settings: AppSettings) => Promise<void>;
  saveJitenKey: (key: string) => Promise<JitenKeyStatus>;
  testJitenKey: () => Promise<JitenKeyStatus>;
  deleteJitenKey: () => Promise<void>;

  handleSessionEvent: (event: SessionEvent) => void;
  handleRefreshProgress: (progress: RefreshProgress) => void;
  pushToast: (toast: Omit<Toast, "id">) => void;
  dismissToast: (id: number) => void;
}

export const useLibraryStore = create<LibraryState>((set, get) => ({
  vns: [],
  filter: { ...DEFAULT_FILTER },
  running: {},
  platform: null,
  appInfo: null,
  settings: { ...EMPTY_SETTINGS },
  keyStatus: null,

  bootstrapping: true,
  loadingLibrary: false,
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
      const [platform, appInfo, settings, keyStatus, runningList, vns] = await Promise.all([
        api.getPlatformInfo(),
        api.getAppInfo(),
        api.getSettings(),
        api.jitenKeyStatus().catch(() => ({
          configured: false,
          masked: null,
          valid: null,
          message: "No se pudo consultar el llavero del sistema",
        })),
        api.getRunningVns(),
        api.listVns(get().filter),
      ]);

      const running: Record<number, RunningGame> = {};
      for (const item of runningList) {
        running[item.vnId] = item;
      }

      set({
        platform,
        appInfo,
        settings,
        keyStatus,
        running,
        vns,
        bootstrapping: false,
      });
    } catch (err) {
      const e = toAppError(err);
      set({ bootstrapping: false });
      get().pushToast({ tone: "error", title: "Error al iniciar Kotozumi", detail: e.message });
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
      get().pushToast({ tone: "error", title: "No se pudo cargar la biblioteca", detail: e.message });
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
      get().pushToast({ tone: "warning", title: "VN agregada con aviso", detail: result.warning });
    } else {
      get().pushToast({ tone: "success", title: `«${result.vn.title}» agregada a tu biblioteca` });
    }
    return result.vn;
  },

  updateVn: async (id, input) => {
    const result = await api.updateVn(id, input);
    await get().loadLibrary();
    if (result.warning) {
      get().pushToast({ tone: "warning", title: "Cambios guardados con aviso", detail: result.warning });
    } else {
      get().pushToast({ tone: "success", title: `«${result.vn.title}» actualizada` });
    }
    return result.vn;
  },

  deleteVn: async (id) => {
    const target = get().vns.find((v) => v.id === id);
    try {
      await api.deleteVn(id);
      set((s) => ({ vns: s.vns.filter((v) => v.id !== id) }));
      get().pushToast({
        tone: "info",
        title: target ? `«${target.title}» eliminada` : "VN eliminada",
      });
    } catch (err) {
      const e = toAppError(err);
      get().pushToast({ tone: "error", title: "No se pudo eliminar", detail: e.message });
      throw e;
    }
  },

  launchVn: async (id) => {
    try {
      const game = await api.launchVn(id);
      set((s) => ({ running: { ...s.running, [id]: game } }));
    } catch (err) {
      const e = toAppError(err);
      get().pushToast({ tone: "error", title: "Error al iniciar la VN", detail: e.message });
    }
  },

  openReaderWindow: async () => {
    try {
      await api.openReaderWindow();
    } catch (err) {
      const e = toAppError(err);
      get().pushToast({ tone: "error", title: "No se pudo abrir Kotozumi Reader", detail: e.message });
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
      get().pushToast({ tone: "success", title: `Metadatos de «${updated.title}» actualizados` });
    } catch (err) {
      const e = toAppError(err);
      set((s) => {
        const next = { ...s.refreshingIds };
        delete next[id];
        return { refreshingIds: next };
      });
      get().pushToast({ tone: "error", title: "Error al refrescar Jiten", detail: e.message });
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
          title: "Sin VNs vinculadas a Jiten",
          detail: "Vincula alguna VN a Jiten para sincronizar cobertura y dificultad.",
        });
      } else if (summary.aborted) {
        get().pushToast({
          tone: "warning",
          title: `Sincronización detenida (${summary.updated}/${summary.total})`,
          detail: summary.aborted,
        });
      } else if (summary.failed.length > 0) {
        get().pushToast({
          tone: "warning",
          title: `Actualizadas ${summary.updated} de ${summary.total} VNs`,
          detail: `${summary.failed.length} fallaron al consultar Jiten.`,
        });
      } else {
        get().pushToast({
          tone: "success",
          title: `Biblioteca sincronizada (${summary.updated} VNs)`,
        });
      }
      return summary;
    } catch (err) {
      const e = toAppError(err);
      set({ libraryRefresh: null });
      get().pushToast({ tone: "error", title: "Error al refrescar biblioteca", detail: e.message });
      return null;
    }
  },

  saveSettings: async (settings) => {
    try {
      const saved = await api.updateSettings(settings);
      set({ settings: saved });
      get().pushToast({ tone: "success", title: "Ajustes guardados" });
    } catch (err) {
      const e = toAppError(err);
      get().pushToast({ tone: "error", title: "No se pudieron guardar los ajustes", detail: e.message });
      throw e;
    }
  },

  saveJitenKey: async (key) => {
    const status = await api.setJitenKey(key);
    set({ keyStatus: status });
    if (status.valid === true) {
      get().pushToast({ tone: "success", title: "API Key de Jiten guardada y verificada" });
    } else {
      get().pushToast({
        tone: "warning",
        title: "API Key guardada en el llavero",
        detail: status.message ?? "No se pudo verificar con Jiten ahora mismo.",
      });
    }
    return status;
  },

  testJitenKey: async () => {
    const status = await api.testJitenKey();
    set({ keyStatus: status });
    if (!status.configured) {
      get().pushToast({ tone: "info", title: "No hay API Key configurada" });
    } else if (status.valid === true) {
      get().pushToast({ tone: "success", title: "Conexión con Jiten correcta" });
    } else if (status.valid === false) {
      get().pushToast({
        tone: "error",
        title: "API Key rechazada por Jiten",
        detail: status.message ?? undefined,
      });
    } else {
      get().pushToast({
        tone: "warning",
        title: "No se pudo verificar la clave",
        detail: status.message ?? undefined,
      });
    }
    return status;
  },

  deleteJitenKey: async () => {
    const status = await api.deleteJitenKey();
    set({ keyStatus: status });
    get().pushToast({ tone: "info", title: "API Key eliminada del llavero" });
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
