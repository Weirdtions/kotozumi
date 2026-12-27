import { useMemo, useState } from "react";

import { useI18n } from "../../i18n";
import { formatCompactNumber, formatInt, formatPlaytime } from "../../lib/format";
import type { DailyActivity } from "../../types/models";

interface TrendChartProps {
  daily: DailyActivity[];
}

type TrendMetric = "chars" | "cph";

interface DayPoint {
  date: string;
  shortLabel: string;
  fullLabel: string;
  charsRead: number;
  activeSeconds: number;
  cph: number;
}

const CHART_W = 760;
const CHART_H = 190;
const PAD_LEFT = 46;
const PAD_RIGHT = 12;
const PAD_TOP = 14;
const PAD_BOTTOM = 26;

function toLocalYmd(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export function TrendChart({ daily }: TrendChartProps) {
  const { locale, t } = useI18n();
  const [metric, setMetric] = useState<TrendMetric>("chars");
  const [hovered, setHovered] = useState<DayPoint | null>(null);

  const points = useMemo<DayPoint[]>(() => {
    const byDate = new Map<string, DailyActivity>();
    for (const d of daily) byDate.set(d.date, d);

    const labelFormatter = new Intl.DateTimeFormat(locale, { day: "numeric", month: "short" });
    const today = new Date();
    today.setHours(0, 0, 0, 0);

    const out: DayPoint[] = [];
    for (let i = 29; i >= 0; i--) {
      const d = new Date(today);
      d.setDate(d.getDate() - i);
      const ymd = toLocalYmd(d);
      const row = byDate.get(ymd);
      out.push({
        date: ymd,
        shortLabel: `${d.getMonth() + 1}/${d.getDate()}`,
        fullLabel: labelFormatter.format(d),
        charsRead: row?.charsRead ?? 0,
        activeSeconds: row?.activeSeconds ?? 0,
        cph: row?.cph ?? 0,
      });
    }
    return out;
  }, [daily, locale]);

  const values = points.map((p) => (metric === "chars" ? p.charsRead : p.cph));
  const rawMax = Math.max(...values, 0);
  const maxVal = rawMax > 0 ? rawMax * 1.12 : 100;

  const nonZeroValues = values.filter((v) => v > 0);
  const avgVal =
    nonZeroValues.length > 0
      ? nonZeroValues.reduce((acc, v) => acc + v, 0) / nonZeroValues.length
      : 0;

  const plotW = CHART_W - PAD_LEFT - PAD_RIGHT;
  const plotH = CHART_H - PAD_TOP - PAD_BOTTOM;
  const slotW = plotW / points.length;
  const barW = Math.max(6, slotW - 5);

  const yFor = (val: number) => PAD_TOP + plotH - (val / maxVal) * plotH;
  const ticks = [0, 0.5, 1].map((ratio) => ({
    value: maxVal * ratio,
    y: PAD_TOP + plotH * (1 - ratio),
  }));

  return (
    <section className="rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-sm font-semibold text-washi-100">{t("stats.trendTitle")}</h2>
          <p className="mt-0.5 text-xs text-washi-500">
            {hovered ? (
              <span className="text-washi-300">
                <strong className="font-medium text-washi-100">{hovered.fullLabel}</strong> ·{" "}
                <span className="font-mono text-amber-soft">
                  {formatInt(hovered.charsRead)} {t("format.charsShort")}
                </span>{" "}
                ·{" "}
                <span className="font-mono text-teal-300">
                  {hovered.cph > 0
                    ? `${formatInt(hovered.cph)} ${t("stats.trendCharsPerHour")}`
                    : "—"}
                </span>{" "}
                · <span className="font-mono">{formatPlaytime(hovered.activeSeconds)}</span>
              </span>
            ) : avgVal > 0 ? (
              <span>
                {t("stats.trendAvgActive")}{" "}
                <span className="font-mono text-washi-300">
                  {formatInt(avgVal)}{" "}
                  {metric === "chars" ? t("stats.trendCharsPerDay") : t("stats.trendCharsPerHour")}
                </span>
              </span>
            ) : (
              t("stats.trendEmpty")
            )}
          </p>
        </div>

        {/* Metric toggle */}
        <div className="inline-flex rounded-xl border border-white/10 bg-ink-900 p-0.5 text-xs">
          <button
            type="button"
            onClick={() => setMetric("chars")}
            className={`rounded-lg px-3 py-1 font-medium transition-colors ${
              metric === "chars"
                ? "bg-amber-accent text-ink-950"
                : "text-washi-300 hover:text-washi-100"
            }`}
          >
            {t("stats.metricChars")}
          </button>
          <button
            type="button"
            onClick={() => setMetric("cph")}
            className={`rounded-lg px-3 py-1 font-medium transition-colors ${
              metric === "cph"
                ? "bg-teal-500 text-ink-950"
                : "text-washi-300 hover:text-washi-100"
            }`}
          >
            {t("stats.metricCph")}
          </button>
        </div>
      </div>

      <div className="mt-4">
        <svg
          viewBox={`0 0 ${CHART_W} ${CHART_H}`}
          className="h-48 w-full"
          onMouseLeave={() => setHovered(null)}
        >
          {/* Horizontal gridlines & Y ticks */}
          {ticks.map((tTick, i) => (
            <g key={i}>
              <line
                x1={PAD_LEFT}
                x2={CHART_W - PAD_RIGHT}
                y1={tTick.y}
                y2={tTick.y}
                stroke="rgba(255,255,255,0.06)"
                strokeWidth={1}
              />
              <text
                x={PAD_LEFT - 8}
                y={tTick.y + 3.5}
                textAnchor="end"
                fill="#8a867c"
                fontSize={10}
                className="font-mono"
              >
                {rawMax > 0 ? formatCompactNumber(tTick.value) : i === 0 ? "0" : ""}
              </text>
            </g>
          ))}

          {/* Average dashed line */}
          {avgVal > 0 && (
            <line
              x1={PAD_LEFT}
              x2={CHART_W - PAD_RIGHT}
              y1={yFor(avgVal)}
              y2={yFor(avgVal)}
              stroke={metric === "chars" ? "rgba(245, 158, 11, 0.45)" : "rgba(45, 212, 191, 0.45)"}
              strokeDasharray="4 4"
              strokeWidth={1.2}
            />
          )}

          {/* Bars */}
          {points.map((pt, i) => {
            const val = metric === "chars" ? pt.charsRead : pt.cph;
            const x = PAD_LEFT + i * slotW + (slotW - barW) / 2;
            const barH = val > 0 ? Math.max(3, (val / maxVal) * plotH) : 0;
            const y = PAD_TOP + plotH - barH;
            const isHovered = hovered?.date === pt.date;
            const fill =
              metric === "chars"
                ? isHovered
                  ? "#fbbf24"
                  : "#d97706"
                : isHovered
                  ? "#5eead4"
                  : "#14b8a6";

            return (
              <g
                key={pt.date}
                className="cursor-pointer"
                onMouseEnter={() => setHovered(pt)}
              >
                {/* Invisible full-column hit target */}
                <rect
                  x={PAD_LEFT + i * slotW}
                  y={PAD_TOP}
                  width={slotW}
                  height={plotH}
                  fill={isHovered ? "rgba(255,255,255,0.04)" : "transparent"}
                  rx={3}
                />
                {barH > 0 && (
                  <rect x={x} y={y} width={barW} height={barH} rx={3} fill={fill} />
                )}
                {/* X-axis label every 5 days + last day */}
                {(i % 5 === 0 || i === points.length - 1) && (
                  <text
                    x={PAD_LEFT + i * slotW + slotW / 2}
                    y={CHART_H - 6}
                    textAnchor="middle"
                    fill="#8a867c"
                    fontSize={9.5}
                    className="font-mono"
                  >
                    {pt.shortLabel}
                  </text>
                )}
              </g>
            );
          })}
        </svg>
      </div>
    </section>
  );
}
