import { useEffect, useState } from "react";
import { ScanText } from "lucide-react";
import { useI18n } from "../../i18n";
import { dictionary, dialogue, toAppError, type OcrOptions } from "../../lib/tauri";

const errors = ["binary", "empty", "session", "model", "area", "timeout"] as const;

export function DialoguePanel({ sessionId, onMode }: { sessionId: number; onMode: (session: number | null) => void }) {
  const { t } = useI18n();
  const [key, setKey] = useState<OcrOptions["key"]>("shift");
  const [top, setTop] = useState(0);
  const [bottom, setBottom] = useState(100);
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState<"read" | "accept" | null>(null);

  const [saved, setSaved] = useState<OcrOptions>();
  const [saving, setSaving] = useState(false);
  const [status, setStatus] = useState("");
  const enabled = saved?.enabled ?? false;
  const [needsSync, setNeedsSync] = useState(false);
  const [syncing, setSyncing] = useState(false);
  useEffect(() => {
    if (!enabled) return;
    let active = true;
    const check = () => {
      void dictionary.status().then(s => {
        if (active) setNeedsSync(!s.jitenSynced);
      }).catch(e => { if (active) setError(toAppError(e).message); });
    };
    check();
    const listener = dictionary.onWords(() => { if (needsSync) check(); });
    return () => {
      active = false;
      void listener.then(stop => stop());
    };
  }, [enabled, needsSync]);

  async function syncVocabulary() {
    setSyncing(true);
    setError("");
    try {
      await dictionary.syncJiten();
      setNeedsSync(false);
    } catch (e) {
      setError(toAppError(e).message);
    } finally {
      setSyncing(false);
    }
  }

  const invalid = top < 0 || bottom > 100 || top >= bottom || !Number.isInteger(top) || !Number.isInteger(bottom);

  useEffect(() => {
    let active = true;
    const listener = dialogue.status(([id, message]) => {
      if (active && id === sessionId) setStatus(message);
    });
    void listener.then(() => {
      if (active) return dialogue.configure(sessionId);
    }).then(cfg => {
      if (!active || !cfg) return;
      setSaved(cfg);
      setKey(cfg.key);
      setTop(cfg.top);
      setBottom(cfg.bottom);
      onMode(cfg.enabled ? sessionId : null);
    }).catch(e => { if (active) setError(toAppError(e).message); });
    return () => {
      active = false;
      void listener.then(stop => stop());
    };
  }, [sessionId, onMode]);

  async function configure(next: boolean) {
    setSaving(true);
    setError("");
    setStatus("");
    try {
      const cfg = await dialogue.configure(sessionId, {enabled: next, top, bottom, key});
      setSaved(cfg);
      onMode(cfg.enabled ? sessionId : null);
    } catch(e) {
      setError(toAppError(e).message);
    } finally {
      setSaving(false);
    }
  }

  async function run(action: "read" | "accept") {
    if (busy) return;
    setError("");
    setBusy(action);
    try {
      if (action === "read") {
        setText(await dialogue.read(sessionId, top, bottom));
      } else {
        await dialogue.accept(sessionId, text);
        setText("");
      }
    } catch (e) {
      const message = toAppError(e).message;
      const code = errors.find(k => k === message);
      setError(code ? t(`ocr.${code}`) : t("ocr.window") + " " + message);
    } finally {
      setBusy(null);
    }
  }

  const code = errors.find(k => k === status);
  const label = status === "reading" || status === "fallback" || status === "focus" ? t(`ocr.${status}`)
    : code ? t(`ocr.${code}`) : status ? t("ocr.window") + " " + status : t("ocr.starting");

  return (
    <section className="shrink-0 border-b border-white/10 bg-ink-900 text-xs">
      <div className="flex items-center gap-2 px-3 pt-2">
        <label className="flex shrink-0 cursor-pointer items-center gap-2 font-semibold text-amber-soft">
          <input type="checkbox" checked={enabled} disabled={!saved || saving || !!busy || !!text}
            onChange={e => void configure(e.target.checked)} className="accent-amber-500"/>
          {t("ocr.auto")}
        </label>
        {enabled && <span role="status" className={status === "reading" ? "text-emerald-300" : status === "fallback" ? "text-amber-soft" : "max-h-16 overflow-auto break-words text-washi-300"}>{label}</span>}
      </div>
      {enabled && needsSync && (
        <button disabled={syncing} className="mx-3 mt-1 text-left text-xs text-amber-300 underline underline-offset-4 disabled:opacity-60"
          onClick={() => void syncVocabulary()}>
          {t(syncing ? "settings.dict.syncingVocab" : "ocr.syncUnderlines")}
        </button>
      )}
      {error && <p role="alert" className="break-words px-3 pt-1 text-rose-300">{error}</p>}
    <details className="max-h-[45vh] shrink-0 overflow-auto border-b border-white/10 bg-ink-900 px-3 text-xs text-washi-200">
      <summary className="cursor-pointer py-2 text-amber-soft">
        <ScanText size={15} className="mx-1 inline" /> {t("ocr.title")}
        {enabled && saved && saved.key !== "off" && <span className="ml-2 rounded border border-white/15 px-1.5 py-0.5 text-washi-200">{({ shift: "Shift", control: "Ctrl", alt: "Alt" })[saved.key]}</span>}
      </summary>
      <div className="mx-auto max-w-xl space-y-2 pb-3">
        <p className="leading-relaxed">{t(enabled ? "ocr.help" : "ocr.hint")}</p>
        {enabled && key !== "off" && <p className="text-washi-400">{t("ocr.actions")}</p>}
        <label className="flex flex-wrap items-center gap-2">
          {t("ocr.modifier")}
          <select className="rounded-md border border-white/15 bg-ink-950 px-2 py-1.5" value={key} disabled={saving}
            onChange={e => setKey(e.target.value as OcrOptions["key"])}>
            <option value="shift">Shift</option>
            <option value="control">Ctrl</option>
            <option value="alt">Alt</option>
            <option value="off">{t("ocr.off")}</option>
          </select>
        </label>
        <div className="flex flex-wrap items-center gap-2">
          <span>{t("ocr.history")}</span>
          <button className="rounded-md border border-white/15 px-2 py-1 text-amber-soft" disabled={saving || !!busy}
            onClick={() => { setTop(0); setBottom(100); }}>{t("ocr.whole")}</button>
          <button className="rounded-md border border-white/15 px-2 py-1" disabled={saving || !!busy}
            onClick={() => { setTop(75); setBottom(90); }}>75 – 90%</button>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <label>{t("ocr.top")} <input className="w-14 rounded bg-ink-950 p-1" type="number" min="0" max="99" value={top} disabled={!!busy || saving} onChange={e => setTop(Number(e.target.value))}/>%</label>
          <label>{t("ocr.bottom")} <input className="w-14 rounded bg-ink-950 p-1" type="number" min="1" max="100" value={bottom} disabled={!!busy || saving} onChange={e => setBottom(Number(e.target.value))}/>%</label>
          <button disabled={invalid || saving || !saved || (top === saved.top && bottom === saved.bottom && key === saved.key)}
            className="rounded-lg border border-white/20 px-2 py-1 disabled:opacity-40" onClick={() => void configure(enabled)}>{t("ocr.apply")}</button>
          {!enabled && <button className="rounded-lg bg-amber-accent px-3 py-2 font-semibold text-ink-950 disabled:opacity-60"
            disabled={!!busy || !!text || invalid || saving}
            onClick={() => void run("read")}>{busy === "read" ? t("ocr.busy") : t("ocr.read")}</button>}
        </div>
        {text && <>
          <textarea aria-label={t("ocr.title")} lang="ja" className="w-full rounded bg-ink-950 p-2 text-base" value={text} disabled={!!busy || saving} onChange={e => setText(e.target.value)}/>
          <div className="flex flex-wrap gap-3">
            <button className="rounded bg-amber-accent px-3 py-2 font-bold text-ink-950" disabled={!!busy || !text.trim()} onClick={() => void run("accept")}>{t("ocr.accept")}</button>
            <button disabled={!!busy} onClick={() => {setText(""); setError("");}}>{t("ocr.discard")}</button>
          </div>
        </>}
      </div>
    </details>
    </section>
  );
}
