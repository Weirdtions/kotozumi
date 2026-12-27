import { MiningSettings } from "./MiningSettings";
import { useEffect, useState } from "react";
import { BookOpen, RefreshCw } from "lucide-react";
import { dictionary, toAppError } from "../../lib/tauri";
import type {
  DictionaryPreferences,
  DictionaryStatus,
} from "../../types/models";

const section =
  "space-y-4 rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5 text-sm text-washi-300 disabled:opacity-75";
const action =
  "rounded-xl border border-white/10 bg-ink-800 px-3 py-2 text-xs font-medium text-washi-100 hover:border-amber-accent/50 disabled:opacity-50";
const field =
  "mt-1 block w-full rounded-xl border border-white/10 bg-ink-950 px-3 py-2 text-sm text-washi-100 focus:border-amber-accent/60";
const primary = action + " text-amber-soft";

export function DictionarySettings() {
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
      kind === "both" ? "Actualizando frecuencias…" : "Importando archivo…",
      async () => {
        const path =
          kind === "both" ? null : await dictionary.select(kind !== "dict");
        if (!path && kind !== "both") return "";
        setProgress(0);
        const count =
          kind === "dict" && path
            ? await dictionary.install(path)
            : await dictionary.ranks(path, kind === "vn");
        return `${count.toLocaleString()} filas procesadas.`;
      },
    );
  if (!prefs)
    return (
      <p className="text-sm text-washi-300">
        {error || "Cargando diccionario…"}
      </p>
    );
  const patch = (change: Partial<DictionaryPreferences>) =>
    setPrefs({ ...prefs, ...change });
  const save = () =>
    run("Guardando…", async () => {
      await dictionary.save(prefs);
      return "Preferencias guardadas.";
    });
  const connect = () =>
    run("Consultando Anki…", async () => {
      const version = await dictionary.ping(prefs.url);
      const [names, fields] = await Promise.all([
        dictionary.decks(prefs.url),
        dictionary.models(prefs.url),
      ]);
      setDecks(names);
      setModels(fields);
      setModel("");
      await dictionary.save(prefs);
      return `AnkiConnect v${version} · ${names.length} mazos disponibles`;
    });
  const sync = (anki: boolean) =>
    run("Sincronizando vocabulario…", async () => {
      if (anki) await dictionary.save(prefs);
      const n = await (anki ? dictionary.syncAnki() : dictionary.syncJiten());
      return `${n.toLocaleString()} estados añadidos o actualizados.`;
    });
  const counts = status?.counts ?? {};
  const options = model ? models[model] : Object.values(models).flat();
  return (
    <>
      <fieldset className={section} disabled={!!busy}>
        <h2 className="flex items-center gap-2 text-base font-semibold text-washi-100">
          <BookOpen size={18} className="text-amber-soft" />
          Diccionario offline
        </h2>
        {status && !status.sources.length && (
          <p>
            Importa Jitendex o JMdict en formato Yomitan para consultar palabras
            en el lector.
          </p>
        )}
        {status?.sources.map(([title, n, date]) => (
          <div key={title} className="flex flex-wrap justify-between gap-2">
            <strong className="text-washi-100">{title}</strong>
            <span>
              {n.toLocaleString()} entradas ·{" "}
              {new Date(date.replace(" ", "T") + "Z").toLocaleDateString()}
            </span>
          </div>
        ))}
        <button className={primary} onClick={() => void install("dict")}>
          Importar diccionario Yomitan (.zip)
        </button>
        <div className="space-y-2 border-t border-white/10 pt-4">
          <p>
            Frecuencias de Jiten · Global{" "}
            {status?.ranks[0].toLocaleString() ?? "—"} · VN{" "}
            {status?.ranks[1].toLocaleString() ?? "—"}
          </p>
          <div className="flex flex-wrap gap-2">
            <button className={primary} onClick={() => void install("both")}>
              Descargar o actualizar Global + VN
            </button>
            <button className={action} onClick={() => void install("global")}>
              Global · CSV/ZIP
            </button>
            <button className={action} onClick={() => void install("vn")}>
              VN · CSV/ZIP
            </button>
          </div>
        </div>
        {progress !== undefined && (
          <progress
            aria-label="Progreso de importación"
            value={progress}
            max={100}
            className="w-full accent-amber-accent"
          />
        )}
        <div className="flex flex-wrap items-end gap-2">
          <label>
            Consulta en el lector
            <select
              className={field}
              value={prefs.directHover ? "direct" : "shift"}
              onChange={(e) =>
                patch({ directHover: e.target.value === "direct" })
              }
            >
              <option value="shift">Shift + Hover</option>
              <option value="direct">Hover directo</option>
            </select>
          </label>
          <button className={action} onClick={() => void save()}>
            Guardar preferencias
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
          Sincronización de vocabulario
        </h2>
        <div className="flex flex-wrap gap-4 rounded-xl bg-ink-950/60 p-3 text-xs">
          <span>
            Conocidas ·{" "}
            {((counts.mature ?? 0) + (counts.mastered ?? 0)).toLocaleString()}
          </span>
          <span>Aprendiendo · {counts.young ?? 0}</span>
          <span>Ignoradas · {counts.blacklisted ?? 0}</span>
        </div>
        <div className="flex flex-wrap items-end gap-2">
          <label className="grow">
            URL de AnkiConnect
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
          <button className={action} onClick={() => void connect()}>
            Probar y cargar mazos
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
            Sugerir campos del tipo de nota
            <select
              className={field}
              value={model}
              onChange={(e) => setModel(e.target.value)}
            >
              <option value="">Todos los tipos</option>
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
            Campo de palabra
            <input
              className={field}
              list="anki-fields"
              value={prefs.expression}
              onChange={(e) => patch({ expression: e.target.value })}
            />
          </label>
          <label>
            Lectura (opcional)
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
          Ignorar tarjetas suspendidas sin repaso
        </label>
        <div className="flex flex-wrap gap-2">
          <button className={action} onClick={() => void save()}>
            Guardar preferencias
          </button>
          <button
            className={primary}
            disabled={!prefs.decks.length || !prefs.expression.trim()}
            onClick={() => void sync(true)}
          >
            Sincronizar desde Anki
          </button>
          <button className={primary} onClick={() => void sync(false)}>
            Sincronizar desde Jiten
          </button>
        </div>
        <p className="text-xs text-washi-500">
          Solo lectura. Los cambios manuales en el lector tienen prioridad sobre
          las sincronizaciones.
        </p>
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
