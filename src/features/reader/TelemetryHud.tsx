import { Clock, Gauge, Pause, Type } from "lucide-react";

import { formatCompactNumber, formatInt, formatPlaytime } from "../../lib/format";
import { useReaderStore } from "./useReaderStore";

export function TelemetryHud() {
  const telemetry = useReaderStore((s) => s.telemetry);
  const bound = telemetry.vnId !== null;

  return (
    <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-white/[0.06] bg-ink-950/85 px-3.5 py-2 text-[11px]">
      <div className="flex items-center gap-3.5">
        <span
          title={`${formatInt(telemetry.charsRead)} caracteres en ${formatInt(telemetry.linesRead)} líneas`}
          className="flex items-center gap-1 font-mono tabular-nums text-washi-100"
        >
          <Type className="h-3 w-3 text-amber-soft/80" />
          <span>{formatInt(telemetry.charsRead)}</span>
          <span className="text-washi-500">car.</span>
        </span>

        <span
          title={`Velocidad en vivo: ${formatInt(telemetry.cph)} car/h (${formatInt(telemetry.cpm)} car/min)`}
          className="flex items-center gap-1 font-mono tabular-nums text-washi-100"
        >
          <Gauge className="h-3 w-3 text-teal-400/80" />
          <span>{telemetry.cph > 0 ? `${formatCompactNumber(telemetry.cph)}/h` : "—"}</span>
        </span>

        <span
          title={`Tiempo activo (timeout AFK: ${telemetry.afkTimeoutSecs}s)`}
          className="flex items-center gap-1 font-mono tabular-nums text-washi-300"
        >
          <Clock className="h-3 w-3 text-washi-500" />
          <span>{telemetry.activeSeconds > 0 ? formatPlaytime(telemetry.activeSeconds) : "0 min"}</span>
        </span>
      </div>

      {/* AFK / session badge */}
      <div>
        {!bound ? (
          <span className="rounded-md border border-white/10 bg-ink-850 px-1.5 py-0.5 text-[10px] text-washi-500">
            Sin sesión
          </span>
        ) : telemetry.pausedAfk ? (
          <span
            title={`Sin texto durante más de ${telemetry.afkTimeoutSecs}s — se reanudará automáticamente al recibir la siguiente línea`}
            className="inline-flex items-center gap-1 rounded-md border border-amber-500/35 bg-amber-950/50 px-1.5 py-0.5 text-[10px] font-medium text-amber-300"
          >
            <Pause className="h-2.5 w-2.5 fill-current" />
            <span>AFK</span>
          </span>
        ) : (
          <span className="inline-flex items-center gap-1 rounded-md border border-emerald-500/25 bg-emerald-950/40 px-1.5 py-0.5 text-[10px] font-medium text-emerald-300">
            <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
            <span>{telemetry.source === "manual" ? "Manual" : "Activa"}</span>
          </span>
        )}
      </div>
    </div>
  );
}
