import { HaruhiPanel } from "./HaruhiPanel";
import { MiningQueue } from "./MiningQueue";
import { DialoguePanel } from "./DialoguePanel";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { ArrowDown, ScanText, X } from "lucide-react";

import { useI18n } from "../../i18n";
import { dictionary, events } from "../../lib/tauri";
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
  const [ocrSession, setOcrSession] = useState<number | null>(null);
  const auto = telemetry.sessionId != null && ocrSession === telemetry.sessionId;
  const dict = useDictionary(lines);
  const [vocabularyVersion, refreshVocabulary] = useState(0);
  useEffect(() => {
    const listener = dictionary.onWords(() => refreshVocabulary(v => v + 1));
    return () => { void listener.then(stop => stop()); };
  }, []);
  const settings = useReaderStore((s) => s.settings);
  const bootstrapping = useReaderStore((s) => s.bootstrapping);
  const errorMessage = useReaderStore((s) => s.errorMessage);

  const bootstrap = useReaderStore((s) => s.bootstrap);
  const refreshVns = useReaderStore((s) => s.refreshVns);
  const appendLine = useReaderStore((s) => s.appendLine);
  const deleteLine = useReaderStore((s) => s.deleteLine);
  const setSettings = useReaderStore((s) => s.setSettings);
  const setWsStatus = useReaderStore((s) => s.setWsStatus);
  const setTelemetry = useReaderStore((s) => s.setTelemetry);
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
      <ReaderToolbar auto={auto} />
      {dict.popup}
      {dict.error && (
        <button type="button" onClick={dict.close} className="text-xs text-rose-300">
          {dict.error} ×
        </button>
      )}
      <TelemetryHud />
      {telemetry.vnId != null && (
        <HaruhiPanel key={telemetry.vnId} vnId={telemetry.vnId} vocabularyVersion={vocabularyVersion} />
      )}
      <MiningQueue />
      {telemetry.sessionId != null && <DialoguePanel key={telemetry.sessionId} sessionId={telemetry.sessionId} onMode={setOcrSession} />}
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
              <ScanText className="mb-3 h-8 w-8 text-amber-soft" />
              <h2 className="text-base font-semibold">{t(auto ? "ocr.wait" : "ocr.title")}</h2>
              <p className="mt-2 max-w-xs text-sm leading-relaxed text-washi-300">
                {t(!telemetry.sessionId ? "ocr.choose" : auto ? "ocr.help" : "ocr.manual")}
              </p>
            </div>
          ) : (
            <div className="space-y-1.5 pb-6">
              {lines.map((line) => (
                <ReaderLineItem
                  vocabularyVersion={vocabularyVersion}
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
