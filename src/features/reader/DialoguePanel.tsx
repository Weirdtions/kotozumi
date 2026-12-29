import { useState } from "react";
import { ScanText } from "lucide-react";
import { useI18n } from "../../i18n";
import { dialogue, toAppError } from "../../lib/tauri";

const errors = ["binary", "empty", "session", "model", "area", "timeout"] as const;

export function DialoguePanel({ sessionId }: { sessionId: number }) {
  const { t } = useI18n();
  const [top, setTop] = useState(75);
  const [bottom, setBottom] = useState(90);
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState<"read" | "accept" | null>(null);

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

  return (
    <details className="max-h-[45vh] shrink-0 overflow-auto border-b border-white/10 bg-ink-900 px-3 text-xs text-washi-200">
      <summary className="cursor-pointer py-2 text-amber-soft">
        <ScanText size={15} className="mx-1 inline" /> {t("ocr.title")}
      </summary>
      <div className="mx-auto max-w-xl space-y-2 pb-3">
        <p className="leading-relaxed">{t("ocr.hint")}</p>
        <div className="flex flex-wrap items-center gap-2">
          <label>{t("ocr.top")} <input className="w-14 rounded bg-ink-950 p-1" type="number" min="0" max="99" value={top} disabled={!!busy} onChange={e => setTop(Number(e.target.value))}/>%</label>
          <label>{t("ocr.bottom")} <input className="w-14 rounded bg-ink-950 p-1" type="number" min="1" max="100" value={bottom} disabled={!!busy} onChange={e => setBottom(Number(e.target.value))}/>%</label>
          <button className="rounded-lg bg-amber-accent px-3 py-2 font-semibold text-ink-950 disabled:opacity-60"
            disabled={!!busy || !!text || top < 0 || bottom > 100 || top >= bottom || !Number.isInteger(top) || !Number.isInteger(bottom)}
            onClick={() => void run("read")}>{busy === "read" ? t("ocr.busy") : t("ocr.read")}</button>
        </div>
        {error && <p role="alert" className="break-words text-rose-300">{error}</p>}
        {text && <>
          <textarea aria-label={t("ocr.title")} lang="ja" className="w-full rounded bg-ink-950 p-2 text-base" value={text} disabled={!!busy} onChange={e => setText(e.target.value)}/>
          <div className="flex flex-wrap gap-3">
            <button className="rounded bg-amber-accent px-3 py-2 font-bold text-ink-950" disabled={!!busy || !text.trim()} onClick={() => void run("accept")}>{t("ocr.accept")}</button>
            <button disabled={!!busy} onClick={() => {setText(""); setError("");}}>{t("ocr.discard")}</button>
          </div>
        </>}
      </div>
    </details>
  );
}
