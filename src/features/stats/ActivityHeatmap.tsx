import { useMemo, useState } from "react";

import { useI18n } from "../../i18n";
import { formatInt, formatPlaytime } from "../../lib/format";
import type { DailyActivity } from "../../types/models";

interface ActivityHeatmapProps {
  daily: DailyActivity[];
}

interface HeatmapCell {
  date: string;
  label: string;
  charsRead: number;
  activeSeconds: number;
  cph: number;
  level: 0 | 1 | 2 | 3 | 4;
  weekIndex: number;
  dayOfWeek: number;
  inRange: boolean;
}

const CELL_SIZE = 12;
const CELL_GAP = 3;
const STEP = CELL_SIZE + CELL_GAP;
const LEFT_LABEL_W = 28;
const TOP_LABEL_H = 18;

const LEVEL_COLORS: Record<0 | 1 | 2 | 3 | 4, string> = {
  0: "#1c1c24",
  1: "#5c3410",
  2: "#9a5011",
  3: "#d97706",
  4: "#fbbf24",
};

function toLocalYmd(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

function intensityLevel(chars: number, maxChars: number): 0 | 1 | 2 | 3 | 4 {
  if (chars <= 0) return 0;
  const baseline = Math.max(maxChars, 4000);
  const ratio = chars / baseline;
  if (ratio <= 0.25) return 1;
  if (ratio <= 0.5) return 2;
  if (ratio <= 0.78) return 3;
  return 4;
}

export function ActivityHeatmap({ daily }: ActivityHeatmapProps) {
  const { locale, t } = useI18n();
  const [hovered, setHovered] = useState<HeatmapCell | null>(null);

  const { cells, weekCount, monthLabels } = useMemo(() => {
    const byDate = new Map<string, DailyActivity>();
    let maxChars = 0;
    for (const d of daily) {
      byDate.set(d.date, d);
      if (d.charsRead > maxChars) maxChars = d.charsRead;
    }

    const monthFormatter = new Intl.DateTimeFormat(locale, { month: "short" });
    const longFormatter = new Intl.DateTimeFormat(locale, {
      weekday: "short",
      day: "numeric",
      month: "short",
      year: "numeric",
    });

    const today = new Date();
    today.setHours(0, 0, 0, 0);

    const start = new Date(today);
    start.setDate(start.getDate() - 364);

    // Align grid start to Sunday (day 0) on or before `start`.
    const gridStart = new Date(start);
    gridStart.setDate(gridStart.getDate() - gridStart.getDay());

    const gridCells: HeatmapCell[] = [];
    const months: Array<{ label: string; weekIndex: number }> = [];
    let lastMonth = -1;

    const cursor = new Date(gridStart);
    let idx = 0;
    while (cursor <= today) {
      const weekIndex = Math.floor(idx / 7);
      const dayOfWeek = cursor.getDay();
      const inRange = cursor >= start && cursor <= today;
      const ymd = toLocalYmd(cursor);
      const entry = inRange ? byDate.get(ymd) : undefined;
      const charsRead = entry?.charsRead ?? 0;

      if (inRange && dayOfWeek === 0 && cursor.getMonth() !== lastMonth) {
        lastMonth = cursor.getMonth();
        months.push({ label: monthFormatter.format(cursor), weekIndex });
      }

      gridCells.push({
        date: ymd,
        label: longFormatter.format(cursor),
        charsRead,
        activeSeconds: entry?.activeSeconds ?? 0,
        cph: entry?.cph ?? 0,
        level: inRange ? intensityLevel(charsRead, maxChars) : 0,
        weekIndex,
        dayOfWeek,
        inRange,
      });

      cursor.setDate(cursor.getDate() + 1);
      idx += 1;
    }

    const totalWeeks = Math.ceil(idx / 7);
    return { cells: gridCells, weekCount: totalWeeks, monthLabels: months };
  }, [daily, locale]);

  const svgWidth = LEFT_LABEL_W + weekCount * STEP + 4;
  const svgHeight = TOP_LABEL_H + 7 * STEP + 4;

  return (
    <section className="rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="text-sm font-semibold text-washi-100">{t("stats.heatmapTitle")}</h2>
          <p className="mt-0.5 text-xs text-washi-500">{t("stats.heatmapSubtitle")}</p>
        </div>

        {/* Hover detail or legend */}
        <div className="min-h-[24px] text-xs">
          {hovered ? (
            <div className="flex flex-wrap items-center gap-2 rounded-lg border border-white/10 bg-ink-900 px-2.5 py-1 text-[11px]">
              <span className="font-medium capitalize text-washi-100">{hovered.label}</span>
              <span className="text-washi-500">·</span>
              <span className="font-mono text-amber-soft">
                {formatInt(hovered.charsRead)} {t("format.charsShort")}
              </span>
              <span className="text-washi-500">·</span>
              <span className="font-mono text-washi-300">
                {hovered.activeSeconds > 0
                  ? formatPlaytime(hovered.activeSeconds)
                  : t("hud.zeroMin")}
              </span>
              {hovered.cph > 0 && (
                <>
                  <span className="text-washi-500">·</span>
                  <span className="font-mono text-teal-300">
                    {formatInt(hovered.cph)} {t("stats.trendCharsPerHour")}
                  </span>
                </>
              )}
            </div>
          ) : (
            <div className="flex items-center gap-1.5 text-[11px] text-washi-500">
              <span>{t("stats.less")}</span>
              {([0, 1, 2, 3, 4] as const).map((lvl) => (
                <span
                  key={lvl}
                  className="inline-block h-2.5 w-2.5 rounded-[3px] border border-white/[0.05]"
                  style={{ backgroundColor: LEVEL_COLORS[lvl] }}
                />
              ))}
              <span>{t("stats.more")}</span>
            </div>
          )}
        </div>
      </div>

      <div className="mt-4 overflow-x-auto pb-1">
        <svg
          width={svgWidth}
          height={svgHeight}
          viewBox={`0 0 ${svgWidth} ${svgHeight}`}
          className="block"
          onMouseLeave={() => setHovered(null)}
        >
          {/* Month labels */}
          {monthLabels.map((m) => (
            <text
              key={`${m.label}-${m.weekIndex}`}
              x={LEFT_LABEL_W + m.weekIndex * STEP}
              y={11}
              fill="#8a867c"
              fontSize={10}
            >
              {m.label}
            </text>
          ))}

          {/* Day-of-week labels (Mon, Wed, Fri) */}
          {[
            { row: 1, label: t("stats.weekdayMon") },
            { row: 3, label: t("stats.weekdayWed") },
            { row: 5, label: t("stats.weekdayFri") },
          ].map((d) => (
            <text
              key={d.row}
              x={8}
              y={TOP_LABEL_H + d.row * STEP + CELL_SIZE - 2}
              fill="#8a867c"
              fontSize={10}
            >
              {d.label}
            </text>
          ))}

          {/* Day squares */}
          {cells.map((cell) => {
            if (!cell.inRange) return null;
            const isHovered = hovered?.date === cell.date;
            return (
              <rect
                key={cell.date}
                x={LEFT_LABEL_W + cell.weekIndex * STEP}
                y={TOP_LABEL_H + cell.dayOfWeek * STEP}
                width={CELL_SIZE}
                height={CELL_SIZE}
                rx={2.5}
                fill={LEVEL_COLORS[cell.level]}
                stroke={isHovered ? "#f3f1eb" : "rgba(255,255,255,0.04)"}
                strokeWidth={isHovered ? 1.4 : 0.75}
                className="cursor-pointer transition-colors"
                onMouseEnter={() => setHovered(cell)}
              />
            );
          })}
        </svg>
      </div>
    </section>
  );
}
