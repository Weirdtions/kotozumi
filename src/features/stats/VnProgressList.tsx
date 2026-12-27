import { BookOpen, Clock, Gauge, Hourglass } from "lucide-react";

import { CoverArtwork } from "../../components/CoverArtwork";
import { useI18n } from "../../i18n";
import {
  formatCharCount,
  formatCompactNumber,
  formatHours,
  formatInt,
  formatPlaytime,
} from "../../lib/format";
import type { VnProgress } from "../../types/models";

interface VnProgressListProps {
  items: VnProgress[];
}

export function VnProgressList({ items }: VnProgressListProps) {
  const { t } = useI18n();

  return (
    <section className="rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5">
      <div className="flex items-center justify-between gap-2">
        <div>
          <h2 className="text-sm font-semibold text-washi-100">{t("stats.progressTitle")}</h2>
          <p className="mt-0.5 text-xs text-washi-500">{t("stats.progressSubtitle")}</p>
        </div>
        <span className="rounded-md bg-white/[0.06] px-2 py-0.5 font-mono text-[11px] text-washi-300">
          {items.length}
        </span>
      </div>

      {items.length === 0 ? (
        <div className="mt-5 flex flex-col items-center justify-center rounded-xl border border-dashed border-white/10 py-10 text-center">
          <BookOpen className="h-6 w-6 text-washi-500" />
          <p className="mt-2.5 text-sm font-medium text-washi-300">
            {t("stats.progressEmptyTitle")}
          </p>
          <p className="mt-1 max-w-sm text-xs text-washi-500">{t("stats.progressEmptyDesc")}</p>
        </div>
      ) : (
        <div className="mt-4 divide-y divide-white/[0.05]">
          {items.map((item) => {
            const pct = item.progressPct ?? 0;
            const jitenCharsLabel = formatCharCount(item.totalCharsJiten);
            const completed = item.progressPct !== null && item.progressPct >= 100;

            return (
              <div
                key={item.vnId}
                className="flex flex-wrap items-center gap-4 py-3.5 first:pt-1 last:pb-0"
              >
                {/* Cover thumbnail */}
                <div className="h-14 w-10 shrink-0 overflow-hidden rounded-lg border border-white/10 bg-ink-900">
                  <CoverArtwork
                    compact
                    title={item.title}
                    originalTitle={item.originalTitle}
                    localPath={item.coverLocalPath}
                    remoteUrl={item.coverRemoteUrl}
                    cacheKey={item.lastJitenSyncAt}
                  />
                </div>

                {/* Title + progress bar */}
                <div className="min-w-[200px] flex-1">
                  <div className="flex items-baseline justify-between gap-2">
                    <h3 className="truncate text-sm font-semibold text-washi-100" title={item.title}>
                      {item.title}
                    </h3>
                    <span className="shrink-0 font-mono text-xs tabular-nums text-washi-300">
                      {item.progressPct !== null ? `${pct.toFixed(1)}%` : t("stats.noJitenTotal")}
                    </span>
                  </div>

                  <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-white/[0.07]">
                    <div
                      className={`h-full rounded-full transition-all duration-300 ${
                        completed ? "bg-emerald-400" : "bg-amber-soft"
                      }`}
                      style={{ width: `${Math.min(100, Math.max(0, pct))}%` }}
                    />
                  </div>

                  <div className="mt-1 flex items-center justify-between text-[11px] text-washi-500">
                    <span className="font-mono tabular-nums">
                      {t("stats.charsRead", { count: formatInt(item.charsRead) })}
                      {jitenCharsLabel ? ` / ${jitenCharsLabel}` : ""}
                    </span>
                    <span className="font-mono tabular-nums">
                      {t("stats.linesCount", { count: formatInt(item.linesRead) })}
                    </span>
                  </div>
                </div>

                {/* Speed / Active time / ETA */}
                <div className="flex shrink-0 items-center gap-4 text-xs">
                  <div className="w-20 text-right">
                    <div className="flex items-center justify-end gap-1 text-[10px] text-washi-500">
                      <Gauge className="h-3 w-3 text-teal-400/80" />
                      <span>{t("stats.colCph")}</span>
                    </div>
                    <p className="mt-0.5 font-mono font-medium tabular-nums text-washi-100">
                      {item.averageCph > 0 ? formatCompactNumber(item.averageCph) : "—"}
                    </p>
                  </div>

                  <div className="w-20 text-right">
                    <div className="flex items-center justify-end gap-1 text-[10px] text-washi-500">
                      <Clock className="h-3 w-3" />
                      <span>{t("stats.colActive")}</span>
                    </div>
                    <p className="mt-0.5 font-mono font-medium tabular-nums text-washi-300">
                      {item.activeSeconds > 0
                        ? formatPlaytime(item.activeSeconds)
                        : t("hud.zeroMin")}
                    </p>
                  </div>

                  <div className="w-20 text-right">
                    <div className="flex items-center justify-end gap-1 text-[10px] text-washi-500">
                      <Hourglass className="h-3 w-3 text-amber-soft/80" />
                      <span>{t("stats.colRemaining")}</span>
                    </div>
                    <p
                      className={`mt-0.5 font-mono font-medium tabular-nums ${
                        completed ? "text-emerald-300" : "text-amber-soft"
                      }`}
                    >
                      {completed ? t("stats.completed") : formatHours(item.estimatedRemainingHours)}
                    </p>
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
