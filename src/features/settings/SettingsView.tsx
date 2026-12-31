import { useEffect, useState, type FormEvent } from "react";
import {
  BookOpenCheck,
  Check,
  CheckCircle2,
  Copy,
  Database,
  FolderOpen,
  Globe,
  KeyRound,
  Loader2,
  PanelRightOpen,
  PlugZap,
  Radio,
  RefreshCw,
  ShieldCheck,
  Terminal,
  Trash2,
  XCircle,
} from "lucide-react";

import { SUPPORTED_LANGUAGES, useI18n, type Language } from "../../i18n";
import { api, dialogs, toAppError } from "../../lib/tauri";
import { detectWsPreset, WS_PRESETS } from "../../lib/wsPresets";
import { useLibraryStore } from "../../store/useLibraryStore";
import type { TexthookProbeResult } from "../../types/models";
import { DictionarySettings } from "./DictionarySettings";
import { SyncSettings } from "./SyncSettings";
import { UpdateSettings } from "./UpdateSettings";

interface SettingsViewProps {
  onOpenOnboarding: () => void;
}

export function SettingsView({ onOpenOnboarding }: SettingsViewProps) {
  const { language, setLanguage, t } = useI18n();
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

  // Language switcher busy flag
  const [savingLang, setSavingLang] = useState(false);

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
  const [wsProbeBusy, setWsProbeBusy] = useState(false);
  const [wsProbeResult, setWsProbeResult] = useState<TexthookProbeResult | null>(null);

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

  const handleSelectLanguage = async (nextLang: Language) => {
    if (nextLang === language || savingLang) return;
    setLanguage(nextLang);
    setSavingLang(true);
    try {
      await saveSettings({ ...settings, uiLanguage: nextLang });
    } catch {
      setLanguage(settings.uiLanguage);
    } finally {
      setSavingLang(false);
    }
  };

  const handleSaveKey = async (e: FormEvent) => {
    e.preventDefault();
    const trimmed = apiKeyInput.trim();
    if (!trimmed) {
      setKeyError(t("settings.jiten.errorEmpty"));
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
      setReaderError(t("settings.reader.afkRangeError"));
      return;
    }
    if (!Number.isFinite(parsedDedup) || parsedDedup < 0 || parsedDedup > 10000) {
      setReaderError(t("settings.reader.dedupRangeError"));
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
    const picked = await dialogs.pickDirectory(t("dialog.pickDefaultWinePrefix"));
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

  const handleProbeWs = async () => {
    setWsProbeBusy(true);
    setWsProbeResult(null);
    try {
      const res = await api.testTexthookConnection(texthookWsUrl.trim());
      setWsProbeResult(res);
    } finally {
      setWsProbeBusy(false);
    }
  };

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <header className="flex flex-wrap shrink-0 items-center justify-between gap-4 border-b border-white/[0.06] bg-ink-900/70 px-6 py-4 backdrop-blur-md">
        <div>
          <div className="flex items-baseline gap-2">
            <h1 className="text-lg font-semibold tracking-tight text-washi-100">
              {t("settings.title")}
            </h1>
            {language !== "ja" && <span className="text-xs text-washi-500">設定</span>}
          </div>
          <p className="mt-0.5 text-xs text-washi-500">{t("settings.subtitle")}</p>
        </div>

        <button
          type="button"
          onClick={onOpenOnboarding}
          className="flex shrink-0 items-center gap-1.5 rounded-xl border border-amber-accent/35 bg-amber-accent/12 px-3.5 py-2 text-xs font-semibold text-amber-soft transition-colors hover:border-amber-accent/60 hover:bg-amber-accent/20"
        >
          <BookOpenCheck className="h-3.5 w-3.5" />
          <span>{t("settings.openGuide")}</span>
        </button>
      </header>

      <main className="settings-content flex-1 overflow-y-auto px-6 py-6">
        <div className="mx-auto max-w-3xl space-y-6 pb-8">
          {/* 0. Language selector */}
          <section className="rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5">
            <div className="flex flex-wrap items-center justify-between gap-4">
              <div className="flex items-start gap-3">
                <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-amber-accent/15 text-amber-soft">
                  <Globe className="h-4 w-4" />
                </div>
                <div>
                  <h2 className="text-sm font-semibold text-washi-100">
                    {t("settings.language.title")}
                  </h2>
                  <p className="mt-0.5 text-xs text-washi-500">{t("settings.language.desc")}</p>
                </div>
              </div>

              <div className="inline-flex rounded-xl border border-white/10 bg-ink-900 p-1">
                {SUPPORTED_LANGUAGES.map((opt) => {
                  const active = language === opt.code;
                  return (
                    <button
                      key={opt.code}
                      type="button"
                      disabled={savingLang}
                      onClick={() => void handleSelectLanguage(opt.code)}
                      className={`rounded-lg px-3 py-1.5 text-xs font-medium transition-colors disabled:opacity-60 ${
                        active
                          ? "bg-amber-accent text-ink-950 font-semibold"
                          : "text-washi-300 hover:bg-white/[0.05] hover:text-washi-100"
                      }`}
                    >
                      {opt.nativeName}
                    </button>
                  );
                })}
              </div>
            </div>
          </section>

          {/* 1. Account, Sync & Portable Backups (v1.1.0) */}
          <SyncSettings />
          <UpdateSettings />

          {/* 2. Jiten API Key & Sync */}
          <section className="rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="flex items-start gap-3">
                <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-amber-accent/15 text-amber-soft">
                  <KeyRound className="h-4 w-4" />
                </div>
                <div>
                  <h2 className="text-sm font-semibold text-washi-100">
                    {t("settings.jiten.title")}
                  </h2>
                  <p className="mt-0.5 text-xs text-washi-500">
                    {t("settings.jiten.desc", { header: "X-Api-Key" })}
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
                        {t("settings.jiten.connected", { masked: keyStatus.masked ?? "" })}
                      </span>
                    ) : keyStatus.valid === false ? (
                      <span className="inline-flex items-center gap-1.5 rounded-full border border-rose-500/40 bg-rose-950/60 px-2.5 py-1 text-xs font-medium text-rose-300">
                        <XCircle className="h-3.5 w-3.5" />
                        {t("settings.jiten.invalid", { masked: keyStatus.masked ?? "" })}
                      </span>
                    ) : (
                      <span className="inline-flex items-center gap-1.5 rounded-full border border-amber-500/35 bg-amber-950/50 px-2.5 py-1 text-xs font-medium text-amber-300">
                        <ShieldCheck className="h-3.5 w-3.5" />
                        {t("settings.jiten.configured", { masked: keyStatus.masked ?? "" })}
                      </span>
                    )
                  ) : (
                    <span className="inline-flex items-center gap-1.5 rounded-full border border-white/10 bg-ink-900 px-2.5 py-1 text-xs text-washi-500">
                      {t("settings.jiten.anonymous")}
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
                      ? t("settings.jiten.placeholderReplace")
                      : t("settings.jiten.placeholderNew")
                  }
                  className="min-w-[240px] flex-1 rounded-xl border border-white/10 bg-ink-900 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                />
                <button
                  type="submit"
                  disabled={keyBusy !== null || !apiKeyInput.trim()}
                  className="flex items-center gap-1.5 rounded-xl bg-amber-accent px-4 py-2 text-xs font-semibold text-ink-950 transition-colors hover:bg-amber-soft disabled:opacity-45"
                >
                  {keyBusy === "save" && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                  <span>{t("settings.jiten.saveVerify")}</span>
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
                    <span>{t("settings.jiten.testConnection")}</span>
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
                    <span>{t("settings.jiten.deleteKey")}</span>
                  </button>
                </div>
              )}
            </form>

            {/* Bulk Jiten refresh */}
            <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-t border-white/[0.06] pt-4">
              <div className="max-w-md space-y-0.5">
                <p className="text-xs font-medium text-washi-100">
                  {t("settings.jiten.bulkTitle")}
                </p>
                <p className="text-[11px] leading-relaxed text-washi-500">
                  {t("settings.jiten.bulkDesc")}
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
                <span>
                  {libraryRefresh ? t("settings.jiten.syncing") : t("settings.jiten.refreshAll")}
                </span>
              </button>
            </div>

            {libraryRefresh && (
              <div className="mt-3 rounded-xl border border-amber-accent/25 bg-ink-900/80 p-3">
                <div className="flex items-center justify-between text-xs">
                  <span className="truncate text-amber-soft">
                    {libraryRefresh.title ?? t("settings.jiten.startingSync")}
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
                  <h2 className="text-sm font-semibold text-washi-100">
                    {t("settings.reader.title")}
                  </h2>
                  <p className="mt-0.5 text-xs text-washi-500">
                    {t("settings.reader.desc", { window: "Kotozumi Reader" })}
                  </p>
                </div>
              </div>

              <button
                type="button"
                onClick={() => void openReaderWindow()}
                className="flex shrink-0 items-center gap-1.5 rounded-xl border border-white/12 bg-ink-900 px-3 py-1.5 text-xs font-medium text-washi-100 transition-colors hover:border-amber-accent/50 hover:bg-ink-800"
              >
                <PanelRightOpen className="h-3.5 w-3.5 text-amber-soft" />
                <span>{t("sidebar.openReader")}</span>
              </button>
            </div>

            <p className="mt-3 text-xs leading-relaxed text-washi-300">{t("ocr.requirements")}</p>
            <form onSubmit={handleSaveReader} className="mt-4 space-y-4">
              <details><summary className="cursor-pointer text-sm text-washi-300">{t("engine.advanced")}</summary>
              <div className="space-y-1.5">
                <label className="block text-xs font-medium text-washi-300">
                  {t("settings.reader.wsUrl")}
                </label>
                <div className="flex flex-wrap gap-2">
                  <input
                    type="text"
                    value={texthookWsUrl}
                    onChange={(e) => {
                      setTexthookWsUrl(e.target.value);
                      setReaderError(null);
                      setWsProbeResult(null);
                    }}
                    placeholder="ws://127.0.0.1:2333"
                    className="min-w-[220px] flex-1 rounded-xl border border-white/10 bg-ink-900 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                  />
                  <button
                    type="button"
                    disabled={wsProbeBusy}
                    onClick={() => void handleProbeWs()}
                    className="flex shrink-0 items-center gap-1.5 rounded-xl border border-white/12 bg-ink-900 px-3 py-2 text-xs font-medium text-washi-200 transition-colors hover:border-amber-accent/50 hover:text-washi-100 disabled:opacity-50"
                  >
                    {wsProbeBusy ? (
                      <Loader2 className="h-3.5 w-3.5 animate-spin text-amber-soft" />
                    ) : (
                      <PlugZap className="h-3.5 w-3.5 text-amber-soft" />
                    )}
                    <span>{wsProbeBusy ? t("wsProbe.testing") : t("wsProbe.testNow")}</span>
                  </button>
                </div>

                {/* Quick WebSocket presets */}
                <div className="flex flex-wrap items-center gap-1.5 pt-1">
                  <span className="text-[11px] text-washi-500">
                    {t("settings.reader.presetsLabel")}:
                  </span>
                  {WS_PRESETS.map((preset) => (
                    <button
                      key={preset.id}
                      type="button"
                      onClick={() => {
                        setTexthookWsUrl(preset.url);
                        setReaderError(null);
                        setWsProbeResult(null);
                      }}
                      className={`rounded-lg border px-2 py-0.5 text-[11px] transition-colors ${
                        detectWsPreset(texthookWsUrl) === preset.id
                          ? "border-amber-accent/55 bg-amber-accent/15 text-amber-soft"
                          : "border-white/10 bg-ink-900 text-washi-300 hover:border-white/20"
                      }`}
                    >
                      {t(preset.labelKey)}
                    </button>
                  ))}
                </div>

                {wsProbeResult && (
                  <p
                    className={`mt-1.5 text-xs ${
                      wsProbeResult.status === "connected" ? "text-emerald-300" : "text-amber-200/90"
                    }`}
                  >
                    {wsProbeResult.status === "connected" &&
                      t("wsProbe.connected", { url: wsProbeResult.url })}
                    {wsProbeResult.status === "refused" &&
                      t("wsProbe.refused", { url: wsProbeResult.url })}
                    {wsProbeResult.status === "timeout" &&
                      t("wsProbe.timeout", { url: wsProbeResult.url })}
                    {wsProbeResult.status === "invalidUrl" && t("wsProbe.invalidUrl")}
                    {wsProbeResult.status === "error" &&
                      t("wsProbe.error", { url: wsProbeResult.url })}
                  </p>
                )}
                <p className="text-[11px] text-washi-500">{t("settings.reader.wsUrlHint")}</p>
              </div>
              </details>

              <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <div className="space-y-1.5">
                  <label className="block text-xs font-medium text-washi-300">
                    {t("settings.reader.afkLabel")}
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
                  <p className="text-[11px] text-washi-500">{t("settings.reader.afkHint")}</p>
                </div>

                <div className="space-y-1.5">
                  <label className="block text-xs font-medium text-washi-300">
                    {t("settings.reader.dedupLabel")}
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
                  <p className="text-[11px] text-washi-500">{t("settings.reader.dedupHint")}</p>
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
                    {t("settings.reader.autoOpenTitle")}
                  </span>
                  <span className="block text-[11px] text-washi-500">
                    {t("settings.reader.autoOpenDesc", { window: "Kotozumi Reader" })}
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
                  <span>{t("settings.reader.save")}</span>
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
                  {isLinuxCompat
                    ? t("settings.launcher.titleLinux")
                    : t("settings.launcher.titleNative")}
                </h2>
                <p className="mt-0.5 text-xs text-washi-500">
                  {isLinuxCompat
                    ? t("settings.launcher.descLinux")
                    : t("settings.launcher.descNative")}
                </p>
              </div>
            </div>

            <form onSubmit={handleSavePrefs} className="mt-4 space-y-4">
              {isLinuxCompat && (
                <>
                  <div className="space-y-1.5">
                    <label className="block text-xs font-medium text-washi-300">
                      {t("settings.launcher.defaultRunner")}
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
                            {!runner.available && t("settings.launcher.notDetected")}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>

                  <div className="space-y-1.5">
                    <label className="block text-xs font-medium text-washi-300">
                      {t("settings.launcher.defaultPrefix")}
                    </label>
                    <div className="flex gap-2">
                      <input
                        type="text"
                        value={defaultWinePrefix}
                        onChange={(e) => setDefaultWinePrefix(e.target.value)}
                        placeholder={t("settings.launcher.defaultPrefixPlaceholder")}
                        className="min-w-0 flex-1 rounded-xl border border-white/10 bg-ink-900 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                      />
                      <button
                        type="button"
                        onClick={() => void handlePickDefaultPrefix()}
                        className="flex shrink-0 items-center gap-1.5 rounded-xl border border-white/12 bg-ink-900 px-3 py-2 text-xs text-washi-300 transition-colors hover:border-white/25 hover:text-washi-100"
                      >
                        <FolderOpen className="h-3.5 w-3.5" />
                        <span>{t("settings.launcher.chooseFolder")}</span>
                      </button>
                    </div>
                    <p className="text-[11px] text-washi-500">
                      {t("settings.launcher.localeNote", {
                        lang: "LANG=ja_JP.UTF-8",
                        lcAll: "LC_ALL=ja_JP.UTF-8",
                      })}
                    </p>
                  </div>
                </>
              )}

              <div className="space-y-1.5">
                <label className="block text-xs font-medium text-washi-300">
                  {t("settings.launcher.globalArgs")}
                </label>
                <input
                  type="text"
                  value={globalLaunchArgs}
                  onChange={(e) => setGlobalLaunchArgs(e.target.value)}
                  placeholder={t("settings.launcher.globalArgsPlaceholder")}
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
                  <span>{t("settings.launcher.save")}</span>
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
                <h2 className="text-sm font-semibold text-washi-100">
                  {t("settings.storage.title")}
                </h2>
                <p className="mt-0.5 text-xs text-washi-500">
                  {t("settings.storage.desc", { wal: "WAL", fk: "foreign_keys = ON" })}
                </p>
              </div>
            </div>

            {appInfo && (
              <div className="mt-4 space-y-2.5">
                {[
                  { label: t("settings.storage.dbLabel"), path: appInfo.paths.dbPath },
                  { label: t("settings.storage.coversLabel"), path: appInfo.paths.coversDir },
                  { label: t("settings.storage.backupsLabel"), path: appInfo.paths.backupsDir },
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
                      title={t("settings.storage.copyPath")}
                      className="flex shrink-0 items-center gap-1 rounded-lg border border-white/10 bg-ink-850 px-2.5 py-1.5 text-[11px] text-washi-300 transition-colors hover:border-white/25 hover:text-washi-100"
                    >
                      {copiedPath === row.path ? (
                        <>
                          <Check className="h-3.5 w-3.5 text-emerald-400" />
                          <span className="text-emerald-300">{t("common.copied")}</span>
                        </>
                      ) : (
                        <>
                          <Copy className="h-3.5 w-3.5" />
                          <span>{t("common.copy")}</span>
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
