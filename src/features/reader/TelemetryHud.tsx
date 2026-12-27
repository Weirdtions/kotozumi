import { Clock, Gauge, Pause, Type } from "lucide-react";

import { useI18n } from "../../i18n";
import { formatCompactNumber, formatInt, formatPlaytime } from "../../lib/format";
import { useReaderStore } from "./useReaderStore";

export function TelemetryHud() {
  const { t } = useI18n();
  const telemetry = useReaderStore((s) => s.telemetry);
  const bound = telemetry.vnId !== null;

  return (
    <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-white/[0.06] bg-ink-950/85 px-3.5 py-2 text-[11px]">
      <div className="flex items-center gap-3.5">
        <span
          title={t("hud.charsTip", {
            chars: formatInt(telemetry.charsRead),
            lines: formatInt(telemetry.linesRead),
          })}
          className="flex items-center gap-1 font-mono tabular-nums text-washi-100"
        >
          <Type className="h-3 w-3 text-amber-soft/80" />
          <span>{formatInt(telemetry.charsRead)}</span>
          <span className="text-washi-500">{t("format.charsShort")}</span>
        </span>

        <span
          title={t("hud.speedTip", {
            cph: formatInt(telemetry.cph),
            cpm: formatInt(telemetry.cpm),
          })}
          className="flex items-center gap-1 font-mono tabular-nums text-washi-100"
        >
          <Gauge className="h-3 w-3 text-teal-400/80" />
          <span>{telemetry.cph > 0 ? `${formatCompactNumber(telemetry.cph)}/h` : "—"}</span>
        </span>

        <span
          title={t("hud.activeTimeTip", { secs: telemetry.afkTimeoutSecs })}
          className="flex items-center gap-1 font-mono tabular-nums text-washi-300"
        >
          <Clock className="h-3 w-3 text-washi-500" />
          <span>
            {telemetry.activeSeconds > 0
              ? formatPlaytime(telemetry.activeSeconds)
              : t("hud.zeroMin")}
          </span>
        </span>
      </div>

      {/* AFK / session badge */}
      <div>
        {!bound ? (
          <span className="rounded-md border border-white/10 bg-ink-850 px-1.5 py-0.5 text-[10px] text-washi-500">
            {t("hud.noSession")}
          </span>
        ) : telemetry.pausedAfk ? (
          <span
            title={t("hud.afkTip", { secs: telemetry.afkTimeoutSecs })}
            className="inline-flex items-center gap-1 rounded-md border border-amber-500/35 bg-amber-950/50 px-1.5 py-0.5 text-[10px] font-medium text-amber-300"
          >
            <Pause className="h-2.5 w-2.5 fill-current" />
            <span>{t("hud.afk")}</span>
          </span>
        ) : (
          <span className="inline-flex items-center gap-1 rounded-md border border-emerald-500/25 bg-emerald-950/40 px-1.5 py-0.5 text-[10px] font-medium text-emerald-300">
            <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
            <span>{telemetry.source === "manual" ? t("hud.manual") : t("hud.active")}</span>
          </span>
        )}
      </div>
    </div>
  );
}
