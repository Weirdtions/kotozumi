import type { Vn } from "../types/models";
import { useLibraryStore } from "../store/useLibraryStore";
import { useEffect, useState } from "react";
import { Link2, List, CheckCircle2, Download, FolderOpen } from "lucide-react";
import { useI18n } from "../i18n";
import { api, engine, engineMessage, toAppError, type EngineStatus } from "../lib/tauri";

const button =
  "inline-flex items-center justify-center gap-2 rounded-lg bg-amber-accent px-3 py-2 font-semibold text-ink-950 hover:bg-amber-soft disabled:opacity-50";

export function TextEngine({
  mode,
  gameId,
  connected,
  executable,
}: {
  mode: "guide" | "settings" | "reader";
  gameId?: number | null;
  connected?: boolean;
  executable?: string;
}) {
  const { t } = useI18n();
  const [status, setStatus] = useState<EngineStatus>();
  const [progress, setProgress] = useState<[string, number]>();
  const [error, setError] = useState("");
  const [port, setPort] = useState("2333");
  const [vns, setVns] = useState<Vn[]>([]);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    const refresh = () =>
      void engine
        .status()
        .then((s) => {
          setStatus(s);
          setPort(String(s.port));
        })
        .catch((e) => setError(toAppError(e).message));
    refresh();
    if (mode === "settings")
      void api
        .listVns({ sort: "title" })
        .then(setVns)
        .catch((e) => setError(toAppError(e).message));
    const listeners = [
      engine.changed(refresh),
      engine.progress(([a, p]) => setProgress(p < 0 || p === 100 ? undefined : [a, p])),
    ];
    return () => listeners.forEach((f) => void f.then((stop) => stop()));
  }, [mode]);
  async function run(task: () => Promise<void>) {
    setError("");
    setBusy(true);
    try {
      await task();
    } catch (e) {
      setError(engineMessage(toAppError(e).message));
    } finally {
      setBusy(false);
    }
  }
  const installed = status?.x64 || status?.x86;
  const disabled = busy || !!progress;
  const install = (arch: string) =>
    void run(async () => {
      await engine.install(arch);
      if (mode !== "settings" && status && !status.enabled)
        await engine.configure(true, status.port);
      if (mode === "reader" && gameId) await engine.restart(gameId);
    });
  return (
    <div className="my-3 space-y-3 rounded-xl border border-white/10 bg-ink-900/80 p-4 text-xs leading-relaxed text-washi-300">
      {mode === "guide" && <p>{t("engine.intro")}</p>}
      {mode === "settings" && status ? (
        <>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={status.enabled}
                disabled={disabled}
                onChange={(e) => void run(() => engine.configure(e.target.checked, status.port))}
              />
              {t("engine.auto")}
            </label>
            <label>
              {t("engine.port")}{" "}
              <input
                className="w-20 rounded bg-ink-950 p-1"
                type="number"
                min={1}
                max={65535}
                value={port}
                onChange={(e) => setPort(e.target.value)}
              />
            </label>
            {Number(port) !== status.port && (
              <button
                type="button"
                className={button}
                disabled={disabled || !Number.isInteger(+port) || +port < 1 || +port > 65535}
                onClick={() => void run(() => engine.configure(status.enabled, +port))}
              >
                {t("common.save")}
              </button>
            )}
          </div>
          {vns.length > 0 && (
            <details>
              <summary className="cursor-pointer text-washi-200">
                {t("sidebar.library")} · {t("engine.auto")}
              </summary>
              <div className="mt-2 max-h-40 space-y-2 overflow-auto">
                {vns.map((v) => (
                  <label key={v.id} className="flex items-center gap-2">
                    <input
                      type="checkbox"
                      disabled={busy || !status.enabled}
                      checked={v.autoHook}
                      onChange={(e) => {
                        const value = e.target.checked;
                        void run(async () => {
                          await engine.setVn(v.id, value);
                          setVns((items) =>
                            items.map((item) =>
                              item.id === v.id ? { ...item, autoHook: value } : item,
                            ),
                          );
                          await useLibraryStore.getState().loadLibrary();
                        });
                      }}
                    />
                    {v.title}
                  </label>
                ))}
              </div>
            </details>
          )}
          {(["x64", "x86"] as const).map((arch) => (
            <div key={arch} className="flex flex-wrap items-center gap-3">
              <span className="mr-auto">LunaTranslator · {arch}</span>
              {status[arch] && (
                <>
                  <span className="text-emerald-300">✓ {t("engine.ready")}</span>
                  <button
                    type="button"
                    aria-label={t("engine.open")}
                    title={t("engine.open")}
                    onClick={() => void run(() => engine.open(arch))}
                  >
                    <FolderOpen size={16} />
                  </button>
                </>
              )}
              <button
                type="button"
                className="rounded-lg border border-white/15 px-3 py-1.5 hover:text-amber-soft disabled:opacity-50"
                disabled={disabled}
                onClick={() => install(arch)}
              >
                {status[arch] ? t("engine.update") : t("engine.quick")}
              </button>
            </div>
          ))}
        </>
      ) : (
        status &&
        (installed ? (
          <>
            <span className="inline-flex items-center gap-2 text-washi-300">
              {mode === "reader" && connected ? <CheckCircle2 size={16} className="text-emerald-300"/> : null}
              LunaTranslator · {t("engine.installed")}
            </span>
            {mode === "reader" && connected && gameId && (
              <ol className="mx-auto max-w-md space-y-2 text-left text-sm">
                <li><Link2 className="mr-2 inline text-amber-soft" size={17}/>{t("engine.guide")} <strong className="break-all">{executable}</strong></li>
                <li><List className="mr-2 inline text-amber-soft" size={17}/>{t("engine.selectLine")}</li>
              </ol>
            )}
            {mode === "guide" && status.enabled && (
              <label className="block">
                <input
                  type="checkbox"
                  checked={status.enabled}
                  disabled={disabled}
                  onChange={() => void run(() => engine.configure(false, status.port))}
                />{" "}
                {t("engine.auto")}
              </label>
            )}
            {!status.enabled && (
              <button
                type="button"
                className={button}
                onClick={() => void run(() => engine.configure(true, status.port))}
              >
                {t("engine.auto")}
              </button>
            )}
          </>
        ) : (
          <button
            type="button"
            className={button}
            disabled={disabled}
            onClick={() => install("x64")}
          >
            <Download size={15} />
            {mode === "guide" ? t("engine.install") : t("engine.quick")}
          </button>
        ))
      )}
      {progress && (
        <div role="status">
          {progress[0]} · {progress[1]}%
          <progress className="block w-full accent-amber-400" value={progress[1]} max={100} />
        </div>
      )}
      {error && (
        <details className="break-words text-rose-300">
          <summary>{t("engine.fail")}</summary>
          {error}
        </details>
      )}
    </div>
  );
}
