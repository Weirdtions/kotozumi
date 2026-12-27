import { useCallback, useEffect, useState } from "react";
import { BookOpenCheck, Clock, Flame, Gauge, PanelRightOpen, RefreshCw } from "lucide-react";

import { formatCompactNumber, formatInt } from "../../lib/format";
import { api, events, toAppError } from "../../lib/tauri";
import { useLibraryStore } from "../../store/useLibraryStore";
import type { StatsOverview } from "../../types/models";
import { ActivityHeatmap } from "./ActivityHeatmap";
import { TrendChart } from "./TrendChart";
import { VnProgressList } from "./VnProgressList";

export function StatsView() {
  const openReaderWindow = useLibraryStore((s) => s.openReaderWindow);
  const pushToast = useLibraryStore((s) => s.pushToast);

  const [stats, setStats] = useState<StatsOverview | null>(null);
  const [loading, setLoading] = useState(true);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const overview = await api.getStatsOverview();
      setStats(overview);
    } catch (err) {
      pushToast({
        tone: "error",
        title: "No se pudieron cargar las estadísticas",
        detail: toAppError(err).message,
      });
    } finally {
      setLoading(false);
    }
  }, [pushToast]);

  useEffect(() => {
    void load();

    let active = true;
    let unlistenSession: (() => void) | null = null;
    void events.onSessionUpdated((ev) => {
      if (ev.status === "ended" && active) {
        void load();
      }
    }).then((fn) => {
      if (active) {
        unlistenSession = fn;
      } else {
        fn();
      }
    });

    return () => {
      active = false;
      unlistenSession?.();
    };
  }, [load]);

  const summary = stats?.summary;
  const totalHours = summary ? summary.totalActiveSeconds / 3600 : 0;

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <header className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-b border-white/[0.06] bg-ink-900/70 px-6 py-4 backdrop-blur-md">
        <div>
          <div className="flex items-baseline gap-2">
            <h1 className="text-lg font-semibold tracking-tight text-washi-100">Estadísticas</h1>
            <span className="text-xs text-washi-500">統計</span>
          </div>
          <p className="mt-0.5 text-xs text-washi-500">
            Telemetría de lectura libre de tiempo AFK, velocidad real (CPH) y rachas diarias.
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={loading}
            onClick={() => void load()}
            className="flex items-center gap-1.5 rounded-xl border border-white/[0.08] bg-ink-850 px-3 py-2 text-xs font-medium text-washi-300 transition-colors hover:border-white/15 hover:text-washi-100 disabled:opacity-50"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin text-amber-soft" : ""}`} />
            <span>Actualizar</span>
          </button>

          <button
            type="button"
            onClick={() => void openReaderWindow()}
            className="flex items-center gap-1.5 rounded-xl bg-amber-accent px-3.5 py-2 text-xs font-semibold text-ink-950 transition-colors hover:bg-amber-soft"
          >
            <PanelRightOpen className="h-3.5 w-3.5" />
            <span>Abrir Reader</span>
          </button>
        </div>
      </header>

      <main className="flex-1 overflow-y-auto px-6 py-6">
        <div className="mx-auto max-w-5xl space-y-5 pb-8">
          {/* Top KPI Cards */}
          <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2 lg:grid-cols-4">
            <div className="rounded-2xl border border-white/[0.07] bg-ink-850/90 p-4">
              <div className="flex items-center justify-between text-xs text-washi-500">
                <span>Caracteres totales</span>
                <BookOpenCheck className="h-4 w-4 text-amber-soft" />
              </div>
              <p className="mt-2 font-mono text-2xl font-semibold tracking-tight tabular-nums text-washi-100">
                {summary ? formatInt(summary.totalChars) : "—"}
              </p>
              <p className="mt-1 text-[11px] text-washi-500">
                {summary ? `${formatInt(summary.totalLines)} líneas leídas` : "Cargando…"}
              </p>
            </div>

            <div className="rounded-2xl border border-white/[0.07] bg-ink-850/90 p-4">
              <div className="flex items-center justify-between text-xs text-washi-500">
                <span>Horas activas</span>
                <Clock className="h-4 w-4 text-sky-400" />
              </div>
              <p className="mt-2 font-mono text-2xl font-semibold tracking-tight tabular-nums text-washi-100">
                {summary ? `${totalHours.toFixed(1)} h` : "—"}
              </p>
              <p className="mt-1 text-[11px] text-washi-500">
                {summary ? `${summary.activeDays} días con lectura` : "Cargando…"}
              </p>
            </div>

            <div className="rounded-2xl border border-white/[0.07] bg-ink-850/90 p-4">
              <div className="flex items-center justify-between text-xs text-washi-500">
                <span>Velocidad media</span>
                <Gauge className="h-4 w-4 text-teal-400" />
              </div>
              <p className="mt-2 font-mono text-2xl font-semibold tracking-tight tabular-nums text-washi-100">
                {summary && summary.averageCph > 0
                  ? `${formatCompactNumber(summary.averageCph)}/h`
                  : "—"}
              </p>
              <p className="mt-1 text-[11px] text-washi-500">
                {summary && summary.averageCph > 0
                  ? `${formatInt(summary.averageCph / 60)} car/min ponderado`
                  : "Sin datos de velocidad aún"}
              </p>
            </div>

            <div className="rounded-2xl border border-white/[0.07] bg-ink-850/90 p-4">
              <div className="flex items-center justify-between text-xs text-washi-500">
                <span>Racha actual</span>
                <Flame
                  className={`h-4 w-4 ${
                    summary && summary.currentStreakDays > 0 ? "text-orange-400" : "text-washi-500"
                  }`}
                />
              </div>
              <p className="mt-2 font-mono text-2xl font-semibold tracking-tight tabular-nums text-washi-100">
                {summary
                  ? `${summary.currentStreakDays} ${summary.currentStreakDays === 1 ? "día" : "días"}`
                  : "—"}
              </p>
              <p className="mt-1 text-[11px] text-washi-500">
                {summary
                  ? `Racha máxima: ${summary.longestStreakDays} ${
                      summary.longestStreakDays === 1 ? "día" : "días"
                    }`
                  : "Cargando…"}
              </p>
            </div>
          </div>

          {/* 365-day streak heatmap */}
          <ActivityHeatmap daily={stats?.daily ?? []} />

          {/* 30-day trend chart */}
          <TrendChart daily={stats?.daily ?? []} />

          {/* Per-VN reading progress */}
          <VnProgressList items={stats?.vnProgress ?? []} />
        </div>
      </main>
    </div>
  );
}
