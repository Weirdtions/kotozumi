import { DictionarySettings } from "./DictionarySettings";
import { useEffect, useState, type FormEvent } from "react";
import {
  Check,
  CheckCircle2,
  Copy,
  Database,
  FolderOpen,
  KeyRound,
  Loader2,
  PanelRightOpen,
  Radio,
  RefreshCw,
  ShieldCheck,
  Terminal,
  Trash2,
  XCircle,
} from "lucide-react";

import { dialogs, toAppError } from "../../lib/tauri";
import { useLibraryStore } from "../../store/useLibraryStore";

export function SettingsView() {
  const platform = useLibraryStore((s) => s.platform);
  const appInfo = useLibraryStore((s) => s.appInfo);
  const settings = useLibraryStore((s) => s.settings);
  const keyStatus = useLibraryStore((s) => s.keyStatus);
  const libraryRefresh = useLibraryStore((s) => s.libraryRefresh);

  const saveSettings = useLibraryStore((s) => s.saveSettings);
  const saveJitenKey = useLibraryStore((s) => s.saveJitenKey);
  const testJitenKey = useLibraryStore((s) => s.testJitenKey);
  const deleteJitenKey = useLibraryStore((s) => s.deleteJitenKey);
  const refreshLibrary = useLibraryStore((s) => s.refreshLibrary);
  const openReaderWindow = useLibraryStore((s) => s.openReaderWindow);

  // Jiten key form
  const [apiKeyInput, setApiKeyInput] = useState("");
  const [keyBusy, setKeyBusy] = useState<"save" | "test" | "delete" | null>(null);
  const [keyError, setKeyError] = useState<string | null>(null);

  // Texthooker & Reading form
  const [texthookWsUrl, setTexthookWsUrl] = useState(settings.texthookWsUrl);
  const [afkTimeoutSecs, setAfkTimeoutSecs] = useState(String(settings.afkTimeoutSecs));
  const [texthookDedupMs, setTexthookDedupMs] = useState(String(settings.texthookDedupMs));
  const [autoOpenReader, setAutoOpenReader] = useState(settings.autoOpenReader);
  const [savingReader, setSavingReader] = useState(false);
  const [readerError, setReaderError] = useState<string | null>(null);

  // Launcher preferences form
  const [defaultWineBinary, setDefaultWineBinary] = useState(settings.defaultWineBinary ?? "");
  const [defaultWinePrefix, setDefaultWinePrefix] = useState(settings.defaultWinePrefix ?? "");
  const [globalLaunchArgs, setGlobalLaunchArgs] = useState(settings.globalLaunchArgs ?? "");
  const [savingPrefs, setSavingPrefs] = useState(false);

  const [copiedPath, setCopiedPath] = useState<string | null>(null);

  useEffect(() => {
    setTexthookWsUrl(settings.texthookWsUrl);
    setAfkTimeoutSecs(String(settings.afkTimeoutSecs));
    setTexthookDedupMs(String(settings.texthookDedupMs));
    setAutoOpenReader(settings.autoOpenReader);
    setDefaultWineBinary(settings.defaultWineBinary ?? "");
    setDefaultWinePrefix(settings.defaultWinePrefix ?? "");
    setGlobalLaunchArgs(settings.globalLaunchArgs ?? "");
  }, [settings]);

  const isLinuxCompat = platform?.usesCompatLayer ?? false;
  const parsedAfk = Number(afkTimeoutSecs);
  const parsedDedup = Number(texthookDedupMs);

  const readerDirty =
    texthookWsUrl.trim() !== settings.texthookWsUrl ||
    parsedAfk !== settings.afkTimeoutSecs ||
    parsedDedup !== settings.texthookDedupMs ||
    autoOpenReader !== settings.autoOpenReader;

  const prefsDirty =
    defaultWineBinary.trim() !== (settings.defaultWineBinary ?? "") ||
    defaultWinePrefix.trim() !== (settings.defaultWinePrefix ?? "") ||
    globalLaunchArgs.trim() !== (settings.globalLaunchArgs ?? "");

  const handleSaveKey = async (e: FormEvent) => {
    e.preventDefault();
    const trimmed = apiKeyInput.trim();
    if (!trimmed) {
      setKeyError("Introduce tu X-Api-Key de Jiten.");
      return;
    }
    setKeyBusy("save");
    setKeyError(null);
    try {
      await saveJitenKey(trimmed);
      setApiKeyInput("");
    } catch (err) {
      setKeyError(toAppError(err).message);
    } finally {
      setKeyBusy(null);
    }
  };

  const handleTestKey = async () => {
    setKeyBusy("test");
    setKeyError(null);
    try {
      await testJitenKey();
    } catch (err) {
      setKeyError(toAppError(err).message);
    } finally {
      setKeyBusy(null);
    }
  };

  const handleDeleteKey = async () => {
    setKeyBusy("delete");
    setKeyError(null);
    try {
      await deleteJitenKey();
    } catch (err) {
      setKeyError(toAppError(err).message);
    } finally {
      setKeyBusy(null);
    }
  };

  const handleSaveReader = async (e: FormEvent) => {
    e.preventDefault();
    setReaderError(null);
    if (!Number.isFinite(parsedAfk) || parsedAfk < 10 || parsedAfk > 3600) {
      setReaderError("El timeout AFK debe estar entre 10 y 3600 segundos.");
      return;
    }
    if (!Number.isFinite(parsedDedup) || parsedDedup < 0 || parsedDedup > 10000) {
      setReaderError("La ventana de deduplicación debe estar entre 0 y 10000 ms.");
      return;
    }
    setSavingReader(true);
    try {
      await saveSettings({
        ...settings,
        texthookWsUrl: texthookWsUrl.trim(),
        afkTimeoutSecs: Math.round(parsedAfk),
        texthookDedupMs: Math.round(parsedDedup),
        autoOpenReader,
      });
    } catch (err) {
      setReaderError(toAppError(err).message);
    } finally {
      setSavingReader(false);
    }
  };

  const handleSavePrefs = async (e: FormEvent) => {
    e.preventDefault();
    setSavingPrefs(true);
    try {
      await saveSettings({
        ...settings,
        defaultWineBinary: isLinuxCompat ? defaultWineBinary.trim() || null : settings.defaultWineBinary,
        defaultWinePrefix: isLinuxCompat ? defaultWinePrefix.trim() || null : settings.defaultWinePrefix,
        globalLaunchArgs: globalLaunchArgs.trim() || null,
      });
    } finally {
      setSavingPrefs(false);
    }
  };

  const handlePickDefaultPrefix = async () => {
    const picked = await dialogs.pickDirectory("Selecciona el WINEPREFIX por defecto");
    if (picked) setDefaultWinePrefix(picked);
  };

  const copyToClipboard = async (value: string) => {
    try {
      await navigator.clipboard.writeText(value);
      setCopiedPath(value);
      window.setTimeout(() => setCopiedPath((cur) => (cur === value ? null : cur)), 1800);
    } catch {
      // Clipboard API may be unavailable in some Linux environments.
    }
  };

  const progressPct =
    libraryRefresh && libraryRefresh.total > 0
      ? Math.round((libraryRefresh.current / libraryRefresh.total) * 100)
      : 0;

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <header className="shrink-0 border-b border-white/[0.06] bg-ink-900/70 px-6 py-4 backdrop-blur-md">
        <div className="flex items-baseline gap-2">
          <h1 className="text-lg font-semibold tracking-tight text-washi-100">Ajustes</h1>
          <span className="text-xs text-washi-500">設定</span>
        </div>
        <p className="mt-0.5 text-xs text-washi-500">
          Jiten, lector, diccionario, minado, lanzador y almacenamiento local.
        </p>
      </header>

      <main className="flex-1 overflow-y-auto px-6 py-6">
        <div className="mx-auto max-w-3xl space-y-6 pb-8">
          {/* 1. Jiten API Key & Sync */}
          <section className="rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="flex items-start gap-3">
                <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-amber-accent/15 text-amber-soft">
                  <KeyRound className="h-4 w-4" />
                </div>
                <div>
                  <h2 className="text-sm font-semibold text-washi-100">Integración con Jiten</h2>
                  <p className="mt-0.5 text-xs text-washi-500">
                    Autenticación vía <code className="text-washi-300">X-Api-Key</code> guardada
                    exclusivamente en el llavero seguro del sistema operativo.
                  </p>
                </div>
              </div>

              {/* Status badge */}
              {keyStatus && (
                <div className="flex items-center gap-2">
                  {keyStatus.configured ? (
                    keyStatus.valid === true ? (
                      <span className="inline-flex items-center gap-1.5 rounded-full border border-emerald-500/35 bg-emerald-950/60 px-2.5 py-1 text-xs font-medium text-emerald-300">
                        <CheckCircle2 className="h-3.5 w-3.5" />
                        Conectada ({keyStatus.masked})
                      </span>
                    ) : keyStatus.valid === false ? (
                      <span className="inline-flex items-center gap-1.5 rounded-full border border-rose-500/40 bg-rose-950/60 px-2.5 py-1 text-xs font-medium text-rose-300">
                        <XCircle className="h-3.5 w-3.5" />
                        Inválida ({keyStatus.masked})
                      </span>
                    ) : (
                      <span className="inline-flex items-center gap-1.5 rounded-full border border-amber-500/35 bg-amber-950/50 px-2.5 py-1 text-xs font-medium text-amber-300">
                        <ShieldCheck className="h-3.5 w-3.5" />
                        Configurada ({keyStatus.masked})
                      </span>
                    )
                  ) : (
                    <span className="inline-flex items-center gap-1.5 rounded-full border border-white/10 bg-ink-900 px-2.5 py-1 text-xs text-washi-500">
                      Sin configurar (modo anónimo)
                    </span>
                  )}
                </div>
              )}
            </div>

            <form onSubmit={handleSaveKey} className="mt-4 space-y-3">
              <div className="flex flex-wrap gap-2">
                <input
                  type="password"
                  autoComplete="off"
                  spellCheck={false}
                  value={apiKeyInput}
                  onChange={(e) => {
                    setApiKeyInput(e.target.value);
                    setKeyError(null);
                  }}
                  placeholder={
                    keyStatus?.configured
                      ? "Introduce una nueva X-Api-Key (ak_…) para reemplazarla"
                      : "Pega tu X-Api-Key de jiten.moe (ak_…)"
                  }
                  className="min-w-[240px] flex-1 rounded-xl border border-white/10 bg-ink-900 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                />
                <button
                  type="submit"
                  disabled={keyBusy !== null || !apiKeyInput.trim()}
                  className="flex items-center gap-1.5 rounded-xl bg-amber-accent px-4 py-2 text-xs font-semibold text-ink-950 transition-colors hover:bg-amber-soft disabled:opacity-45"
                >
                  {keyBusy === "save" && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                  <span>Guardar y verificar</span>
                </button>
              </div>

              {keyError && <p className="text-xs text-rose-300">{keyError}</p>}
              {keyStatus?.message && !keyError && (
                <p className="text-xs text-amber-300/90">{keyStatus.message}</p>
              )}

              {keyStatus?.configured && (
                <div className="flex flex-wrap items-center gap-2 pt-1">
                  <button
                    type="button"
                    disabled={keyBusy !== null}
                    onClick={() => void handleTestKey()}
                    className="flex items-center gap-1.5 rounded-xl border border-white/12 bg-ink-900 px-3 py-1.5 text-xs font-medium text-washi-300 transition-colors hover:border-white/25 hover:text-washi-100 disabled:opacity-45"
                  >
                    {keyBusy === "test" ? (
                      <Loader2 className="h-3.5 w-3.5 animate-spin text-amber-soft" />
                    ) : (
                      <ShieldCheck className="h-3.5 w-3.5 text-amber-soft" />
                    )}
                    <span>Probar conexión</span>
                  </button>

                  <button
                    type="button"
                    disabled={keyBusy !== null}
                    onClick={() => void handleDeleteKey()}
                    className="flex items-center gap-1.5 rounded-xl border border-rose-500/25 bg-rose-950/30 px-3 py-1.5 text-xs font-medium text-rose-300 transition-colors hover:border-rose-500/45 hover:bg-rose-950/60 disabled:opacity-45"
                  >
                    {keyBusy === "delete" ? (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    ) : (
                      <Trash2 className="h-3.5 w-3.5" />
                    )}
                    <span>Eliminar clave</span>
                  </button>
                </div>
              )}
            </form>

            {/* Bulk Jiten refresh */}
            <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-t border-white/[0.06] pt-4">
              <div className="max-w-md space-y-0.5">
                <p className="text-xs font-medium text-washi-100">
                  Sincronizar coberturas de la biblioteca
                </p>
                <p className="text-[11px] leading-relaxed text-washi-500">
                  Jiten limita la cuota a 100 decks distintos al día UTC (50 sin clave). Kotozumi guarda todo en
                  SQLite y solo vuelve a consultar cuando pulsas este botón o refrescas una VN.
                </p>
              </div>
              <button
                type="button"
                disabled={libraryRefresh !== null}
                onClick={() => void refreshLibrary()}
                className="flex shrink-0 items-center gap-2 rounded-xl border border-white/12 bg-ink-900 px-3.5 py-2 text-xs font-medium text-washi-100 transition-colors hover:border-amber-accent/50 hover:bg-ink-800 disabled:opacity-50"
              >
                <RefreshCw
                  className={`h-3.5 w-3.5 text-amber-soft ${libraryRefresh ? "animate-spin" : ""}`}
                />
                <span>{libraryRefresh ? "Sincronizando…" : "Refrescar toda la biblioteca"}</span>
              </button>
            </div>

            {libraryRefresh && (
              <div className="mt-3 rounded-xl border border-amber-accent/25 bg-ink-900/80 p-3">
                <div className="flex items-center justify-between text-xs">
                  <span className="truncate text-amber-soft">
                    {libraryRefresh.title ?? "Iniciando sincronización…"}
                  </span>
                  {libraryRefresh.total > 0 && (
                    <span className="font-mono tabular-nums text-washi-300">
                      {libraryRefresh.current} / {libraryRefresh.total} ({progressPct}%)
                    </span>
                  )}
                </div>
                <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-white/10">
                  <div
                    className="h-full rounded-full bg-amber-soft transition-all duration-200"
                    style={{ width: `${progressPct}%` }}
                  />
                </div>
              </div>
            )}
          </section>

          {/* 2. Texthooker & Reading Panel (Phase 2) */}
          <section className="rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="flex items-start gap-3">
                <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-teal-500/15 text-teal-300">
                  <Radio className="h-4 w-4" />
                </div>
                <div>
                  <h2 className="text-sm font-semibold text-washi-100">Texthooker y Lectura</h2>
                  <p className="mt-0.5 text-xs text-washi-500">
                    Conexión WebSocket para LunaTranslator / Textractor, detección AFK y ventana{" "}
                    <code className="text-washi-300">Kotozumi Reader</code>.
                  </p>
                </div>
              </div>

              <button
                type="button"
                onClick={() => void openReaderWindow()}
                className="flex shrink-0 items-center gap-1.5 rounded-xl border border-white/12 bg-ink-900 px-3 py-1.5 text-xs font-medium text-washi-100 transition-colors hover:border-amber-accent/50 hover:bg-ink-800"
              >
                <PanelRightOpen className="h-3.5 w-3.5 text-amber-soft" />
                <span>Abrir Reader</span>
              </button>
            </div>

            <form onSubmit={handleSaveReader} className="mt-4 space-y-4">
              <div className="space-y-1.5">
                <label className="block text-xs font-medium text-washi-300">
                  URL del servidor WebSocket
                </label>
                <input
                  type="text"
                  value={texthookWsUrl}
                  onChange={(e) => {
                    setTexthookWsUrl(e.target.value);
                    setReaderError(null);
                  }}
                  placeholder="ws://127.0.0.1:2333"
                  className="w-full rounded-xl border border-white/10 bg-ink-900 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                />
                <p className="text-[11px] text-washi-500">
                  Al guardar una nueva URL, el cliente reconecta en caliente automáticamente si está activo.
                </p>
              </div>

              <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <div className="space-y-1.5">
                  <label className="block text-xs font-medium text-washi-300">
                    Timeout AFK (segundos)
                  </label>
                  <input
                    type="number"
                    min={10}
                    max={3600}
                    value={afkTimeoutSecs}
                    onChange={(e) => {
                      setAfkTimeoutSecs(e.target.value);
                      setReaderError(null);
                    }}
                    className="w-full rounded-xl border border-white/10 bg-ink-900 px-3 py-2 font-mono text-xs text-washi-100 outline-none focus:border-amber-accent/60"
                  />
                  <p className="text-[11px] text-washi-500">
                    Si pasan más segundos sin texto, se pausa el reloj y no se suma tiempo muerto.
                  </p>
                </div>

                <div className="space-y-1.5">
                  <label className="block text-xs font-medium text-washi-300">
                    Ventana de deduplicación (ms)
                  </label>
                  <input
                    type="number"
                    min={0}
                    max={10000}
                    step={50}
                    value={texthookDedupMs}
                    onChange={(e) => {
                      setTexthookDedupMs(e.target.value);
                      setReaderError(null);
                    }}
                    className="w-full rounded-xl border border-white/10 bg-ink-900 px-3 py-2 font-mono text-xs text-washi-100 outline-none focus:border-amber-accent/60"
                  />
                  <p className="text-[11px] text-washi-500">
                    Descarta ráfagas duplicadas recibidas dentro de este margen (por defecto 200 ms).
                  </p>
                </div>
              </div>

              <label className="flex cursor-pointer items-start gap-3 rounded-xl border border-white/[0.06] bg-ink-900/60 px-3.5 py-3">
                <input
                  type="checkbox"
                  checked={autoOpenReader}
                  onChange={(e) => setAutoOpenReader(e.target.checked)}
                  className="mt-0.5 h-4 w-4 rounded accent-amber-500"
                />
                <span className="space-y-0.5">
                  <span className="block text-xs font-medium text-washi-100">
                    Abrir Kotozumi Reader automáticamente al lanzar una VN
                  </span>
                  <span className="block text-[11px] text-washi-500">
                    Muestra la ventana lateral (título <code className="text-washi-300">Kotozumi Reader</code>, ideal
                    para windowrules en Hyprland) y conecta el WebSocket al iniciar el juego.
                  </span>
                </span>
              </label>

              {readerError && <p className="text-xs text-rose-300">{readerError}</p>}

              <div className="flex justify-end pt-1">
                <button
                  type="submit"
                  disabled={!readerDirty || savingReader}
                  className="flex items-center gap-1.5 rounded-xl bg-amber-accent px-4 py-2 text-xs font-semibold text-ink-950 transition-colors hover:bg-amber-soft disabled:opacity-40"
                >
                  {savingReader && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                  <span>Guardar ajustes de lectura</span>
                </button>
              </div>
            </form>
          </section>

          <DictionarySettings />

          {/* 3. Launcher / Platform preferences */}
          <section className="rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5">
            <div className="flex items-start gap-3">
              <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-white/[0.06] text-washi-300">
                <Terminal className="h-4 w-4" />
              </div>
              <div>
                <h2 className="text-sm font-semibold text-washi-100">
                  {isLinuxCompat ? "Lanzador y Wine / Proton (Linux)" : "Lanzador"}
                </h2>
                <p className="mt-0.5 text-xs text-washi-500">
                  {isLinuxCompat
                    ? "Valores por defecto para ejecutar Visual Novels de Windows en Linux. Cada VN puede sobrescribirlos."
                    : "Opciones globales aplicadas al iniciar cualquier Visual Novel."}
                </p>
              </div>
            </div>

            <form onSubmit={handleSavePrefs} className="mt-4 space-y-4">
              {isLinuxCompat && (
                <>
                  <div className="space-y-1.5">
                    <label className="block text-xs font-medium text-washi-300">
                      Runner por defecto (Wine / Proton / umu-run)
                    </label>
                    <input
                      type="text"
                      value={defaultWineBinary}
                      onChange={(e) => setDefaultWineBinary(e.target.value)}
                      placeholder={platform?.defaultRunner ?? "wine"}
                      className="w-full rounded-xl border border-white/10 bg-ink-900 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                    />
                    {platform && platform.runners.length > 0 && (
                      <div className="flex flex-wrap gap-1.5 pt-0.5">
                        {platform.runners.map((runner) => (
                          <button
                            key={runner.command}
                            type="button"
                            onClick={() => setDefaultWineBinary(runner.command)}
                            title={runner.command}
                            className={`rounded-lg border px-2.5 py-1 text-[11px] transition-colors ${
                              (defaultWineBinary || platform.defaultRunner) === runner.command
                                ? "border-amber-accent/50 bg-amber-accent/15 text-amber-soft"
                                : "border-white/10 bg-ink-900 text-washi-300 hover:border-white/20"
                            }`}
                          >
                            {runner.label}
                            {!runner.available && " (no detectado)"}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>

                  <div className="space-y-1.5">
                    <label className="block text-xs font-medium text-washi-300">
                      WINEPREFIX por defecto (opcional)
                    </label>
                    <div className="flex gap-2">
                      <input
                        type="text"
                        value={defaultWinePrefix}
                        onChange={(e) => setDefaultWinePrefix(e.target.value)}
                        placeholder="Vacío para usar el prefijo predeterminado del sistema (~/.wine)"
                        className="min-w-0 flex-1 rounded-xl border border-white/10 bg-ink-900 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                      />
                      <button
                        type="button"
                        onClick={() => void handlePickDefaultPrefix()}
                        className="flex shrink-0 items-center gap-1.5 rounded-xl border border-white/12 bg-ink-900 px-3 py-2 text-xs text-washi-300 transition-colors hover:border-white/25 hover:text-washi-100"
                      >
                        <FolderOpen className="h-3.5 w-3.5" />
                        <span>Elegir carpeta</span>
                      </button>
                    </div>
                    <p className="text-[11px] text-washi-500">
                      Se exportan automáticamente <code className="text-washi-300">LANG=ja_JP.UTF-8</code> y{" "}
                      <code className="text-washi-300">LC_ALL=ja_JP.UTF-8</code> para compatibilidad con Shift-JIS.
                    </p>
                  </div>
                </>
              )}

              <div className="space-y-1.5">
                <label className="block text-xs font-medium text-washi-300">
                  Argumentos globales de lanzamiento (opcional)
                </label>
                <input
                  type="text"
                  value={globalLaunchArgs}
                  onChange={(e) => setGlobalLaunchArgs(e.target.value)}
                  placeholder="Se añaden después de los argumentos específicos de cada juego"
                  className="w-full rounded-xl border border-white/10 bg-ink-900 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                />
              </div>

              <div className="flex justify-end pt-1">
                <button
                  type="submit"
                  disabled={!prefsDirty || savingPrefs}
                  className="flex items-center gap-1.5 rounded-xl bg-amber-accent px-4 py-2 text-xs font-semibold text-ink-950 transition-colors hover:bg-amber-soft disabled:opacity-40"
                >
                  {savingPrefs && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                  <span>Guardar preferencias</span>
                </button>
              </div>
            </form>
          </section>

          {/* 4. SQLite & App Info */}
          <section className="rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5">
            <div className="flex items-start gap-3">
              <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-white/[0.06] text-washi-300">
                <Database className="h-4 w-4" />
              </div>
              <div>
                <h2 className="text-sm font-semibold text-washi-100">Base de datos y archivos locales</h2>
                <p className="mt-0.5 text-xs text-washi-500">
                  SQLite en modo <code className="text-washi-300">WAL</code> con{" "}
                  <code className="text-washi-300">foreign_keys = ON</code> y caché local de carátulas.
                </p>
              </div>
            </div>

            {appInfo && (
              <div className="mt-4 space-y-2.5">
                {[
                  { label: "Base de datos SQLite", path: appInfo.paths.dbPath },
                  { label: "Caché de carátulas", path: appInfo.paths.coversDir },
                ].map((row) => (
                  <div
                    key={row.label}
                    className="flex items-center justify-between gap-3 rounded-xl border border-white/[0.06] bg-ink-900/75 px-3.5 py-2.5"
                  >
                    <div className="min-w-0">
                      <p className="text-[11px] font-medium text-washi-500">{row.label}</p>
                      <p className="mt-0.5 truncate font-mono text-xs text-washi-100" title={row.path}>
                        {row.path}
                      </p>
                    </div>
                    <button
                      type="button"
                      onClick={() => void copyToClipboard(row.path)}
                      title="Copiar ruta"
                      className="flex shrink-0 items-center gap-1 rounded-lg border border-white/10 bg-ink-850 px-2.5 py-1.5 text-[11px] text-washi-300 transition-colors hover:border-white/25 hover:text-washi-100"
                    >
                      {copiedPath === row.path ? (
                        <>
                          <Check className="h-3.5 w-3.5 text-emerald-400" />
                          <span className="text-emerald-300">Copiada</span>
                        </>
                      ) : (
                        <>
                          <Copy className="h-3.5 w-3.5" />
                          <span>Copiar</span>
                        </>
                      )}
                    </button>
                  </div>
                ))}
              </div>
            )}
          </section>
        </div>
      </main>
    </div>
  );
}
