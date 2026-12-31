import { useEffect, useState } from "react";
import { BookOpen, RefreshCw } from "lucide-react";

import { useI18n } from "../../i18n";
import { dictionary, toAppError } from "../../lib/tauri";
import type {
  DictionaryPreferences,
  DictionaryStatus,
} from "../../types/models";
import { MiningSettings } from "./MiningSettings";

const section =
  "space-y-4 rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5 text-sm text-washi-300 disabled:opacity-75";
const action =
  "rounded-xl border border-white/10 bg-ink-800 px-3 py-2 text-xs font-medium text-washi-100 hover:border-amber-accent/50 disabled:opacity-50";
const field =
  "mt-1 block w-full rounded-xl border border-white/10 bg-ink-950 px-3 py-2 text-sm text-washi-100 focus:border-amber-accent/60";
const primary = action + " text-amber-soft";

export function DictionarySettings() {
  const { locale, t } = useI18n();
  const [prefs, setPrefs] = useState<DictionaryPreferences>();
  const [status, setStatus] = useState<DictionaryStatus>();
  const [decks, setDecks] = useState<string[]>([]);
  const [models, setModels] = useState<Record<string, string[]>>({});
  const [model, setModel] = useState("");
  const [progress, setProgress] = useState<number>();
  const [busy, setBusy] = useState("");
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");
  const refresh = () => dictionary.status().then(setStatus);
  const fail = (e: unknown) => setError(toAppError(e).message);
  useEffect(() => {
    void dictionary.preferences().then(setPrefs).catch(fail);
    void refresh().catch(fail);
    const listeners = [
      dictionary.onProgress(setProgress),
      dictionary.onWords(() => void refresh().catch(fail)),
    ];
    return () => {
      for (const listener of listeners) void listener.then((stop) => stop());
    };
  }, []);

  async function run(label: string, work: () => Promise<string>) {
    setBusy(label);
    setNotice("");
    setError("");
    try {
      setNotice(await work());
      await refresh();
    } catch (e) {
      fail(e);
    } finally {
      setBusy("");
      setProgress(undefined);
    }
  }
  const install = (kind: "dict" | "vn" | "global" | "both") =>
    run(
      kind === "both" ? t("settings.dict.busyFreq") : t("settings.dict.busyImport"),
      async () => {
        const path =
          kind === "both" ? null : await dictionary.select(kind !== "dict");
        if (!path && kind !== "both") return "";
        setProgress(0);
        const count =
          kind === "dict" && path
            ? await dictionary.install(path)
            : await dictionary.ranks(path, kind === "vn");
        return t("settings.dict.rowsProcessed", { count: count.toLocaleString(locale) });
      },
    );
  if (!prefs)
    return (
      <p className="text-sm text-washi-300">
        {error || t("settings.dict.loading")}
      </p>
    );
  const patch = (change: Partial<DictionaryPreferences>) =>
    setPrefs({ ...prefs, ...change });
  const save = () =>
    run(t("common.saving"), async () => {
      await dictionary.save(prefs);
      return t("settings.dict.prefsSaved");
    });
  const connect = () =>
    run(t("settings.dict.queryingAnki"), async () => {
      const version = await dictionary.ping(prefs.url);
      const [names, fields] = await Promise.all([
        dictionary.decks(prefs.url),
        dictionary.models(prefs.url),
      ]);
      setDecks(names);
      setModels(fields);
      setModel("");
      await dictionary.save(prefs);
      return t("settings.dict.ankiConnected", { version, count: names.length });
    });
  const sync = (anki: boolean) =>
    run(t("settings.dict.syncingVocab"), async () => {
      if (anki) await dictionary.save(prefs);
      const n = await (anki ? dictionary.syncAnki() : dictionary.syncJiten());
      return t("settings.dict.statesUpdated", { count: n.toLocaleString(locale) });
    });
  const counts = status?.counts ?? {};
  const options = model ? models[model] : Object.values(models).flat();
  return (
    <>
      <fieldset className={section} disabled={!!busy}>
        <h2 className="flex items-center gap-2 text-base font-semibold text-washi-100">
          <BookOpen size={18} className="text-amber-soft" />
          {t("settings.dict.title")}
        </h2>
        <p className="text-xs leading-relaxed text-washi-300">{t("settings.dict.engines")}</p>
        {status && !status.sources.length && <p>{t("settings.dict.emptyDesc")}</p>}
        {status?.sources.some(([title]) => title === "JMdict (EN) · EDRDG") && (
          <p className="break-words text-xs text-washi-400">JMdict © Electronic Dictionary Research and Development Group · jmdict-simplified → Kotozumi SQLite · CC BY-SA 4.0 · https://creativecommons.org/licenses/by-sa/4.0/ · https://www.edrdg.org/edrdg/licence.html</p>
        )}
        {status?.sources.map(([title, n, date]) => (
          <div key={title} className="flex flex-wrap justify-between gap-2">
            <strong className="text-washi-100">{title}</strong>
            <span>
              {t("settings.dict.entries", { count: n.toLocaleString(locale) })} ·{" "}
              {new Date(date.replace(" ", "T") + "Z").toLocaleDateString(locale)}
            </span>
          </div>
        ))}
        <button type="button" className={primary} onClick={() => void install("dict")}>
          {t("settings.dict.importZip")}
        </button>
        <div className="space-y-2 border-t border-white/10 pt-4">
          <p>
            {t("settings.dict.freqSummary", {
              global: status?.ranks[0].toLocaleString(locale) ?? "—",
              vn: status?.ranks[1].toLocaleString(locale) ?? "—",
            })}
          </p>
          <div className="flex flex-wrap gap-2">
            <button type="button" className={primary} onClick={() => void install("both")}>
              {t("settings.dict.downloadBoth")}
            </button>
            <button type="button" className={action} onClick={() => void install("global")}>
              {t("settings.dict.importGlobal")}
            </button>
            <button type="button" className={action} onClick={() => void install("vn")}>
              {t("settings.dict.importVn")}
            </button>
          </div>
        </div>
        {progress !== undefined && (
          <progress
            aria-label={t("settings.dict.importProgressAria")}
            value={progress}
            max={100}
            className="w-full accent-amber-accent"
          />
        )}
        <div className="flex flex-wrap items-end gap-2">
          <label>
            {t("settings.dict.lookupMode")}
            <select
              className={field}
              value={prefs.directHover ? "direct" : "shift"}
              onChange={(e) =>
                patch({ directHover: e.target.value === "direct" })
              }
            >
              <option value="shift">{t("settings.dict.shiftHover")}</option>
              <option value="direct">{t("settings.dict.directHover")}</option>
            </select>
          </label>
          <button type="button" className={action} onClick={() => void save()}>
            {t("settings.dict.savePrefs")}
          </button>
        </div>
      </fieldset>
      {(busy || notice || error) && (
        <p
          role="status"
          className={
            error ? "text-sm text-rose-300" : "text-sm text-amber-soft"
          }
        >
          {error || busy || notice}
        </p>
      )}
      <fieldset className={section} disabled={!!busy}>
        <h2 className="flex items-center gap-2 text-base font-semibold text-washi-100">
          <RefreshCw size={17} className="text-amber-soft" />
          {t("settings.vocab.title")}
        </h2>
        <div className="flex flex-wrap gap-4 rounded-xl bg-ink-950/60 p-3 text-xs">
          <span>
            {t("settings.vocab.known", {
              count: ((counts.mature ?? 0) + (counts.mastered ?? 0)).toLocaleString(locale),
            })}
          </span>
          <span>
            {t("settings.vocab.learning", {
              count: (counts.young ?? 0).toLocaleString(locale),
            })}
          </span>
          <span>
            {t("settings.vocab.ignored", {
              count: (counts.blacklisted ?? 0).toLocaleString(locale),
            })}
          </span>
        </div>
        <div className="flex flex-wrap items-end gap-2">
          <label className="grow">
            {t("settings.vocab.ankiUrl")}
            <input
              className={field}
              value={prefs.url}
              onChange={(e) => {
                patch({ url: e.target.value, decks: [] });
                setDecks([]);
                setModels({});
                setModel("");
              }}
            />
          </label>
          <button type="button" className={action} onClick={() => void connect()}>
            {t("settings.vocab.testLoadDecks")}
          </button>
        </div>
        <div className="max-h-36 space-y-1 overflow-y-auto">
          {Array.from(new Set([...decks, ...prefs.decks])).map((d) => (
            <label key={d} className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={prefs.decks.includes(d)}
                onChange={(e) =>
                  patch({
                    decks: e.target.checked
                      ? [...prefs.decks, d]
                      : prefs.decks.filter((x) => x !== d),
                  })
                }
              />
              {d}
            </label>
          ))}
        </div>
        {Object.keys(models).length > 0 && (
          <label className="block">
            {t("settings.vocab.suggestFields")}
            <select
              className={field}
              value={model}
              onChange={(e) => setModel(e.target.value)}
            >
              <option value="">{t("settings.vocab.allModels")}</option>
              {Object.keys(models).map((m) => (
                <option key={m}>{m}</option>
              ))}
            </select>
          </label>
        )}
        <datalist id="anki-fields">
          {Array.from(new Set(options)).map((f) => (
            <option key={f} value={f} />
          ))}
        </datalist>
        <div className="grid grid-cols-2 gap-3">
          <label>
            {t("settings.vocab.wordField")}
            <input
              className={field}
              list="anki-fields"
              value={prefs.expression}
              onChange={(e) => patch({ expression: e.target.value })}
            />
          </label>
          <label>
            {t("settings.vocab.readingField")}
            <input
              className={field}
              list="anki-fields"
              value={prefs.reading}
              onChange={(e) => patch({ reading: e.target.value })}
            />
          </label>
        </div>
        <label className="flex gap-2">
          <input
            type="checkbox"
            checked={prefs.skipSuspended}
            onChange={(e) => patch({ skipSuspended: e.target.checked })}
          />
          {t("settings.vocab.skipSuspended")}
        </label>
        <div className="flex flex-wrap gap-2">
          <button type="button" className={action} onClick={() => void save()}>
            {t("settings.dict.savePrefs")}
          </button>
          <button
            type="button"
            className={primary}
            disabled={!prefs.decks.length || !prefs.expression.trim()}
            onClick={() => void sync(true)}
          >
            {t("settings.vocab.syncAnki")}
          </button>
          <button type="button" className={primary} onClick={() => void sync(false)}>
            {t("settings.vocab.syncJiten")}
          </button>
        </div>
        <p className="text-xs text-washi-500">{t("settings.vocab.readOnlyNote")}</p>
      </fieldset>
      <MiningSettings
        prefs={prefs}
        decks={decks}
        models={models}
        reloadLists={(d, m) => {
          setDecks(d);
          setModels(m);
        }}
      />
    </>
  );
}
