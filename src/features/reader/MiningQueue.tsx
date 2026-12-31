import { useEffect, useState } from "react";
import { useI18n } from "../../i18n";
import { mining, toAppError, type SavedExample } from "../../lib/tauri";

export function MiningQueue() {
  const { t } = useI18n();
  const [items, setItems] = useState<SavedExample[]>([]);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let revision = 0;
    let active = true;
    const refresh = async () => {
      const id = ++revision;
      try {
        const rows = await mining.pending();
        if (active && id === revision) setItems(rows);
      } catch (e) {
        if (active) setError(toAppError(e).message);
      }
    };
    const listener = mining.onQueue(refresh);
    void listener.then(refresh);
    return () => {
      active = false;
      void listener.then(stop => stop());
    };
  }, []);

  async function finish(item: SavedExample, send: boolean) {
    setBusy(true);
    setError("");
    try {
      if (send) await mining.mine({ ...item, lineId: 0, textOnly: true });
      await mining.remove(item.key);
    } catch (e) {
      setError(toAppError(e).message);
    } finally {
      setBusy(false);
    }
  }

  if (!items.length && !error) return null;
  return (
    <details className="max-h-[30vh] shrink-0 overflow-auto border-b border-white/10 bg-white/[0.03] px-4 py-2 text-xs">
      <summary className="cursor-pointer text-amber-300">{t("dict.queue")} · {items.length}</summary>
      {error && <p role="alert" className="py-1 text-rose-300">{error}</p>}
      {items.map(item => (
        <div key={item.key} className="space-y-1 border-t border-white/5 py-2">
          <strong lang="ja" className="text-base">{item.entry.expression}</strong>
          <p lang="ja" className="text-sm text-washi-300">{item.text}</p>
          <div className="flex flex-wrap gap-4">
            <button disabled={busy} className="py-1 text-amber-300" onClick={() => void finish(item, true)}>{t("dict.sendText")}</button>
            <button disabled={busy} className="py-1 text-washi-400" onClick={() => void finish(item, false)}>{t("common.delete")}</button>
          </div>
        </div>
      ))}
    </details>
  );
}
