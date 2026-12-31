import { useEffect, useState } from "react";
import { Download, Loader2 } from "lucide-react";
import { useI18n } from "../../i18n";
import { updates, toAppError, type UpdateInfo } from "../../lib/tauri";

const commands: Partial<Record<UpdateInfo["channel"], string>> = {
  deb: "sudo apt update && sudo apt install --only-upgrade kotozumi",
  pacman: "sudo pacman -Syu",
  aur: "paru -Syu kotozumi-bin",
};

export function UpdateSettings() {
  const { t } = useI18n();
  const [info, setInfo] = useState<UpdateInfo>();
  const [version, setVersion] = useState<string | null>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    void updates.info().then(setInfo).catch(e => setError(toAppError(e).message));
  }, []);

  async function run() {
    setBusy(true);
    setError("");
    try {
      if (version) await updates.install(version);
      else setVersion(await updates.check());
    } catch (e) {
      setError(toAppError(e).message);
      setVersion(undefined);
    } finally {
      setBusy(false);
    }
  }

  const command = info && commands[info.channel];
  return (
    <section className="space-y-3 rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5 text-xs text-washi-300">
      <h2 className="flex flex-wrap items-center gap-2 text-sm font-semibold text-washi-100">
        <Download className="size-4 text-amber-soft" /> {t("updates.title")}
        {info && <span className="font-mono text-xs text-washi-400">v{info.version}</span>}
      </h2>
      {info && (command ? (
        <>
          <p>{t("updates.system")}</p>
          <code className="block select-text rounded-lg bg-ink-950 p-3 break-words">{command}</code>
        </>
      ) : info.enabled ? (
        <>
          <p role="status">{version ? t("updates.available", { version }) :
            version === null ? t("updates.current") : t("updates.signed")}</p>
          <button type="button" disabled={busy} onClick={() => void run()}
            className="flex items-center gap-2 rounded-xl border border-amber-400/30 px-3 py-2 text-amber-soft hover:bg-amber-400/10 disabled:opacity-60">
            {busy && <Loader2 className="size-4 animate-spin" />}
            {version ? t("updates.install") : t("updates.check")}
          </button>
        </>
      ) : <p>{t("updates.manual")}</p>)}
      {error && <p role="alert" className="break-words text-rose-300">{error}</p>}
    </section>
  );
}
