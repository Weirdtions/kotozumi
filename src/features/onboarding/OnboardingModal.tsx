import { TextEngine } from "../../components/TextEngine";
import { useEffect, useMemo, useState, type FormEvent } from "react";
import {
  ArrowLeft,
  ArrowRight,
  BookOpen,
  Check,
  CheckCircle2,
  Cloud,
  Copy,
  Download,
  Gamepad2,
  HardDrive,
  KeyRound,
  Layers,
  Loader2,
  PlugZap,
  Radio,
  Sparkles,
  Upload,
  Wifi,
  X,
  XCircle,
} from "lucide-react";

import { DarkSelect } from "../../components/DarkSelect";
import { useI18n } from "../../i18n";
import { api, dictionary, engine, mining, toAppError } from "../../lib/tauri";
import { detectWsPreset, WS_PRESETS, type WsPresetId } from "../../lib/wsPresets";
import { useLibraryStore } from "../../store/useLibraryStore";
import type {
  DictionaryStatus,
  MiningSettings,
  TexthookProbeResult,
} from "../../types/models";
import { useDictionary } from "../reader/DictionaryPopup";
import type { ReaderLine } from "../reader/useReaderStore";
import { SyncSettings } from "../settings/SyncSettings";

const TOTAL_STEPS = 5;
const CURRENT_ONBOARDING_VERSION = 1;

interface OnboardingModalProps {
  open: boolean;
  initialStep?: number;
  onClose: () => void;
}

const LINUX_COMMANDS = [
  {
    id: "protontricks",
    labelKey: "onboarding.step2.cmdProtontricks" as const,
    cmd: "protontricks-launch --appid <STEAM_APPID> /path/to/LunaTranslator.exe",
  },
  {
    id: "wine",
    labelKey: "onboarding.step2.cmdWine" as const,
    cmd: 'WINEPREFIX="$HOME/.wine-vn" LANG=ja_JP.UTF-8 wine /path/to/LunaTranslator.exe',
  },
];

export function OnboardingModal({ open, initialStep = 1, onClose }: OnboardingModalProps) {
  const { t } = useI18n();
  const platform = useLibraryStore((s) => s.platform);
  const settings = useLibraryStore((s) => s.settings);
  const keyStatus = useLibraryStore((s) => s.keyStatus);
  const saveSettings = useLibraryStore((s) => s.saveSettings);
  const saveJitenKey = useLibraryStore((s) => s.saveJitenKey);

  const [step, setStep] = useState(initialStep);
  const [finishing, setFinishing] = useState(false);

  // Step 2: Texthooker OS tab, presets & live probe
  const [osTab, setOsTab] = useState<"linux" | "windows">(
    platform?.usesCompatLayer ? "linux" : "windows",
  );
  const [wsUrl, setWsUrl] = useState(settings.texthookWsUrl);
  const [wsPreset, setWsPreset] = useState<WsPresetId>(() =>
    detectWsPreset(settings.texthookWsUrl),
  );
  const [probeBusy, setProbeBusy] = useState(false);
  const [probeResult, setProbeResult] = useState<TexthookProbeResult | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);

  // Step 3: Dictionary, Jiten & live Shift+Hover sandbox
  const [dictStatus, setDictStatus] = useState<DictionaryStatus | null>(null);
  const [dictBusy, setDictBusy] = useState<string | null>(null);
  const [dictProgress, setDictProgress] = useState(0);
  const [dictMessage, setDictMessage] = useState<string | null>(null);
  const [jitenKeyInput, setJitenKeyInput] = useState("");
  const [jitenKeyBusy, setJitenKeyBusy] = useState(false);
  const [jitenKeyError, setJitenKeyError] = useState<string | null>(null);

  // Step 4: AnkiConnect verification & quick deck/model picker
  const [ankiUrl, setAnkiUrl] = useState("http://127.0.0.1:8765");
  const [ankiBusy, setAnkiBusy] = useState(false);
  const [ankiInfo, setAnkiInfo] = useState<{ version: number; decks: string[]; models: string[] } | null>(
    null,
  );
  const [ankiError, setAnkiError] = useState<string | null>(null);
  const [miningCfg, setMiningCfg] = useState<MiningSettings | null>(null);
  const [savingAnki, setSavingAnki] = useState(false);
  const [ankiSaved, setAnkiSaved] = useState(false);

  const sampleSentence = t("onboarding.step3.sandboxSentence");
  const sampleLines = useMemo<ReaderLine[]>(
    () => [
      {
        key: "onboarding-sandbox",
        id: 0,
        vnId: null,
        sessionId: null,
        content: sampleSentence,
        charCount: sampleSentence.length,
        capturedAt: new Date().toISOString(),
      },
    ],
    [sampleSentence],
  );
  const dict = useDictionary(sampleLines);

  useEffect(() => {
    if (!open) return;
    setStep(Math.min(TOTAL_STEPS, Math.max(1, initialStep)));
    setOsTab(platform?.usesCompatLayer ? "linux" : "windows");
    setWsUrl(settings.texthookWsUrl);
    setWsPreset(detectWsPreset(settings.texthookWsUrl));
    setProbeResult(null);
    setAnkiSaved(false);
    void dictionary.status().then(setDictStatus).catch(() => {});
    void dictionary
      .preferences()
      .then((p) => {
        if (p.url) setAnkiUrl(p.url);
      })
      .catch(() => {});
    void mining.settings().then(setMiningCfg).catch(() => {});
  }, [open, initialStep, platform?.usesCompatLayer]);

  useEffect(() => {
    setWsUrl(settings.texthookWsUrl);
    setWsPreset(detectWsPreset(settings.texthookWsUrl));
  }, [settings.texthookWsUrl]);

  useEffect(() => {
    if (!open) return;
    const unlisten = dictionary.onProgress((pct) => setDictProgress(pct));
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [open]);

  // Dismiss any open lookup popup when leaving Step 3 or closing modal.
  useEffect(() => {
    if (!open || step !== 3) {
      dict.close();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, step]);

  if (!open) return null;

  const completeAndClose = async () => {
    setFinishing(true);
    try {
      const cleanUrl = wsUrl.trim() || settings.texthookWsUrl;
      await saveSettings({
        ...settings,
        texthookWsUrl: cleanUrl.startsWith("ws://") ? cleanUrl : settings.texthookWsUrl,
        onboardingCompleted: true,
        onboardingVersion: CURRENT_ONBOARDING_VERSION,
      });
    } catch {
      // Even if saving fails, allow user to close the modal.
    } finally {
      setFinishing(false);
      onClose();
    }
  };

  const handleSelectPreset = async (presetId: WsPresetId) => {
    // Picking an external preset opts out of the managed service on the next launch.
    const current = await engine.status();
    if (current.enabled) await engine.configure(false, current.port);
    setWsPreset(presetId);
    setProbeResult(null);
    if (presetId === "custom") return;
    const found = WS_PRESETS.find((p) => p.id === presetId);
    if (!found) return;
    setWsUrl(found.url);
    try {
      await saveSettings({ ...settings, texthookWsUrl: found.url });
    } catch {
      // Non-fatal
    }
  };

  const handleProbeConnection = async () => {
    const targetUrl = wsUrl.trim();
    setProbeBusy(true);
    setProbeResult(null);
    try {
      if (targetUrl.startsWith("ws://") && targetUrl !== settings.texthookWsUrl) {
        await saveSettings({ ...settings, texthookWsUrl: targetUrl }).catch(() => {});
      }
      const res = await api.testTexthookConnection(targetUrl);
      setProbeResult(res);
    } finally {
      setProbeBusy(false);
    }
  };

  const copyCommand = async (id: string, text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedId(id);
      window.setTimeout(() => setCopiedId((cur) => (cur === id ? null : cur)), 1800);
    } catch {
      // Clipboard unavailable.
    }
  };

  const handleImportDictZip = async () => {
    const path = await dictionary.select(false);
    if (typeof path !== "string") return;
    setDictBusy(t("settings.dict.busyImport"));
    setDictProgress(0);
    setDictMessage(null);
    try {
      const count = await dictionary.install(path);
      const next = await dictionary.status();
      setDictStatus(next);
      setDictMessage(t("settings.dict.rowsProcessed", { count }));
    } catch (err) {
      setDictMessage(toAppError(err).message);
    } finally {
      setDictBusy(null);
    }
  };

  const handleDownloadFrequencies = async () => {
    setDictBusy(t("settings.dict.busyFreq"));
    setDictProgress(0);
    setDictMessage(null);
    try {
      const count = await dictionary.ranks(null, false);
      const next = await dictionary.status();
      setDictStatus(next);
      setDictMessage(t("settings.dict.rowsProcessed", { count }));
    } catch (err) {
      setDictMessage(toAppError(err).message);
    } finally {
      setDictBusy(null);
    }
  };

  const handleSaveJitenKey = async (e: FormEvent) => {
    e.preventDefault();
    const trimmed = jitenKeyInput.trim();
    if (!trimmed) return;
    setJitenKeyBusy(true);
    setJitenKeyError(null);
    try {
      await saveJitenKey(trimmed);
      setJitenKeyInput("");
    } catch (err) {
      setJitenKeyError(toAppError(err).message);
    } finally {
      setJitenKeyBusy(false);
    }
  };

  const handleCheckAnki = async () => {
    setAnkiBusy(true);
    setAnkiError(null);
    setAnkiInfo(null);
    try {
      const [version, decks, modelsMap] = await Promise.all([
        dictionary.ping(ankiUrl),
        dictionary.decks(ankiUrl),
        dictionary.models(ankiUrl),
      ]);
      setAnkiInfo({ version, decks, models: Object.keys(modelsMap) });
    } catch {
      setAnkiError(t("onboarding.step4.ankiOffline"));
    } finally {
      setAnkiBusy(false);
    }
  };

  const handleSaveAnkiChoice = async (patch: Partial<Pick<MiningSettings, "deck" | "model">>) => {
    if (!miningCfg) return;
    const next = { ...miningCfg, ...patch };
    setMiningCfg(next);
    setSavingAnki(true);
    setAnkiSaved(false);
    try {
      await mining.save(next);
      setAnkiSaved(true);
    } catch (err) {
      setAnkiError(toAppError(err).message);
    } finally {
      setSavingAnki(false);
    }
  };

  const navLabels = [
    t("onboarding.step1.nav"),
    t("onboarding.step2.nav"),
    t("onboarding.step3.nav"),
    t("onboarding.step4.nav"),
    t("onboarding.step5.nav"),
  ];

  const hasDictionary = Boolean(dictStatus && dictStatus.sources.length > 0);
  const highlight =
    dict.result?.key === "onboarding-sandbox"
      ? { start: dict.result.start, length: dict.length }
      : undefined;

  const renderSandboxSentence = () => {
    if (!highlight || highlight.length <= 0) return sampleSentence;
    const chars = Array.from(sampleSentence);
    const before = chars.slice(0, highlight.start).join("");
    const active = chars.slice(highlight.start, highlight.start + highlight.length).join("");
    const after = chars.slice(highlight.start + highlight.length).join("");
    return (
      <>
        {before}
        <mark className="rounded bg-amber-accent/30 px-0.5 text-washi-100">{active}</mark>
        {after}
      </>
    );
  };

  return (
    <>
      <div
        role="dialog"
        aria-modal="true"
        className="fixed inset-0 z-40 flex items-center justify-center bg-black/80 p-4 backdrop-blur-xs"
      >
        <div className="flex max-h-[90vh] w-full max-w-3xl flex-col overflow-hidden rounded-2xl border border-white/12 bg-ink-850 shadow-2xl shadow-black/80">
          {/* Header & Step Progress */}
          <div className="shrink-0 border-b border-white/[0.07] bg-ink-900/80 px-6 py-4">
            <div className="flex items-center justify-between gap-3">
              <div>
                <p className="text-[11px] font-medium tracking-[0.16em] text-amber-soft uppercase">
                  {t("onboarding.badge")} · {t("onboarding.stepOf", { current: step, total: TOTAL_STEPS })}
                </p>
                <h2 className="mt-1 text-base font-semibold text-washi-100">
                  {step === 1 && t("onboarding.step1.title")}
                  {step === 2 && t("onboarding.step2.title")}
                  {step === 3 && t("onboarding.step3.title")}
                  {step === 4 && t("onboarding.step4.title")}
                  {step === 5 && t("onboarding.step5.title")}
                </h2>
              </div>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={finishing}
                  onClick={() => void completeAndClose()}
                  className="rounded-lg px-2.5 py-1.5 text-xs font-medium text-washi-400 transition-colors hover:bg-white/10 hover:text-washi-100"
                >
                  {t("onboarding.skip")}
                </button>
                <button
                  type="button"
                  disabled={finishing}
                  onClick={() => void completeAndClose()}
                  aria-label={t("vnModal.closeAria")}
                  className="rounded-lg p-1.5 text-washi-500 hover:bg-white/10 hover:text-washi-100"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>
            </div>

            {/* Clickable 5-step pills */}
            <div className="mt-3.5 grid grid-cols-5 gap-1.5">
              {navLabels.map((label, idx) => {
                const num = idx + 1;
                const active = num === step;
                const passed = num < step;
                return (
                  <button
                    key={num}
                    type="button"
                    onClick={() => setStep(num)}
                    className={`flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-left text-[11px] font-medium transition-colors ${
                      active
                        ? "border-amber-accent/60 bg-amber-accent/15 text-amber-soft"
                        : passed
                          ? "border-emerald-500/25 bg-emerald-950/30 text-emerald-300/90 hover:border-emerald-500/40"
                          : "border-white/[0.07] bg-ink-950/60 text-washi-500 hover:border-white/15 hover:text-washi-300"
                    }`}
                  >
                    <span className="font-mono text-[10px] opacity-80">{num}.</span>
                    <span className="truncate">{label}</span>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Scrollable step content */}
          <div className="flex-1 overflow-y-auto px-6 py-5">
            {/* STEP 1 — Visual flow & local WebSocket explanation */}
            {step === 1 && (
              <div className="space-y-5">
                <p className="text-xs text-washi-300">{t("onboarding.step1.subtitle")}</p>

                {/* 4-node horizontal flow diagram */}
                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-7 sm:items-center">
                  {[
                    {
                      icon: Gamepad2,
                      title: t("onboarding.step1.nodeVn"),
                      sub: t("onboarding.step1.nodeVnSub"),
                      accent: "text-amber-soft bg-amber-accent/15 border-amber-accent/30",
                    },
                    {
                      icon: Radio,
                      title: t("onboarding.step1.nodeHook"),
                      sub: t("onboarding.step1.nodeHookSub"),
                      accent: "text-teal-300 bg-teal-500/15 border-teal-500/30",
                    },
                    {
                      icon: BookOpen,
                      title: t("onboarding.step1.nodeReader"),
                      sub: t("onboarding.step1.nodeReaderSub"),
                      accent: "text-sky-300 bg-sky-500/15 border-sky-500/30",
                    },
                    {
                      icon: Layers,
                      title: t("onboarding.step1.nodeAnki"),
                      sub: t("onboarding.step1.nodeAnkiSub"),
                      accent: "text-emerald-300 bg-emerald-500/15 border-emerald-500/30",
                    },
                  ].map((node, index) => {
                    const Icon = node.icon;
                    return (
                      <div key={node.title} className="contents">
                        <div className="flex flex-col items-center rounded-xl border border-white/[0.08] bg-ink-900/80 p-3 text-center sm:col-span-1">
                          <div
                            className={`flex h-9 w-9 items-center justify-center rounded-xl border ${node.accent}`}
                          >
                            <Icon className="h-4 w-4" />
                          </div>
                          <p className="mt-2 text-xs font-semibold text-washi-100">{node.title}</p>
                          <p className="mt-0.5 text-[10px] leading-snug text-washi-500">{node.sub}</p>
                        </div>
                        {index < 3 && (
                          <div className="hidden items-center justify-center text-washi-500 sm:flex">
                            <ArrowRight className="h-4 w-4" />
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>

                <div className="rounded-2xl border border-white/[0.08] bg-ink-900/70 p-4 space-y-2.5">
                  <div className="flex items-center gap-2 text-xs font-semibold text-amber-soft">
                    <Wifi className="h-4 w-4" />
                    <span>{t("onboarding.step1.wsTitle")}</span>
                  </div>
                  <p className="text-xs leading-relaxed text-washi-300">
                    {t("onboarding.step1.wsExplain")}
                  </p>
                  <p className="text-xs leading-relaxed text-washi-500">
                    {t("onboarding.step1.wsWhy")}
                  </p>
                </div>
              </div>
            )}

            {/* STEP 2 — Texthooker setup (Linux/Windows tabs + presets + live test) */}
            {step === 2 && (
              <div className="space-y-4">
                <TextEngine mode="guide" />
                <details className="space-y-4">
                  <summary className="cursor-pointer py-2 text-xs text-washi-300 hover:text-amber-soft">{t("engine.advanced")}</summary>
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <p className="text-xs text-washi-300">{t("onboarding.step2.subtitle")}</p>
                  <div className="inline-flex rounded-xl border border-white/10 bg-ink-900 p-1">
                    {(["linux", "windows"] as const).map((tab) => (
                      <button
                        key={tab}
                        type="button"
                        onClick={() => setOsTab(tab)}
                        className={`rounded-lg px-3 py-1 text-xs font-medium transition-colors ${
                          osTab === tab
                            ? "bg-amber-accent font-semibold text-ink-950"
                            : "text-washi-300 hover:text-washi-100"
                        }`}
                      >
                        {tab === "linux"
                          ? t("onboarding.step2.tabLinux")
                          : t("onboarding.step2.tabWindows")}
                      </button>
                    ))}
                  </div>
                </div>

                {/* LunaTranslator vs Textractor cards */}
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <div className="rounded-xl border border-amber-accent/35 bg-amber-accent/[0.06] p-3.5">
                    <p className="text-xs font-semibold text-amber-soft">
                      {t("onboarding.step2.recTitle")}
                    </p>
                    <p className="mt-1 text-[11px] leading-relaxed text-washi-300">
                      {t("onboarding.step2.recDesc")}
                    </p>
                  </div>
                  <div className="rounded-xl border border-white/[0.08] bg-ink-900/70 p-3.5">
                    <p className="text-xs font-semibold text-washi-100">
                      {t("onboarding.step2.altTitle")}
                    </p>
                    <p className="mt-1 text-[11px] leading-relaxed text-washi-400">
                      {t("onboarding.step2.altDesc")}
                    </p>
                  </div>
                </div>

                {/* OS-specific instructions */}
                {osTab === "linux" ? (
                  <div className="space-y-3 rounded-xl border border-teal-500/25 bg-teal-950/20 p-4">
                    <div>
                      <p className="text-xs font-semibold text-teal-300">
                        {t("onboarding.step2.linuxRuleTitle")}
                      </p>
                      <p className="mt-1 text-[11px] leading-relaxed text-washi-300">
                        {t("onboarding.step2.linuxRuleDesc")}
                      </p>
                    </div>

                    <div className="space-y-2">
                      {LINUX_COMMANDS.map((item) => (
                        <div
                          key={item.id}
                          className="rounded-lg border border-white/[0.08] bg-ink-950/85 px-3 py-2"
                        >
                          <div className="flex items-center justify-between gap-2">
                            <span className="text-[10px] font-medium text-washi-400">
                              {t(item.labelKey)}
                            </span>
                            <button
                              type="button"
                              onClick={() => void copyCommand(item.id, item.cmd)}
                              className="flex items-center gap-1 rounded px-2 py-0.5 text-[10px] text-washi-300 hover:bg-white/10 hover:text-washi-100"
                            >
                              {copiedId === item.id ? (
                                <>
                                  <Check className="h-3 w-3 text-emerald-400" />
                                  <span className="text-emerald-300">{t("common.copied")}</span>
                                </>
                              ) : (
                                <>
                                  <Copy className="h-3 w-3" />
                                  <span>{t("common.copy")}</span>
                                </>
                              )}
                            </button>
                          </div>
                          <code className="mt-1 block overflow-x-auto font-mono text-[11px] text-amber-soft/95">
                            {item.cmd}
                          </code>
                        </div>
                      ))}

                      <div className="rounded-lg border border-white/[0.08] bg-ink-950/75 px-3 py-2">
                        <span className="text-[10px] font-medium text-washi-400">
                          {t("onboarding.step2.cmdLutris")}
                        </span>
                        <p className="mt-0.5 text-[11px] text-washi-300">
                          {t("onboarding.step2.cmdLutrisBody")}
                        </p>
                      </div>
                    </div>
                  </div>
                ) : (
                  <div className="rounded-xl border border-white/[0.08] bg-ink-900/70 p-4 text-xs leading-relaxed text-washi-300">
                    {t("onboarding.step2.winSteps")}
                  </div>
                )}

                {/* WebSocket preset selector + live probe */}
                <div className="space-y-3 rounded-xl border border-white/[0.08] bg-ink-900/70 p-4">
                  <p className="text-xs font-semibold text-washi-100">
                    {t("onboarding.step2.presetTitle")}
                  </p>
                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                    {WS_PRESETS.map((preset) => (
                      <button
                        key={preset.id}
                        type="button"
                        onClick={() => void handleSelectPreset(preset.id)}
                        className={`rounded-xl border px-3 py-2 text-left transition-colors ${
                          wsPreset === preset.id
                            ? "border-amber-accent/60 bg-amber-accent/12 text-amber-soft"
                            : "border-white/10 bg-ink-950/70 text-washi-300 hover:border-white/20"
                        }`}
                      >
                        <p className="text-xs font-medium">{t(preset.labelKey)}</p>
                        <p className="mt-0.5 truncate font-mono text-[10px] opacity-80">
                          {preset.url}
                        </p>
                      </button>
                    ))}
                    <button
                      type="button"
                      onClick={() => void handleSelectPreset("custom")}
                      className={`rounded-xl border px-3 py-2 text-left transition-colors ${
                        wsPreset === "custom"
                          ? "border-amber-accent/60 bg-amber-accent/12 text-amber-soft"
                          : "border-white/10 bg-ink-950/70 text-washi-300 hover:border-white/20"
                      }`}
                    >
                      <p className="text-xs font-medium">{t("wsPreset.custom")}</p>
                      <p className="mt-0.5 truncate font-mono text-[10px] opacity-75">
                        {wsPreset === "custom" ? wsUrl : "ws://127.0.0.1:…"}
                      </p>
                    </button>
                  </div>

                  {wsPreset === "custom" && (
                    <input
                      type="text"
                      value={wsUrl}
                      onChange={(e) => {
                        setWsUrl(e.target.value);
                        setProbeResult(null);
                      }}
                      placeholder={t("onboarding.step2.customUrlPlaceholder")}
                      className="w-full rounded-xl border border-white/10 bg-ink-950 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                    />
                  )}

                  <div className="flex flex-wrap items-center gap-3 pt-1">
                    <button
                      type="button"
                      disabled={probeBusy}
                      onClick={() => void handleProbeConnection()}
                      className="flex items-center gap-1.5 rounded-xl bg-amber-accent px-4 py-2 text-xs font-semibold text-ink-950 transition-colors hover:bg-amber-soft disabled:opacity-50"
                    >
                      {probeBusy ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      ) : (
                        <PlugZap className="h-3.5 w-3.5" />
                      )}
                      <span>{probeBusy ? t("wsProbe.testing") : t("wsProbe.testNow")}</span>
                    </button>

                    {probeResult && (
                      <div
                        className={`flex flex-1 items-center gap-2 rounded-xl border px-3 py-2 text-xs ${
                          probeResult.status === "connected"
                            ? "border-emerald-500/35 bg-emerald-950/45 text-emerald-300"
                            : "border-amber-500/30 bg-amber-950/30 text-amber-200"
                        }`}
                      >
                        {probeResult.status === "connected" ? (
                          <CheckCircle2 className="h-4 w-4 shrink-0" />
                        ) : (
                          <XCircle className="h-4 w-4 shrink-0 text-amber-soft" />
                        )}
                        <span>
                          {probeResult.status === "connected" &&
                            t("wsProbe.connected", { url: probeResult.url })}
                          {probeResult.status === "refused" &&
                            t("wsProbe.refused", { url: probeResult.url })}
                          {probeResult.status === "timeout" &&
                            t("wsProbe.timeout", { url: probeResult.url })}
                          {probeResult.status === "invalidUrl" && t("wsProbe.invalidUrl")}
                          {probeResult.status === "error" &&
                            t("wsProbe.error", { url: probeResult.url })}
                        </span>
                      </div>
                    )}
                  </div>
                </div>
                </details>
              </div>
            )}

            {/* STEP 3 — Dictionary, Jiten & interactive Shift+Hover sandbox */}
            {step === 3 && (
              <div className="space-y-4">
                <p className="text-xs text-washi-300">{t("onboarding.step3.subtitle")}</p>

                {/* Dictionary importer */}
                <div className="space-y-3 rounded-xl border border-white/[0.08] bg-ink-900/70 p-4">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="text-xs">
                      {hasDictionary ? (
                        <span className="inline-flex items-center gap-1.5 font-medium text-emerald-300">
                          <CheckCircle2 className="h-4 w-4" />
                          {t("onboarding.step3.dictInstalled", {
                            sources: dictStatus!.sources.map(([name]) => name).join(", "),
                          })}
                        </span>
                      ) : (
                        <span className="text-washi-400">{t("onboarding.step3.dictMissing")}</span>
                      )}
                    </div>
                  </div>

                  <div className="flex flex-wrap gap-2">
                    <button
                      type="button"
                      disabled={dictBusy !== null}
                      onClick={() => void handleImportDictZip()}
                      className="flex items-center gap-1.5 rounded-xl bg-amber-accent px-3.5 py-2 text-xs font-semibold text-ink-950 transition-colors hover:bg-amber-soft disabled:opacity-50"
                    >
                      <Upload className="h-3.5 w-3.5" />
                      <span>{t("onboarding.step3.importZip")}</span>
                    </button>
                    <button
                      type="button"
                      disabled={dictBusy !== null}
                      onClick={() => void handleDownloadFrequencies()}
                      className="flex items-center gap-1.5 rounded-xl border border-white/12 bg-ink-850 px-3.5 py-2 text-xs font-medium text-washi-100 transition-colors hover:border-amber-accent/50 hover:bg-ink-800 disabled:opacity-50"
                    >
                      <Download className="h-3.5 w-3.5 text-amber-soft" />
                      <span>{t("onboarding.step3.downloadFreq")}</span>
                    </button>
                  </div>

                  {dictBusy && (
                    <div className="space-y-1">
                      <p className="text-[11px] text-amber-soft">
                        {dictBusy} {dictProgress > 0 ? `${dictProgress}%` : ""}
                      </p>
                      <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/10">
                        <div
                          className="h-full rounded-full bg-amber-soft transition-all"
                          style={{ width: `${dictProgress}%` }}
                        />
                      </div>
                    </div>
                  )}
                  {dictMessage && <p className="text-xs text-washi-300">{dictMessage}</p>}
                </div>

                {/* Live Shift + Hover practice sentence */}
                <div className="space-y-2 rounded-xl border border-amber-accent/30 bg-amber-accent/[0.06] p-4">
                  <div className="flex items-center gap-2 text-xs font-semibold text-amber-soft">
                    <Sparkles className="h-4 w-4" />
                    <span>{t("onboarding.step3.sandboxTitle")}</span>
                  </div>
                  <p className="text-[11px] text-washi-300">
                    {hasDictionary
                      ? t("onboarding.step3.sandboxHint")
                      : t("onboarding.step3.sandboxNeedDict")}
                  </p>
                  <p
                    lang="ja"
                    onMouseMove={(e) => dict.hover(e, "onboarding-sandbox", sampleSentence)}
                    className="select-text rounded-xl border border-white/10 bg-ink-950 px-4 py-3.5 text-lg leading-relaxed text-washi-100"
                  >
                    {renderSandboxSentence()}
                  </p>
                </div>

                {/* Optional Jiten API Key */}
                <form
                  onSubmit={handleSaveJitenKey}
                  className="space-y-2.5 rounded-xl border border-white/[0.08] bg-ink-900/70 p-4"
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="flex items-center gap-1.5 text-xs font-semibold text-washi-100">
                      <KeyRound className="h-3.5 w-3.5 text-amber-soft" />
                      <span>{t("onboarding.step3.jitenKeyTitle")}</span>
                    </span>
                    {keyStatus?.configured && (
                      <span className="rounded-full border border-emerald-500/35 bg-emerald-950/50 px-2 py-0.5 text-[11px] text-emerald-300">
                        {t("settings.jiten.configured", { masked: keyStatus.masked ?? "" })}
                      </span>
                    )}
                  </div>
                  <p className="text-[11px] text-washi-500">{t("onboarding.step3.jitenKeyDesc")}</p>
                  <div className="flex gap-2">
                    <input
                      type="password"
                      value={jitenKeyInput}
                      onChange={(e) => {
                        setJitenKeyInput(e.target.value);
                        setJitenKeyError(null);
                      }}
                      placeholder="ak_…"
                      className="min-w-0 flex-1 rounded-xl border border-white/10 bg-ink-950 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                    />
                    <button
                      type="submit"
                      disabled={jitenKeyBusy || !jitenKeyInput.trim()}
                      className="flex items-center gap-1.5 rounded-xl border border-white/15 bg-ink-850 px-3.5 py-2 text-xs font-medium text-washi-100 hover:border-amber-accent/50 disabled:opacity-45"
                    >
                      {jitenKeyBusy && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                      <span>{t("settings.jiten.saveVerify")}</span>
                    </button>
                  </div>
                  {jitenKeyError && <p className="text-xs text-rose-300">{jitenKeyError}</p>}
                </form>
              </div>
            )}

            {/* STEP 4 — AnkiConnect verification & quick deck/model selector */}
            {step === 4 && (
              <div className="space-y-4">
                <p className="text-xs text-washi-300">{t("onboarding.step4.subtitle")}</p>

                <div className="space-y-3 rounded-xl border border-white/[0.08] bg-ink-900/70 p-4">
                  <div className="flex flex-wrap items-center gap-2">
                    <input
                      type="text"
                      value={ankiUrl}
                      onChange={(e) => setAnkiUrl(e.target.value)}
                      className="min-w-[200px] flex-1 rounded-xl border border-white/10 bg-ink-950 px-3 py-2 font-mono text-xs text-washi-100 outline-none focus:border-amber-accent/60"
                    />
                    <button
                      type="button"
                      disabled={ankiBusy}
                      onClick={() => void handleCheckAnki()}
                      className="flex items-center gap-1.5 rounded-xl bg-amber-accent px-4 py-2 text-xs font-semibold text-ink-950 transition-colors hover:bg-amber-soft disabled:opacity-50"
                    >
                      {ankiBusy && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                      <span>{t("onboarding.step4.checkAnki")}</span>
                    </button>
                  </div>

                  {ankiInfo && (
                    <div className="space-y-3 pt-1">
                      <p className="flex items-center gap-1.5 text-xs font-medium text-emerald-300">
                        <CheckCircle2 className="h-4 w-4" />
                        <span>
                          {t("onboarding.step4.ankiOk", {
                            version: ankiInfo.version,
                            decks: ankiInfo.decks.length,
                          })}
                        </span>
                      </p>

                      {miningCfg && (
                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                          <div className="space-y-1">
                            <label className="block text-[11px] font-medium text-washi-300">
                              {t("settings.mining.deck")}
                            </label>
                            <DarkSelect
                              ariaLabel={t("settings.mining.deck")}
                              value={miningCfg.deck}
                              disabled={savingAnki}
                              onChange={(val) => void handleSaveAnkiChoice({ deck: val })}
                              options={[
                                { value: "", label: t("settings.mining.selectDeck"), muted: true },
                                ...ankiInfo.decks.map((d) => ({ value: d, label: d })),
                              ]}
                            />
                          </div>
                          <div className="space-y-1">
                            <label className="block text-[11px] font-medium text-washi-300">
                              {t("settings.mining.model")}
                            </label>
                            <DarkSelect
                              ariaLabel={t("settings.mining.model")}
                              value={miningCfg.model}
                              disabled={savingAnki}
                              onChange={(val) => void handleSaveAnkiChoice({ model: val })}
                              options={[
                                { value: "", label: t("settings.mining.selectModel"), muted: true },
                                ...ankiInfo.models.map((m) => ({ value: m, label: m })),
                              ]}
                            />
                          </div>
                        </div>
                      )}
                      {ankiSaved && (
                        <p className="text-[11px] text-emerald-300">{t("settings.mining.saved")}</p>
                      )}
                    </div>
                  )}

                  {ankiError && (
                    <p className="rounded-xl border border-amber-500/25 bg-amber-950/25 px-3 py-2 text-xs text-amber-200/90">
                      {ankiError}
                    </p>
                  )}
                </div>

                <div className="rounded-xl border border-white/[0.08] bg-ink-900/60 p-4 space-y-1.5">
                  <p className="text-xs font-semibold text-washi-100">
                    {t("onboarding.step4.howToMineTitle")}
                  </p>
                  <p className="text-xs leading-relaxed text-washi-400">
                    {t("onboarding.step4.howToMineDesc")}
                  </p>
                </div>
              </div>
            )}

            {/* STEP 5 — Account & Progress Sync (optional) */}
            {step === 5 && (
              <div className="space-y-4">
                <p className="text-xs text-washi-300">{t("onboarding.step5.subtitle")}</p>
                <SyncSettings compact />
                <div className="flex items-start gap-2.5 rounded-xl border border-white/[0.07] bg-ink-900/50 p-3.5 text-xs text-washi-400">
                  <HardDrive className="mt-0.5 h-4 w-4 shrink-0 text-amber-soft" />
                  <div>
                    <p className="font-semibold text-washi-100">{t("onboarding.step5.localTitle")}</p>
                    <p className="mt-0.5 text-[11px] leading-relaxed">
                      {t("onboarding.step5.localDesc")}
                    </p>
                  </div>
                </div>
              </div>
            )}
          </div>

          {/* Footer navigation */}
          <div className="flex shrink-0 items-center justify-between gap-3 border-t border-white/[0.07] bg-ink-900/60 px-6 py-4">
            <button
              type="button"
              disabled={step === 1 || finishing}
              onClick={() => setStep((s) => Math.max(1, s - 1))}
              className="flex items-center gap-1.5 rounded-xl border border-white/10 bg-ink-850 px-3.5 py-2 text-xs font-medium text-washi-300 transition-colors hover:bg-ink-800 hover:text-washi-100 disabled:opacity-35"
            >
              <ArrowLeft className="h-3.5 w-3.5" />
              <span>{t("onboarding.back")}</span>
            </button>

            <div className="flex items-center gap-2">
              {step < TOTAL_STEPS ? (
                <button
                  type="button"
                  onClick={() => setStep((s) => Math.min(TOTAL_STEPS, s + 1))}
                  className="flex items-center gap-1.5 rounded-xl bg-amber-accent px-5 py-2 text-xs font-semibold text-ink-950 transition-colors hover:bg-amber-soft"
                >
                  <span>{t("onboarding.next")}</span>
                  <ArrowRight className="h-3.5 w-3.5" />
                </button>
              ) : (
                <button
                  type="button"
                  disabled={finishing}
                  onClick={() => void completeAndClose()}
                  className="flex items-center gap-1.5 rounded-xl bg-amber-accent px-5 py-2 text-xs font-semibold text-ink-950 transition-colors hover:bg-amber-soft disabled:opacity-50"
                >
                  {finishing ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  ) : (
                    <Cloud className="h-3.5 w-3.5" />
                  )}
                  <span>{t("onboarding.finish")}</span>
                </button>
              )}
            </div>
          </div>
        </div>
      </div>

      {/* Dictionary popup rendered above the onboarding modal for Step 3 live practice */}
      {step === 3 && dict.popup}
    </>
  );
}
