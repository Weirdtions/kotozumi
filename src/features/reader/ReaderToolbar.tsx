import { engine, engineMessage, toAppError } from "../../lib/tauri";
import { RotateCcw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { History, Pin, Plug, PlugZap, RefreshCw, Type, Unplug } from "lucide-react";

import { DarkSelect } from "../../components/DarkSelect";
import { useI18n, type TranslationKey } from "../../i18n";
import type { TexthookStatus } from "../../types/models";
import { CaptureControls } from "./CaptureControls";
import { useReaderStore } from "./useReaderStore";

const STATUS_META: Record<
  TexthookStatus,
  { dot: string; labelKey: TranslationKey; badge: string }
> = {
  connected: {
    dot: "bg-emerald-400",
    labelKey: "reader.ws.connected",
    badge: "border-emerald-500/35 bg-emerald-950/50 text-emerald-300",
  },
  connecting: {
    dot: "bg-amber-400 animate-pulse",
    labelKey: "reader.ws.connecting",
    badge: "border-amber-500/35 bg-amber-950/50 text-amber-300",
  },
  error: {
    dot: "bg-rose-400 animate-pulse",
    labelKey: "reader.ws.error",
    badge: "border-rose-500/35 bg-rose-950/50 text-rose-300",
  },
  disconnected: {
    dot: "bg-washi-500",
    labelKey: "reader.ws.disconnected",
    badge: "border-white/10 bg-ink-850 text-washi-300",
  },
};

export const READER_FONT_STACKS: Record<string, { labelKey: TranslationKey; css: string }> = {
  sans: {
    labelKey: "reader.font.sans",
    css: '"Noto Sans JP", "Hiragino Kaku Gothic ProN", "Yu Gothic UI", "Meiryo", sans-serif',
  },
  serif: {
    labelKey: "reader.font.serif",
    css: '"Noto Serif JP", "Hiragino Mincho ProN", "Yu Mincho", "MS PMincho", serif',
  },
  mono: {
    labelKey: "reader.font.mono",
    css: '"BIZ UDGothic", "JetBrains Mono", "Noto Sans Mono CJK JP", ui-monospace, monospace',
  },
};

export function ReaderToolbar() {
  const { t } = useI18n();
  const [restarting, setRestarting] = useState(false);
  const wsStatus = useReaderStore((s) => s.wsStatus);
  const telemetry = useReaderStore((s) => s.telemetry);
  const vns = useReaderStore((s) => s.vns);
  const settings = useReaderStore((s) => s.settings);
  const loadingHistory = useReaderStore((s) => s.loadingHistory);

  const toggleConnection = useReaderStore((s) => s.toggleConnection);
  const reconnect = useReaderStore((s) => s.reconnect);
  const bindSession = useReaderStore((s) => s.bindSession);
  const loadHistory = useReaderStore((s) => s.loadHistory);
  const toggleAlwaysOnTop = useReaderStore((s) => s.toggleAlwaysOnTop);
  const updateTypography = useReaderStore((s) => s.updateTypography);

  const [typoOpen, setTypoOpen] = useState(false);
  const popoverRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!typoOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (popoverRef.current && !popoverRef.current.contains(e.target as Node)) {
        setTypoOpen(false);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    return () => window.removeEventListener("mousedown", onPointerDown);
  }, [typoOpen]);

  const meta = STATUS_META[wsStatus.status];
  const isConnectedOrActive = wsStatus.status !== "disconnected";

  return (
    <header className="relative shrink-0 border-b border-white/[0.07] bg-ink-900/95 px-3 py-2.5">
      <div className="flex items-center gap-2">
        {/* WebSocket connection toggle */}
        <button
          type="button"
          onClick={() => void toggleConnection()}
          title={
            wsStatus.message
              ? `${wsStatus.url} — ${wsStatus.message}`
              : t(
                  isConnectedOrActive
                    ? "reader.ws.clickToDisconnect"
                    : "reader.ws.clickToConnect",
                  { url: wsStatus.url },
                )
          }
          className={`flex shrink-0 items-center gap-1.5 rounded-lg border px-2 py-1.5 text-[11px] font-medium transition-colors hover:brightness-110 ${meta.badge}`}
        >
          <span className={`h-1.5 w-1.5 rounded-full ${meta.dot}`} />
          {wsStatus.status === "connected" ? (
            <PlugZap className="h-3 w-3" />
          ) : wsStatus.status === "disconnected" ? (
            <Unplug className="h-3 w-3" />
          ) : (
            <Plug className="h-3 w-3" />
          )}
          <span className="hidden min-[390px]:inline">{t(meta.labelKey)}</span>
        </button>

        {telemetry.source === "launcher" && telemetry.vnId !== null && <button
          type="button" title={t("engine.retry")} aria-label={t("engine.retry")}
          className="shrink-0 rounded-lg border border-white/10 bg-ink-850 p-1.5 text-amber-soft disabled:opacity-50"
          disabled={restarting} onClick={() => {
            setRestarting(true);
            void engine.restart(telemetry.vnId!).catch(e => useReaderStore.setState({errorMessage: engineMessage(toAppError(e).message)}))
              .finally(() => setRestarting(false));
          }}><RotateCcw size={14} className={restarting ? "animate-spin" : ""}/></button>}
        {/* Force reconnect */}
        <button
          type="button"
          onClick={() => void reconnect()}
          title={t("reader.ws.reconnectTip", { url: wsStatus.url })}
          aria-label={t("reader.ws.reconnectAria")}
          className="shrink-0 rounded-lg border border-white/10 bg-ink-850 p-1.5 text-washi-300 transition-colors hover:border-white/20 hover:text-washi-100"
        >
          <RefreshCw
            className={`h-3.5 w-3.5 ${wsStatus.status === "connecting" ? "animate-spin text-amber-soft" : ""}`}
          />
        </button>

        {/* Active VN session selector (custom dark select for WebKitGTK consistency) */}
        <DarkSelect
          ariaLabel={t("reader.sessionSelectAria")}
          value={telemetry.vnId !== null ? String(telemetry.vnId) : ""}
          onChange={(raw) => void bindSession(raw ? Number(raw) : null)}
          className="flex-1"
          options={[
            { value: "", label: t("reader.unboundOption"), muted: true },
            ...vns.map((vn) => ({ value: String(vn.id), label: vn.title })),
          ]}
        />

        {/* Load last 200 lines from SQLite */}
        <button
          type="button"
          disabled={loadingHistory}
          onClick={() => void loadHistory(200)}
          title={t("reader.loadHistoryTip")}
          aria-label={t("reader.loadHistoryAria")}
          className="shrink-0 rounded-lg border border-white/10 bg-ink-850 p-1.5 text-washi-300 transition-colors hover:border-white/20 hover:text-washi-100 disabled:opacity-45"
        >
          <History className={`h-3.5 w-3.5 ${loadingHistory ? "animate-spin text-amber-soft" : ""}`} />
        </button>

        {/* Typography popover toggle */}
        <div ref={popoverRef} className="relative shrink-0">
          <button
            type="button"
            onClick={() => setTypoOpen((o) => !o)}
            title={t("reader.typographyTip")}
            aria-label={t("reader.typographyAria")}
            className={`rounded-lg border p-1.5 transition-colors ${
              typoOpen
                ? "border-amber-accent/50 bg-amber-accent/15 text-amber-soft"
                : "border-white/10 bg-ink-850 text-washi-300 hover:border-white/20 hover:text-washi-100"
            }`}
          >
            <Type className="h-3.5 w-3.5" />
          </button>

          {typoOpen && (
            <div className="absolute right-0 z-40 mt-2 w-64 space-y-3.5 rounded-xl border border-white/12 bg-ink-850 p-3.5 shadow-2xl shadow-black/70">
              <div className="space-y-1.5">
                <div className="flex items-center justify-between text-[11px]">
                  <span className="font-medium text-washi-300">{t("reader.fontSize")}</span>
                  <span className="font-mono text-amber-soft">{settings.readerFontSize}px</span>
                </div>
                <input
                  type="range"
                  min={12}
                  max={40}
                  step={1}
                  value={settings.readerFontSize}
                  onChange={(e) => void updateTypography({ readerFontSize: Number(e.target.value) })}
                  className="w-full accent-amber-500"
                />
              </div>

              <div className="space-y-1.5">
                <div className="flex items-center justify-between text-[11px]">
                  <span className="font-medium text-washi-300">{t("reader.lineHeight")}</span>
                  <span className="font-mono text-amber-soft">{settings.readerLineHeight.toFixed(2)}</span>
                </div>
                <input
                  type="range"
                  min={1.2}
                  max={2.4}
                  step={0.05}
                  value={settings.readerLineHeight}
                  onChange={(e) =>
                    void updateTypography({ readerLineHeight: Number(e.target.value) })
                  }
                  className="w-full accent-amber-500"
                />
              </div>

              <div className="space-y-1.5">
                <span className="block text-[11px] font-medium text-washi-300">
                  {t("reader.fontFamily")}
                </span>
                <div className="grid grid-cols-1 gap-1">
                  {Object.entries(READER_FONT_STACKS).map(([key, info]) => (
                    <button
                      key={key}
                      type="button"
                      onClick={() => void updateTypography({ readerFontFamily: key })}
                      style={{ fontFamily: info.css }}
                      className={`flex items-center justify-between rounded-lg border px-2.5 py-1.5 text-left text-xs transition-colors ${
                        settings.readerFontFamily === key
                          ? "border-amber-accent/55 bg-amber-accent/15 text-amber-soft"
                          : "border-white/[0.08] bg-ink-900 text-washi-300 hover:border-white/20"
                      }`}
                    >
                      <span>{t(info.labelKey)}</span>
                      <span className="text-[11px] opacity-80">言積み</span>
                    </button>
                  ))}
                </div>
              </div>
            </div>
          )}
        </div>

        {/* Always on top toggle */}
        <button
          type="button"
          onClick={() => void toggleAlwaysOnTop()}
          title={
            settings.readerAlwaysOnTop
              ? t("reader.alwaysOnTopDisable")
              : t("reader.alwaysOnTopEnable")
          }
          aria-label={t("reader.alwaysOnTopAria")}
          className={`shrink-0 rounded-lg border p-1.5 transition-colors ${
            settings.readerAlwaysOnTop
              ? "border-amber-accent/55 bg-amber-accent/20 text-amber-soft"
              : "border-white/10 bg-ink-850 text-washi-300 hover:border-white/20 hover:text-washi-100"
          }`}
        >
          <Pin className="h-3.5 w-3.5" />
        </button>
      </div>
      <CaptureControls />
    </header>
  );
}
