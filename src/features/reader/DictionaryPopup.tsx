import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type MouseEvent,
} from "react";
import { ChevronDown, ChevronUp, Copy, Pin, X } from "lucide-react";
import type { ReaderLine } from "./useReaderStore";
import { dictionary, mining, toAppError } from "../../lib/tauri";
import type { DictionaryMatch, KnownState } from "../../types/models";

type Hit = {
  key: string;
  start: number;
  x: number;
  top: number;
  bottom: number;
};
type Result = Hit & {
  matches: DictionaryMatch[];
  index: number;
  pinned: boolean;
};
const labels = {
  new: "Nueva",
  young: "Aprendiendo",
  mature: "Conocida",
  mastered: "Conocida",
  blacklisted: "Ignorada",
};

// DOM caret offsets are UTF-16 boundaries. Verify both adjacent glyphs since
// the right half of a glyph usually returns the insertion point after it.
function glyph(
  event: MouseEvent<HTMLParagraphElement>,
  key: string,
): Hit | null {
  const { currentTarget: element, clientX: x, clientY: y } = event;
  const doc = document as Document & {
    caretPositionFromPoint?: (
      x: number,
      y: number,
    ) => { offsetNode: Node; offset: number } | null;
  };
  const caret = doc.caretPositionFromPoint?.(x, y);
  const range = caret ? null : document.caretRangeFromPoint?.(x, y);
  const node = caret?.offsetNode ?? range?.startContainer;
  const offset = caret?.offset ?? range?.startOffset;
  if (!node || offset === undefined || !element.contains(node)) return null;
  const before = document.createRange();
  before.selectNodeContents(element);
  before.setEnd(node, offset);
  const boundary = Array.from(before.toString()).length;
  const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
  let base = 0;
  for (let part = walker.nextNode(); part; part = walker.nextNode()) {
    const chars = Array.from(part.textContent ?? "");
    for (const start of [boundary, boundary - 1]) {
      const local = start - base;
      const char = chars[local];
      if (!char || !char.trim()) continue;
      const at = chars.slice(0, local).join("").length;
      const r = document.createRange();
      r.setStart(part, at);
      r.setEnd(part, at + char.length);
      const rect = r.getBoundingClientRect();
      if (
        x >= rect.left &&
        x <= rect.right &&
        y >= rect.top &&
        y <= rect.bottom
      )
        return { key, start, x: rect.left, top: rect.top, bottom: rect.bottom };
    }
    base += chars.length;
  }
  return null;
}

export function useDictionary(lines: ReaderLine[]) {
  const [miningBusy, setMiningBusy] = useState(false);
  const [notice, setNotice] = useState("");
  const lock = useRef(false);
  useEffect(() => {
    const listener = mining.onMined(({ expression, reading, state }) =>
      set(
        (old) =>
          old && {
            ...old,
            matches: old.matches.map((m) =>
              m.expression === expression && m.reading === reading
                ? { ...m, knownState: state, inAnki: true }
                : m,
            ),
          },
      ),
    );
    return () => {
      void listener.then((stop) => stop());
    };
  }, []);
  useEffect(() => {
    if (!notice) return;
    const timeout = window.setTimeout(() => setNotice(""), 6500);
    return () => window.clearTimeout(timeout);
  }, [notice]);
  const [result, set] = useState<Result | null>(null);
  const [direct, setDirect] = useState(false);
  const [error, setError] = useState("");
  const pending = useRef<Hit | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const close = () => {
    window.clearTimeout(timer.current);
    pending.current = null;
    set(null);
    setError("");
  };
  useEffect(() => {
    void dictionary
      .preferences()
      .then((p) => setDirect(p.directHover))
      .catch((e) => setError(toAppError(e).message));
    const listener = dictionary.onHover(setDirect);
    return () => {
      void listener.then((stop) => stop());
      window.clearTimeout(timer.current);
    };
  }, []);
  const navigate = (delta: number) =>
    set(
      (old) =>
        old && {
          ...old,
          index: (old.index + delta + old.matches.length) % old.matches.length,
        },
    );
  useEffect(() => {
    function keydown(e: KeyboardEvent) {
      if (e.key === "Escape") close();
      if (result && ["ArrowUp", "ArrowDown"].includes(e.key)) {
        e.preventDefault();
        navigate(e.key === "ArrowUp" ? -1 : 1);
      }
    }
    function outside(e: PointerEvent) {
      if (!(e.target as Element).closest("[data-dictionary-popup]")) close();
    }
    window.addEventListener("keydown", keydown);
    window.addEventListener("pointerdown", outside);
    return () => {
      window.removeEventListener("keydown", keydown);
      window.removeEventListener("pointerdown", outside);
    };
  }, [result]);

  const pinned = !!result?.pinned;
  const hover = useCallback(
    (event: MouseEvent<HTMLParagraphElement>, key: string, text: string) => {
      if (pinned || (!direct && !event.shiftKey) || event.buttons) return;
      const hit = glyph(event, key);
      if (
        !hit ||
        (pending.current?.key === key && pending.current.start === hit.start)
      )
        return;
      window.clearTimeout(timer.current);
      pending.current = hit;
      // Coalesce pointer motion and ignore late responses from previous glyphs.
      timer.current = window.setTimeout(
        async () => {
          try {
            const matches = await dictionary.lookup(text, hit.start);
            if (pending.current !== hit) return;
            setError("");
            set(
              matches.length
                ? { ...hit, matches, index: 0, pinned: false }
                : null,
            );
          } catch (e) {
            if (pending.current === hit) setError(toAppError(e).message);
          }
        },
        direct ? 45 : 0,
      );
    },
    [pinned, direct],
  );
  const entry = result?.matches[result.index];
  const mine = useCallback(async () => {
    if (!result || !entry || lock.current) return;
    const line = lines.find((l) => l.key === result.key);
    if (!line) {
      setError("La línea ya no está disponible");
      return;
    }
    lock.current = true;
    setMiningBusy(true);
    setNotice("");
    setError("");
    try {
      const mined = await mining.mine({
        lineId: line.id,
        text: line.content,
        capturedAt: line.capturedAt,
        offset: result.start,
        entry,
      });
      const media = [
        mined.attachedImage ? "📷" : "",
        mined.attachedAudio ? "🔊" : "",
      ]
        .filter(Boolean)
        .join(" ");
      setNotice(
        [
          entry.expression + " · Minada ✓",
          media || "Solo texto",
          ...mined.warnings,
        ].join(" · "),
      );
    } catch (e) {
      setNotice(toAppError(e).message);
    } finally {
      lock.current = false;
      setMiningBusy(false);
    }
  }, [lines, result, entry]);
  useEffect(() => {
    const shortcut = (event: KeyboardEvent) => {
      if (
        !result ||
        event.repeat ||
        event.altKey ||
        event.ctrlKey ||
        event.metaKey ||
        event.key.toLowerCase() !== "m" ||
        (event.target as Element)?.closest?.(
          "input,select,textarea,[contenteditable]",
        )
      )
        return;
      event.preventDefault();
      void mine();
    };
    window.addEventListener("keydown", shortcut);
    return () => window.removeEventListener("keydown", shortcut);
  }, [result, mine]);
  const mark = async (state: KnownState) => {
    if (!entry) return;
    try {
      await dictionary.mark(entry.expression, entry.reading, state);
      set(
        (old) =>
          old && {
            ...old,
            matches: old.matches.map((m) =>
              m.expression === entry.expression && m.reading === entry.reading
                ? { ...m, knownState: state }
                : m,
            ),
          },
      );
    } catch (e) {
      setError(toAppError(e).message);
    }
  };
  const popup = result && entry && (
    <DictionaryPopup
      key={result.key + "-" + result.start + "-" + result.index}
      result={result}
      entry={entry}
      close={close}
      navigate={navigate}
      pin={() => set((old) => old && { ...old, pinned: !old.pinned })}
      enter={() => {
        window.clearTimeout(timer.current);
        pending.current = result;
      }}
      mark={mark}
      mine={mine}
      busy={miningBusy}
    />
  );
  return {
    hover,
    result,
    length: entry?.matchLen ?? 0,
    popup: (
      <>
        {popup}
        {notice && (
          <button
            role="status"
            className="fixed bottom-4 left-3 right-3 z-[70] rounded-xl border border-amber-accent/30 bg-ink-900 p-3 text-xs text-amber-soft shadow-xl"
            onClick={() => setNotice("")}
          >
            {notice}
          </button>
        )}
      </>
    ),
    error,
    close,
  };
}

function Rank({ label, rank }: { label: string; rank: number | null }) {
  if (!rank) return null;
  const tier =
    rank <= 5000
      ? "text-emerald-300"
      : rank <= 20000
        ? "text-amber-soft"
        : "text-washi-300";
  return (
    <span className={`rounded bg-white/5 px-2 py-1 ${tier}`}>
      {label} #{rank.toLocaleString()}
    </span>
  );
}

function DictionaryPopup({
  result,
  entry,
  close,
  navigate,
  pin,
  enter,
  mark,
  mine,
  busy,
}: {
  mine: () => void;
  busy: boolean;
  result: Result;
  entry: DictionaryMatch;
  close: () => void;
  navigate: (n: number) => void;
  pin: () => void;
  enter: () => void;
  mark: (state: KnownState) => void;
}) {
  const panel = useRef<HTMLDivElement>(null);
  const [copied, setCopied] = useState("");
  useLayoutEffect(() => {
    const el = panel.current!;
    function place() {
      const below = result.bottom + 5;
      const top =
        below + el.offsetHeight <= innerHeight - 8
          ? below
          : result.top - el.offsetHeight - 5;
      el.style.top =
        Math.max(8, Math.min(innerHeight - el.offsetHeight - 8, top)) + "px";
      el.style.left =
        Math.max(8, Math.min(innerWidth - el.offsetWidth - 8, result.x)) + "px";
    }
    place();
    el.scrollTop = 0;
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, [result]);
  const known =
    entry.knownState === "mastered" || entry.knownState === "mature";
  const ignored = entry.knownState === "blacklisted";
  return (
    <div
      ref={panel}
      data-dictionary-popup
      role="dialog"
      aria-label="Diccionario"
      onMouseEnter={enter}
      className="fixed z-50 max-h-[min(62vh,480px)] w-[min(370px,calc(100vw-16px))] overflow-y-auto rounded-2xl border border-amber-accent/30 bg-ink-900 p-4 text-xs text-washi-300 shadow-2xl shadow-black/70 [&_button]:rounded-md [&_button]:p-1.5 [&_button:hover]:bg-white/10"
    >
      <div className="flex items-center gap-1">
        <button title="Entrada anterior" onClick={() => navigate(-1)}>
          <ChevronUp size={15} />
        </button>
        {result.index + 1} / {result.matches.length}
        <button title="Entrada siguiente" onClick={() => navigate(1)}>
          <ChevronDown size={15} />
        </button>
        <button
          className="ml-auto"
          title="Fijar"
          aria-pressed={result.pinned}
          onClick={pin}
        >
          <Pin
            size={15}
            className={result.pinned ? "fill-amber-soft text-amber-soft" : ""}
          />
        </button>
        <button title="Cerrar (Esc)" onClick={close}>
          <X size={16} />
        </button>
      </div>
      <div className="my-2 wrap-anywhere" lang="ja">
        <strong className="mr-3 text-2xl text-washi-100">
          {entry.expression}
        </strong>
        <span className="text-base text-amber-soft">{entry.reading}</span>
      </div>
      {entry.deinflectionChain.length > 0 && (
        <p>
          {entry.matchedText} · {entry.deinflectionChain.join(" ← ")}
        </p>
      )}
      <div className="my-3 flex flex-wrap items-center gap-2">
        <Rank label="VN" rank={entry.jitenVnRank} />
        <Rank label="Global" rank={entry.jitenGlobalRank} />
        <span className="rounded bg-amber-accent/10 px-2 py-1 text-amber-soft">
          {labels[entry.knownState]}
        </span>
      </div>
      <p className="text-washi-500">{entry.posTags.join(" · ")}</p>
      <ol
        key={result.key + result.start + "-" + result.index}
        className="my-3 max-h-44 list-decimal space-y-2 overflow-y-auto pl-5 text-sm leading-relaxed whitespace-pre-line text-washi-100"
      >
        {entry.glosses.map((g, i) => (
          <li key={i}>{g}</li>
        ))}
      </ol>
      <div className="flex flex-wrap items-center gap-1 border-t border-white/10 pt-2">
        <button
          className="text-amber-soft"
          onClick={() => mark(known ? "new" : "mastered")}
        >
          {known ? "Marcar nueva" : "Conocida"}
        </button>
        <button onClick={() => mark(ignored ? "new" : "blacklisted")}>
          {ignored ? "Restaurar" : "Ignorar"}
        </button>
        <button
          title="Copiar palabra"
          onClick={() =>
            void navigator.clipboard.writeText(entry.expression).then(
              () => setCopied("Copiada"),
              () => setCopied("Error al copiar"),
            )
          }
        >
          {copied || <Copy size={14} />}
        </button>
        <button
          disabled={busy}
          title="Minar a Anki (M)"
          className="bg-amber-accent/15 text-amber-soft disabled:opacity-60"
          onClick={mine}
        >
          {busy ? "Minando…" : "Minar a Anki · M"}
        </button>
        {entry.inAnki && <small className="text-washi-500">Ya en Anki</small>}
      </div>
    </div>
  );
}
