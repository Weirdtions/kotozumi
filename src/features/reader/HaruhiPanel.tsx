import { useEffect, useState } from "react";
import { BookmarkPlus, RefreshCw } from "lucide-react";
import { useI18n } from "../../i18n";
import { engines } from "../../lib/engines";
import { haruhi, toAppError, type StudyReport, type Suggestion } from "../../lib/tauri";

export function HaruhiPanel({ vnId, vocabularyVersion }: { vnId: number; vocabularyVersion: number }) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const [revision, setRevision] = useState(0);
  const [report, setReport] = useState<StudyReport>();
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState<string[]>([]);

  useEffect(() => {
    if (!open) return;
    let active = true;
    setError("");
    setReport(undefined);
    setSaved([]);
    void haruhi.report(vnId).then(
      data => { if (active) setReport(data); },
      err => { if (active) setError(toAppError(err).message); },
    );
    return () => { active = false; };
  }, [open, vnId, revision, vocabularyVersion]);

  async function save(item: Suggestion) {
    setSaving(true);
    setError("");
    try {
      await haruhi.save(vnId, item);
      setSaved(prev => [...prev, item.entry.expression]);
    } catch {
      setError(t("haruhi.saveError"));
    } finally {
      setSaving(false);
    }
  }

  return (
    <details onToggle={event => setOpen(event.currentTarget.open)}
      className="max-h-[38vh] shrink-0 overflow-y-auto border-b border-white/10 bg-ink-900 px-4 py-2 text-xs text-washi-300">
      <summary className="cursor-pointer text-amber-soft">
        {engines["haruhi-intelligence-1.0"]} · {t("haruhi.title")}
      </summary>
      {open && <>
        <div className="my-2 flex items-center justify-between gap-2">
          <span>{report ? t("haruhi.scope", { count: report.lines }) : !error && t("common.loading")}</span>
          <button type="button" className="flex items-center gap-1 rounded-md p-1 hover:bg-white/10"
            disabled={saving || (!report && !error)} onClick={() => setRevision(r => r + 1)}>
            <RefreshCw size={13} />{t("common.refresh")}
          </button>
        </div>
        {error && <p role="alert" className="text-rose-300">{error}</p>}
        {report && <>
          {report.names.length > 0 && <>
            <h3 className="mb-2 font-semibold text-washi-100">{t("haruhi.names")}</h3>
            {report.names.map(n => (
              <details key={n.spelling} className="mb-1">
                <summary className="cursor-pointer">
                  <span lang="ja" className="text-sm text-washi-100">{n.spelling}　{n.reading}</span> · {n.count}
                </summary>
                <p lang="ja" className="my-1 pl-4 text-sm">{n.example}</p>
              </details>
            ))}
          </>}
          <h3 className="mt-3 font-semibold text-washi-100">{t("haruhi.study")}</h3>
          <p className="my-1 leading-relaxed">{t("haruhi.criteria")}</p>
          {!report.suggestions.length && <p className="py-2 text-amber-soft">{t("haruhi.empty")}</p>}
          {report.suggestions.map(item => {
            const { entry } = item;
            const done = saved.includes(entry.expression);
            const chars = Array.from(item.example);
            return (
              <article key={entry.expression} className="space-y-1 border-t border-white/10 py-2">
                <div className="flex flex-wrap items-center gap-2">
                  <strong className="text-lg text-washi-100" lang="ja">{entry.expression}</strong>
                  <span lang="ja">{entry.reading}</span>
                  <span>{item.count}× {entry.jitenVnRank ? `· VN #${entry.jitenVnRank}` : entry.jitenGlobalRank ? `· Global #${entry.jitenGlobalRank}` : ""}</span>
                  <button type="button" disabled={saving || done} onClick={() => void save(item)}
                    className="ml-auto flex items-center gap-1 rounded-md bg-amber-accent/10 px-2 py-1 text-amber-soft disabled:opacity-60">
                    <BookmarkPlus size={14} />{done ? t("dict.queue") : t("haruhi.save")}
                  </button>
                </div>
                <p>{entry.glosses[0]}</p>
                <p lang="ja" className="text-sm leading-relaxed">
                  {chars.slice(0, item.offset).join("")}
                  <mark className="rounded bg-amber-accent/20 text-amber-soft">{entry.matchedText}</mark>
                  {chars.slice(item.offset + entry.matchLen).join("")}
                </p>
              </article>
            );
          })}
        </>}
      </>}
    </details>
  );
}
