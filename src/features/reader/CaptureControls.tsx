import { useEffect, useState } from "react";
import { AudioLines, RefreshCw, Scan } from "lucide-react";
import { mining, toAppError } from "../../lib/tauri";
import type { CapturableWindow, RecordingStatus } from "../../types/models";

export function CaptureControls() {
  const [status, setStatus] = useState<RecordingStatus>();
  const [windows, setWindows] = useState<CapturableWindow[]>([]);
  const [error, setError] = useState("");
  const fail = (e: unknown) => setError(toAppError(e).message);
  const refresh = () =>
    mining
      .windows()
      .then((list) => {
        setWindows(list);
        setError("");
      })
      .catch(fail);
  useEffect(() => {
    const poll = () => void mining.status().then(setStatus).catch(fail);
    poll();
    const id = window.setInterval(poll, 1200);
    return () => window.clearInterval(id);
  }, []);
  const label = status?.active
    ? (status.bufferedMs / 1000).toFixed(1) + " s"
    : status?.enabled
      ? "En espera"
      : "Audio";
  return (
    <div className="mt-2 flex items-center gap-2 text-[11px] text-washi-300">
      <button
        className={`flex shrink-0 items-center gap-1 rounded-lg px-2 py-1 ${status?.active ? "bg-emerald-400/10 text-emerald-300" : "bg-white/5"}`}
        title={status?.source || "Activar o pausar el búfer de audio"}
        aria-pressed={!!status?.enabled}
        onClick={() =>
          void mining.status(!status?.enabled).then(setStatus).catch(fail)
        }
      >
        <AudioLines size={14} />
        {label}
        {status?.source.includes("sistema") ? " · sistema" : ""}
      </button>
      <Scan size={14} />
      <select
        className="min-w-0 flex-1 truncate rounded-lg bg-ink-850 px-1 py-1"
        aria-label="Ventana de captura"
        value={status?.pinned ?? ""}
        onFocus={() => void refresh()}
        onChange={(e) =>
          void mining
            .pin(e.target.value || null)
            .then(() => mining.status())
            .then(setStatus)
            .catch(fail)
        }
      >
        <option value="">Ventana automática</option>
        {status?.pinned && !windows.some((w) => w.id === status.pinned) && (
          <option value={status.pinned}>Ventana fijada</option>
        )}
        {windows.map((w) => (
          <option key={w.id} value={w.id}>
            {w.title} · {w.pid}
          </option>
        ))}
      </select>
      <button title="Actualizar ventanas" onClick={() => void refresh()}>
        <RefreshCw size={13} />
      </button>
      {error && (
        <button
          className="absolute top-full left-2 z-40 rounded-lg bg-ink-900 p-2 text-rose-300"
          onClick={() => setError("")}
        >
          {error} ×
        </button>
      )}
    </div>
  );
}
