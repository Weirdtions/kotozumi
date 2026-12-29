import { DialoguePanel } from "./DialoguePanel";
import { TextEngine } from "../../components/TextEngine";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { ArrowDown, BookOpenCheck, ChevronDown, Radio, X } from "lucide-react";

import { useI18n } from "../../i18n";
import { api, events, engine, engineMessage } from "../../lib/tauri";
import { detectWsPreset, WS_PRESETS } from "../../lib/wsPresets";
import { useDictionary } from "./DictionaryPopup";
import { ReaderLineItem } from "./ReaderLineItem";
import { READER_FONT_STACKS, ReaderToolbar } from "./ReaderToolbar";
import { TelemetryHud } from "./TelemetryHud";
import { useReaderStore } from "./useReaderStore";

const AUTO_SCROLL_THRESHOLD_PX = 56;

export function ReaderWindow() {
  const { t } = useI18n();
  const telemetry = useReaderStore(s => s.telemetry);
  const lines = useReaderStore((s) => s.lines);
  const executable = useReaderStore(s => s.vns.find(v => v.id === telemetry.vnId)?.exePath.split(/[\\/]/).pop());
  const dict = useDictionary(lines);
  const settings = useReaderStore((s) => s.settings);
  const wsStatus = useReaderStore((s) => s.wsStatus);
  const connected = wsStatus.status === "connected";
  const failure = useReaderStore(s => s.engineFailure);
  const restarting = useReaderStore(s => s.restarting);
  const restartEngine = useReaderStore(s => s.restartEngine);
  const [copyState, setCopyState] = useState<"common.copied" | "common.copyFailed" | null>(null);
  useEffect(() => setCopyState(null), [failure]);
  const bootstrapping = useReaderStore((s) => s.bootstrapping);
  const errorMessage = useReaderStore((s) => s.errorMessage);

  const bootstrap = useReaderStore((s) => s.bootstrap);
  const refreshVns = useReaderStore((s) => s.refreshVns);
  const appendLine = useReaderStore((s) => s.appendLine);
  const deleteLine = useReaderStore((s) => s.deleteLine);
  const setSettings = useReaderStore((s) => s.setSettings);
  const setWsStatus = useReaderStore((s) => s.setWsStatus);
  const setTelemetry = useReaderStore((s) => s.setTelemetry);
  const connectWithUrl = useReaderStore((s) => s.connectWithUrl);
  const clearError = useReaderStore((s) => s.clearError);

  const scrollRef = useRef<HTMLDivElement | null>(null);
  const pinnedRef = useRef(true);
  const prevLineCountRef = useRef(0);
  const [autoScrollPaused, setAutoScrollPaused] = useState(false);
  const [unreadCount, setUnreadCount] = useState(0);

  useEffect(() => {
    void bootstrap();

    let active = true;
    const unlisteners: Array<() => void> = [];

    void Promise.all([
      engine.error(msg => useReaderStore.setState({engineFailure: msg})),
      events.onTexthookStatusChanged(setWsStatus),
      events.onReaderLineReceived(appendLine),
      events.onTelemetryUpdated(setTelemetry),
      events.onSettingsUpdated(setSettings),
      events.onSessionUpdated(() => {
        void refreshVns();
      }),
    ]).then((fns) => {
      if (!active) {
        for (const unlisten of fns) unlisten();
      } else {
        unlisteners.push(...fns);
      }
    });

    return () => {
      active = false;
      for (const unlisten of unlisteners) unlisten();
    };
  }, [appendLine, bootstrap, refreshVns, setSettings, setTelemetry, setWsStatus]);

  const scrollToBottom = useCallback((smooth = false) => {
    const el = scrollRef.current;
    if (!el) return;
    pinnedRef.current = true;
    setAutoScrollPaused(false);
    setUnreadCount(0);
    el.scrollTo({ top: el.scrollHeight, behavior: smooth ? "smooth" : "auto" });
  }, []);

  // Smart auto-scroll when new lines arrive.
  useLayoutEffect(() => {
    const delta = lines.length - prevLineCountRef.current;
    prevLineCountRef.current = lines.length;

    if (pinnedRef.current) {
      const el = scrollRef.current;
      if (el) el.scrollTop = el.scrollHeight;
    } else if (delta > 0) {
      setUnreadCount((c) => c + delta);
    }
  }, [lines]);

  const handleScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    const atBottom = distanceFromBottom <= AUTO_SCROLL_THRESHOLD_PX;
    pinnedRef.current = atBottom;
    setAutoScrollPaused(!atBottom);
    if (atBottom) {
      setUnreadCount(0);
    }
  };

  const fontStack =
    READER_FONT_STACKS[settings.readerFontFamily]?.css ??
    READER_FONT_STACKS.sans!.css;

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-ink-950 text-washi-100">
      <ReaderToolbar />
      {dict.popup}
      {dict.error && (
        <button type="button" onClick={dict.close} className="text-xs text-rose-300">
          {dict.error} ×
        </button>
      )}
      <TelemetryHud />
      {telemetry.sessionId != null && <DialoguePanel key={telemetry.sessionId} sessionId={telemetry.sessionId} />}
      {telemetry.source === "launcher" && telemetry.linesRead === 0 && lines.length > 0 && (
        <TextEngine mode="reader" executable={executable} connected={connected} gameId={telemetry.vnId}/>
      )}

      {(failure || restarting) && (
        <section role="alert" className="max-h-[40vh] shrink-0 overflow-y-auto border-b border-amber-500/25 bg-amber-950/25 p-3 text-xs leading-relaxed text-washi-100">
          <div className="mx-auto max-w-2xl space-y-2">
            <div className="flex items-start justify-between gap-3">
              <p>{failure ? engineMessage(failure) : t("engine.trying")}</p>
              {failure && <button type="button" aria-label={t("common.dismissError")} onClick={() => useReaderStore.setState({engineFailure:null})}><X size={16}/></button>}
            </div>
            {failure && <>
              <details>
                <summary className="cursor-pointer text-amber-soft">{t("reader.waitingTechDetails")}</summary>
                <pre className="my-2 rounded-lg bg-ink-950 p-3 text-[11px] whitespace-pre-wrap [overflow-wrap:anywhere]">{failure.includes("\n") ? failure.slice(failure.indexOf("\n")+1) : wsStatus.message || wsStatus.url}</pre>
              </details>
              <div className="flex flex-wrap gap-2">
                {telemetry.source === "launcher" && <button type="button" onClick={() => void restartEngine()} className="rounded-lg bg-amber-soft px-3 py-2 font-semibold text-ink-950">{t("engine.retry")}</button>}
                <button type="button" className="rounded-lg border border-white/15 px-3 py-2" onClick={async () => {
                  try { await navigator.clipboard.writeText([failure, wsStatus.url, wsStatus.message].filter(Boolean).join("\n")); setCopyState("common.copied"); }
                  catch { setCopyState("common.copyFailed"); }
                }}>{t(copyState ?? "engine.copyReport")}</button>
              </div>
            </>}
          </div>
        </section>
      )}
      {errorMessage && (
        <div className="flex shrink-0 items-center justify-between gap-2 border-b border-rose-500/30 bg-rose-950/45 px-3.5 py-2 text-xs text-rose-200">
          <span className="break-words">{errorMessage}</span>
          <button
            type="button"
            onClick={clearError}
            aria-label={t("common.dismissError")}
            className="rounded p-0.5 text-rose-200/80 hover:bg-white/10 hover:text-white"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {/* Text stream */}
      <div className="relative flex-1 overflow-hidden">
        <main
          ref={scrollRef}
          onScroll={handleScroll}
          className="h-full overflow-y-auto px-3 py-4"
        >
          {bootstrapping ? (
            <div className="space-y-3 px-2">
              {Array.from({ length: 5 }).map((_, i) => (
                <div key={i} className="space-y-2 rounded-xl bg-ink-900/50 p-3">
                  <div className="h-4 w-5/6 animate-pulse rounded bg-ink-800" />
                  <div className="h-4 w-2/3 animate-pulse rounded bg-ink-800" />
                </div>
              ))}
            </div>
          ) : lines.length === 0 ? (
            <div className="flex min-h-full flex-col items-center justify-center px-5 py-4 text-center">
              <div className="flex h-12 w-12 items-center justify-center rounded-2xl border border-amber-accent/25 bg-ink-900 text-amber-soft">
                <Radio className="h-5 w-5" />
              </div>
              <p className="mt-3.5 text-[11px] font-medium tracking-[0.18em] text-amber-soft/80 uppercase">
                Kotozumi Reader
              </p>
              <h2 className="mt-1 text-sm font-semibold text-washi-100">
                {t(connected ? "reader.waitingTitle" : "engine.awaiting")}
              </h2>
              <p className="mt-1.5 max-w-xs text-xs leading-relaxed text-washi-500">
                {t(connected ? "reader.waitingFriendlyDesc" : "engine.offlineHint")}
              </p>
              <TextEngine mode="reader" executable={executable} connected={connected} gameId={telemetry.source === "launcher" ? telemetry.vnId : null} />
              <code className="mt-2 max-w-full break-all rounded-lg border border-white/[0.07] bg-ink-900 px-2 py-0.5 font-mono text-[11px] text-washi-300">
                {wsStatus.url}
              </code>

              {/* Action 1: Jump straight to Step 2 of the Onboarding guide */}
              <button
                type="button"
                onClick={() => void api.openOnboardingGuide(2)}
                className="mt-4 inline-flex items-center gap-1.5 rounded-xl bg-amber-accent px-3.5 py-2 text-xs font-semibold text-ink-950 shadow-md shadow-amber-accent/20 transition-colors hover:bg-amber-soft"
              >
                <BookOpenCheck className="h-3.5 w-3.5" />
                <span>{t("reader.howToConnectBtn")}</span>
              </button>

              <details className="mt-4 w-full max-w-xs text-xs text-washi-300">
                <summary className="cursor-pointer">{t("engine.advanced")}</summary>
              {/* Action 2: Quick WebSocket preset switcher without leaving the Reader */}
              <div className="mt-4 w-full max-w-xs rounded-xl border border-white/[0.07] bg-ink-900/80 p-3 text-left">
                <p className="text-[11px] font-medium text-washi-300">
                  {t("reader.quickPresetLabel")}
                </p>
                <div className="mt-2 flex flex-col gap-1.5">
                  {WS_PRESETS.map((preset) => {
                    const active = detectWsPreset(wsStatus.url) === preset.id;
                    return (
                      <button
                        key={preset.id}
                        type="button"
                        onClick={() => void connectWithUrl(preset.url)}
                        className={`flex flex-col rounded-lg border px-2.5 py-1.5 text-left transition-colors ${
                          active
                            ? "border-amber-accent/55 bg-amber-accent/12 text-amber-soft"
                            : "border-white/[0.08] bg-ink-950/70 text-washi-300 hover:border-white/20 hover:text-washi-100"
                        }`}
                      >
                        <span className="text-[11px] font-medium">{t(preset.labelKey)}</span>
                        <span className="truncate font-mono text-[10px] opacity-75">
                          {preset.url}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </div>

              </details>
              {/* Collapsible raw technical details */}
              {wsStatus.message && (
                <details className="mt-3 w-full max-w-xs rounded-xl border border-white/[0.07] bg-ink-900/60 px-3 py-2 text-left">
                  <summary className="flex cursor-pointer list-none items-center justify-between text-[11px] font-medium text-washi-500 hover:text-washi-300">
                    <span>{t("reader.waitingTechDetails")}</span>
                    <ChevronDown className="h-3.5 w-3.5" />
                  </summary>
                  <p className="mt-2 break-all font-mono text-[10px] leading-relaxed text-amber-200/85">
                    {wsStatus.message}
                  </p>
                </details>
              )}
            </div>
          ) : (
            <div className="space-y-1.5 pb-6">
              {lines.map((line) => (
                <ReaderLineItem
                  key={line.key}
                  line={line}
                  onHover={dict.hover}
                  highlight={
                    dict.result?.key === line.key
                      ? { start: dict.result.start, length: dict.length }
                      : undefined
                  }
                  fontSize={settings.readerFontSize}
                  lineHeight={settings.readerLineHeight}
                  fontFamily={fontStack}
                  onDelete={deleteLine}
                />
              ))}
            </div>
          )}
        </main>

        {/* Jump to bottom pill when user scrolled up */}
        {autoScrollPaused && (
          <button
            type="button"
            onClick={() => scrollToBottom(true)}
            className="absolute bottom-4 left-1/2 z-20 flex -translate-x-1/2 items-center gap-1.5 rounded-full border border-amber-accent/45 bg-ink-900/95 px-3.5 py-1.5 text-xs font-medium text-amber-soft shadow-xl shadow-black/60 backdrop-blur-md transition-colors hover:bg-ink-800"
          >
            <ArrowDown className="h-3.5 w-3.5" />
            <span>{t("reader.jumpToBottom")}</span>
            {unreadCount > 0 && (
              <span className="rounded-full bg-amber-accent px-1.5 py-0.2 font-mono text-[10px] font-bold text-ink-950">
                +{unreadCount}
              </span>
            )}
          </button>
        )}
      </div>
    </div>
  );
}
