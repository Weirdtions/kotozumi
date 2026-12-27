import { useEffect, useState } from "react";
import { AudioLines, Camera, Layers, Loader2 } from "lucide-react";

import { useI18n, type TranslationKey } from "../../i18n";
import { dictionary, mining, toAppError } from "../../lib/tauri";
import type {
  DictionaryPreferences,
  MediaPreview,
  MiningSettings as Config,
} from "../../types/models";

const FIELD_KEYS: Record<keyof Config["fields"], TranslationKey> = {
  word: "settings.mining.field.word",
  reading: "settings.mining.field.reading",
  sentence: "settings.mining.field.sentence",
  meaning: "settings.mining.field.meaning",
  frequency: "settings.mining.field.frequency",
  picture: "settings.mining.field.picture",
  audio: "settings.mining.field.audio",
};

const input =
  "mt-1 block w-full min-w-0 rounded-lg border border-white/10 bg-ink-950 px-3 py-2 text-sm text-washi-100 focus:border-amber-accent/60";
const button =
  "rounded-xl border border-white/10 bg-ink-800 px-3 py-2 text-xs font-medium text-washi-100 hover:border-amber-accent/50 disabled:opacity-50";

type Numeric =
  | "imageMaxWidth"
  | "imageQuality"
  | "audioBufferSecs"
  | "prePadMs"
  | "postPadMs"
  | "maxDurationMs";
type Toggle =
  | "allowDuplicates"
  | "highlight"
  | "image"
  | "audio"
  | "monitor"
  | "fallback";

export function MiningSettings({
  prefs,
  decks,
  models,
  reloadLists,
}: {
  prefs: DictionaryPreferences;
  decks: string[];
  models: Record<string, string[]>;
  reloadLists: (d: string[], m: Record<string, string[]>) => void;
}) {
  const { t } = useI18n();
  const [cfg, setCfg] = useState<Config>();
  const [opus, setOpus] = useState<boolean>();
  const [preview, setPreview] = useState<MediaPreview>();
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const fail = (e: unknown) => setMessage(toAppError(e).message);
  useEffect(() => {
    void mining.settings().then(setCfg).catch(fail);
    void mining
      .opus()
      .then(setOpus)
      .catch(() => setOpus(false));
  }, []);
  if (!cfg) return <p>{message || t("settings.mining.loading")}</p>;
  const update = (patch: Partial<Config>) => {
    setCfg({ ...cfg, ...patch });
    setMessage("");
    setPreview(undefined);
  };
  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    setMessage("");
    try {
      await work();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const toggle = (key: Toggle, label: string) => (
    <label className="flex items-start gap-2">
      <input
        className="mt-0.5 accent-amber-accent"
        type="checkbox"
        checked={cfg[key]}
        onChange={(e) => update({ [key]: e.target.checked })}
      />
      {label}
    </label>
  );
  const number = (key: Numeric, label: string, min: number, max: number) => (
    <label className="min-w-0">
      {label}
      <input
        className={input}
        type="number"
        min={min}
        max={max}
        value={Number.isNaN(cfg[key]) ? "" : cfg[key]}
        onChange={(e) => update({ [key]: e.target.valueAsNumber })}
      />
    </label>
  );
  const list = (values: string[], saved: string) =>
    Array.from(new Set([saved, ...values].filter(Boolean))).map((v) => (
      <option key={v} value={v}>
        {v}
      </option>
    ));

  const fieldKeys = Object.keys(FIELD_KEYS) as Array<keyof Config["fields"]>;

  return (
    <fieldset
      disabled={busy}
      className="min-w-0 space-y-4 rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5 text-xs text-washi-300"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="flex items-center gap-2 text-base font-semibold text-washi-100">
          <Layers size={18} className="text-amber-soft" />
          {t("settings.mining.title")}
        </h2>
        <button
          type="button"
          className={button}
          onClick={() =>
            void run(async () => {
              const [d, m] = await Promise.all([
                dictionary.decks(prefs.url),
                dictionary.models(prefs.url),
              ]);
              reloadLists(d, m);
            })
          }
        >
          {t("settings.mining.loadLists")}
        </button>
      </div>
      <p>{t("settings.mining.desc")}</p>
      <div className="grid grid-cols-2 gap-3">
        <label>
          {t("settings.mining.deck")}
          <select
            className={input}
            value={cfg.deck}
            onChange={(e) => update({ deck: e.target.value })}
          >
            <option value="">{t("settings.mining.selectDeck")}</option>
            {list(decks, cfg.deck)}
          </select>
        </label>
        <label>
          {t("settings.mining.model")}
          <select
            className={input}
            value={cfg.model}
            onChange={(e) => {
              const model = e.target.value;
              const fields = { ...cfg.fields };
              for (const k of fieldKeys)
                if (!models[model]?.includes(fields[k])) fields[k] = "";
              update({ model, fields });
            }}
          >
            <option value="">{t("settings.mining.selectModel")}</option>
            {list(Object.keys(models), cfg.model)}
          </select>
        </label>
      </div>
      <div className="grid grid-cols-2 gap-3 rounded-xl bg-ink-900/80 p-3 sm:grid-cols-3">
        {fieldKeys.map((key) => (
          <label key={key} className="min-w-0">
            {t(FIELD_KEYS[key])}
            <select
              className={input}
              disabled={!cfg.model}
              value={cfg.fields[key]}
              onChange={(e) =>
                update({ fields: { ...cfg.fields, [key]: e.target.value } })
              }
            >
              <option value="">{t("settings.mining.unassigned")}</option>
              {list(models[cfg.model] ?? [], cfg.fields[key])}
            </select>
          </label>
        ))}
      </div>
      <label className="block">
        {t("settings.mining.tags")}
        <input
          className={input}
          value={cfg.tags.join(" ")}
          onChange={(e) => update({ tags: e.target.value.split(" ") })}
        />
      </label>
      <div className="flex flex-wrap gap-4">
        {toggle("highlight", t("settings.mining.highlight"))}
        {toggle("allowDuplicates", t("settings.mining.allowDuplicates"))}
      </div>
      <div className="space-y-3 border-t border-white/10 pt-4">
        <h3 className="flex items-center gap-2 font-semibold text-washi-100">
          <Camera size={15} />
          {toggle("image", t("settings.mining.attachImage"))}
        </h3>
        <div className="grid grid-cols-2 gap-3">
          {number("imageMaxWidth", t("settings.mining.maxWidth"), 160, 4096)}
          {number("imageQuality", t("settings.mining.quality"), 1, 100)}
        </div>
        <label className="block">
          {t("settings.mining.windowTitle")}
          <input
            className={input}
            value={cfg.windowTitle}
            placeholder={t("settings.mining.windowTitlePlaceholder")}
            onChange={(e) => update({ windowTitle: e.target.value })}
          />
        </label>
        {toggle("fallback", t("settings.mining.fallbackWindow"))}
        <p className="text-washi-500">{t("settings.mining.hyprlandNote")}</p>
      </div>
      <div className="space-y-3 border-t border-white/10 pt-4">
        <div className="flex items-center justify-between gap-2">
          <h3 className="flex items-center gap-2 font-semibold text-washi-100">
            <AudioLines size={15} />
            {toggle("audio", t("settings.mining.attachAudio"))}
          </h3>
          <span className="rounded bg-white/5 px-2 py-1 text-amber-soft">
            {opus === undefined
              ? t("common.detecting")
              : opus
                ? "FFmpeg · Opus 48 kb/s"
                : "WAV · PCM"}
          </span>
        </div>
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
          {number("audioBufferSecs", t("settings.mining.bufferSecs"), 1, 120)}
          <label>
            {t("settings.mining.channels")}
            <select
              className={input}
              value={cfg.channels}
              onChange={(e) => update({ channels: Number(e.target.value) })}
            >
              <option value={1}>{t("settings.mining.mono")}</option>
              <option value={2}>{t("settings.mining.stereo")}</option>
            </select>
          </label>
          {number("maxDurationMs", t("settings.mining.maxClip"), 100, 120000)}
          {number("prePadMs", t("settings.mining.prePad"), 0, 5000)}
          {number("postPadMs", t("settings.mining.postPad"), 0, 5000)}
        </div>
        {toggle("monitor", t("settings.mining.allowMonitor"))}
      </div>
      {((cfg.image && !cfg.fields.picture) ||
        (cfg.audio && !cfg.fields.audio)) && (
        <p className="text-amber-soft">{t("settings.mining.unmappedWarning")}</p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          className="rounded-xl bg-amber-accent px-4 py-2 font-semibold text-ink-950"
          onClick={() =>
            void run(async () => {
              await dictionary.save(prefs);
              await mining.save({ ...cfg, tags: cfg.tags.filter(Boolean) });
              setMessage(t("settings.mining.saved"));
            })
          }
        >
          {t("settings.mining.save")}
        </button>
        <button
          type="button"
          className={button}
          onClick={() =>
            void run(async () => {
              setPreview(undefined);
              setPreview(await mining.preview(cfg));
            })
          }
        >
          {t("settings.mining.testMedia")}
        </button>
        {busy && <Loader2 size={16} className="animate-spin" />}
      </div>
      {message && (
        <p role="status" className="text-amber-soft">
          {message}
        </p>
      )}
      {preview && (
        <div className="space-y-2 rounded-xl bg-ink-950 p-3">
          {preview.thumbnail && (
            <img
              className="mx-auto max-h-52 rounded-lg"
              alt={t("settings.mining.previewAlt")}
              src={"data:image/jpeg;base64," + preview.thumbnail}
            />
          )}
          {preview.warning && (
            <p className="text-amber-soft">{preview.warning}</p>
          )}
          <p>
            {t("settings.mining.previewAudio", {
              source: preview.probeSource || preview.status.source || t("capture.standby"),
              secs: (preview.durationMs / 1000).toFixed(2),
            })}
          </p>
          <p className="text-washi-500">{t("settings.mining.previewNote")}</p>
        </div>
      )}
    </fieldset>
  );
}
