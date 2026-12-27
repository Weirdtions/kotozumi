import { useEffect, useState } from "react";
import { Layers, Camera, AudioLines, Loader2 } from "lucide-react";
import { dictionary, mining, toAppError } from "../../lib/tauri";
import type {
  MiningSettings as Config,
  DictionaryPreferences,
  MediaPreview,
} from "../../types/models";

const names = {
  word: "Palabra",
  reading: "Lectura",
  sentence: "Oración",
  meaning: "Definiciones",
  frequency: "Frecuencia",
  picture: "Imagen",
  audio: "Audio",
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
  "allowDuplicates" | "highlight" | "image" | "audio" | "monitor" | "fallback";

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
  if (!cfg) return <p>{message || "Cargando minado…"}</p>;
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
  return (
    <fieldset
      disabled={busy}
      className="min-w-0 space-y-4 rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5 text-xs text-washi-300"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="flex items-center gap-2 text-base font-semibold text-washi-100">
          <Layers size={18} className="text-amber-soft" />
          Minado a Anki · Tarjeta y medios
        </h2>
        <button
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
          Cargar mazos y tipos
        </button>
      </div>
      <p>
        Usa la URL de AnkiConnect configurada arriba. En el lector, pulsa M
        sobre la entrada elegida para crear la nota.
      </p>
      <div className="grid grid-cols-2 gap-3">
        <label>
          Mazo destino
          <select
            className={input}
            value={cfg.deck}
            onChange={(e) => update({ deck: e.target.value })}
          >
            <option value="">Selecciona un mazo</option>
            {list(decks, cfg.deck)}
          </select>
        </label>
        <label>
          Tipo de nota
          <select
            className={input}
            value={cfg.model}
            onChange={(e) => {
              const model = e.target.value;
              const fields = { ...cfg.fields };
              for (const k of Object.keys(names) as (keyof typeof names)[])
                if (!models[model]?.includes(fields[k])) fields[k] = "";
              update({ model, fields });
            }}
          >
            <option value="">Selecciona un tipo</option>
            {list(Object.keys(models), cfg.model)}
          </select>
        </label>
      </div>
      <div className="grid grid-cols-2 gap-3 rounded-xl bg-ink-900/80 p-3 sm:grid-cols-3">
        {(Object.keys(names) as (keyof typeof names)[]).map((key) => (
          <label key={key} className="min-w-0">
            {names[key]}
            <select
              className={input}
              disabled={!cfg.model}
              value={cfg.fields[key]}
              onChange={(e) =>
                update({ fields: { ...cfg.fields, [key]: e.target.value } })
              }
            >
              <option value="">Sin asignar</option>
              {list(models[cfg.model] ?? [], cfg.fields[key])}
            </select>
          </label>
        ))}
      </div>
      <label className="block">
        Etiquetas separadas por espacios · se añade el título de la VN
        <input
          className={input}
          value={cfg.tags.join(" ")}
          onChange={(e) => update({ tags: e.target.value.split(" ") })}
        />
      </label>
      <div className="flex flex-wrap gap-4">
        {toggle("highlight", "Resaltar palabra en la oración")}
        {toggle("allowDuplicates", "Permitir duplicados")}
      </div>
      <div className="space-y-3 border-t border-white/10 pt-4">
        <h3 className="flex items-center gap-2 font-semibold text-washi-100">
          <Camera size={15} />
          {toggle("image", "Adjuntar captura JPEG")}
        </h3>
        <div className="grid grid-cols-2 gap-3">
          {number("imageMaxWidth", "Ancho máximo (px)", 160, 4096)}
          {number("imageQuality", "Calidad (1–100)", 1, 100)}
        </div>
        <label className="block">
          Título de ventana opcional
          <input
            className={input}
            value={cfg.windowTitle}
            placeholder="Detectar por proceso o título de VN"
            onChange={(e) => update({ windowTitle: e.target.value })}
          />
        </label>
        {toggle(
          "fallback",
          "Si no hay coincidencia, usar la última ventana enfocada fuera de Kotozumi",
        )}
        <p className="text-washi-500">
          En Hyprland se captura la región visible. Mantén la VN descubierta
          para evitar incluir otras ventanas.
        </p>
      </div>
      <div className="space-y-3 border-t border-white/10 pt-4">
        <div className="flex items-center justify-between gap-2">
          <h3 className="flex items-center gap-2 font-semibold text-washi-100">
            <AudioLines size={15} />
            {toggle("audio", "Grabar durante la sesión y adjuntar audio")}
          </h3>
          <span className="rounded bg-white/5 px-2 py-1 text-amber-soft">
            {opus === undefined
              ? "Detectando…"
              : opus
                ? "FFmpeg · Opus 48 kb/s"
                : "WAV · PCM"}
          </span>
        </div>
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
          {number("audioBufferSecs", "Búfer (s)", 1, 120)}
          <label>
            Canales
            <select
              className={input}
              value={cfg.channels}
              onChange={(e) => update({ channels: Number(e.target.value) })}
            >
              <option value={1}>Mono</option>
              <option value={2}>Estéreo</option>
            </select>
          </label>
          {number("maxDurationMs", "Clip máximo (ms)", 100, 120000)}
          {number("prePadMs", "Margen previo (ms)", 0, 5000)}
          {number("postPadMs", "Margen final (ms)", 0, 5000)}
        </div>
        {toggle(
          "monitor",
          "Si falla el aislamiento, permitir audio de todo el sistema",
        )}
      </div>
      {((cfg.image && !cfg.fields.picture) ||
        (cfg.audio && !cfg.fields.audio)) && (
        <p className="text-amber-soft">
          Los adjuntos sin campo asignado se omitirán.
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <button
          className="rounded-xl bg-amber-accent px-4 py-2 font-semibold text-ink-950"
          onClick={() =>
            void run(async () => {
              await dictionary.save(prefs);
              await mining.save({ ...cfg, tags: cfg.tags.filter(Boolean) });
              setMessage("Configuración de minado guardada.");
            })
          }
        >
          Guardar minado
        </button>
        <button
          className={button}
          onClick={() =>
            void run(async () => {
              setPreview(undefined);
              setPreview(await mining.preview(cfg));
            })
          }
        >
          Probar captura y audio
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
              alt="Captura de prueba de la ventana"
              src={"data:image/jpeg;base64," + preview.thumbnail}
            />
          )}
          {preview.warning && (
            <p className="text-amber-soft">{preview.warning}</p>
          )}
          <p>
            Audio ·{" "}
            {preview.probeSource || preview.status.source || "En espera"} ·{" "}
            {(preview.durationMs / 1000).toFixed(2)} s
          </p>
          <p className="text-washi-500">
            Vista previa local. No se envió nada a Anki.
          </p>
        </div>
      )}
    </fieldset>
  );
}
