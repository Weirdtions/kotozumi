import { useEffect, useState } from "react";
import { AudioLines, RefreshCw, Scan } from "lucide-react";

import { DarkSelect } from "../../components/DarkSelect";
import { useI18n } from "../../i18n";
import { mining, toAppError } from "../../lib/tauri";
import type { CapturableWindow, RecordingStatus } from "../../types/models";

export function CaptureControls() {
  const { t } = useI18n();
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
    ? `${(status.bufferedMs / 1000).toFixed(1)} s`
    : status?.enabled
      ? t("capture.standby")
      : t("capture.audio");
  const isSystemMonitor =
    status?.source.includes("sistema") || status?.source.toLowerCase().includes("system");

  return (
    <div className="mt-2 flex items-center gap-2 text-[11px] text-washi-300">
      <button
        type="button"
        className={`flex shrink-0 items-center gap-1 rounded-lg px-2 py-1 ${status?.active ? "bg-emerald-400/10 text-emerald-300" : "bg-white/5"}`}
        title={status?.source || t("capture.toggleTip")}
        aria-pressed={!!status?.enabled}
        onClick={() =>
          void mining.status(!status?.enabled).then(setStatus).catch(fail)
        }
      >
        <AudioLines size={14} />
        {label}
        {isSystemMonitor ? t("capture.systemSuffix") : ""}
      </button>
      <Scan size={14} className="shrink-0" />
      <DarkSelect
        size="xs"
        className="flex-1"
        ariaLabel={t("capture.windowAria")}
        value={status?.pinned ?? ""}
        onOpen={() => void refresh()}
        onChange={(nextVal) =>
          void mining
            .pin(nextVal || null)
            .then(() => mining.status())
            .then(setStatus)
            .catch(fail)
        }
        options={[
          { value: "", label: t("capture.autoWindow"), muted: true },
          ...(status?.pinned && !windows.some((w) => w.id === status.pinned)
            ? [{ value: status.pinned, label: t("capture.pinnedWindow") }]
            : []),
          ...windows.map((w) => ({
            value: w.id,
            label: `${w.title} · ${w.pid}`,
          })),
        ]}
      />
      <button
        type="button"
        title={t("capture.refreshWindows")}
        onClick={() => void refresh()}
      >
        <RefreshCw size={13} />
      </button>
      {error && (
        <button
          type="button"
          className="absolute top-full left-2 z-40 rounded-lg bg-ink-900 p-2 text-rose-300"
          onClick={() => setError("")}
        >
          {error} ×
        </button>
      )}
    </div>
  );
}
