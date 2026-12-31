import { dictionary } from "../../lib/tauri";
import { memo, useEffect, useRef, useState, type MouseEvent } from "react";
import { Check, Copy, Trash2 } from "lucide-react";

import { useI18n } from "../../i18n";
import { formatTimeOfDay } from "../../lib/format";
import type { ReaderLine } from "./useReaderStore";

interface ReaderLineItemProps {
  vocabularyVersion: number;
  line: ReaderLine;
  onHover: (
    event: MouseEvent<HTMLParagraphElement>,
    key: string,
    text: string,
  ) => void;
  highlight?: { start: number; length: number };
  fontSize: number;
  lineHeight: number;
  fontFamily: string;
  onDelete: (line: ReaderLine) => void;
}

// Keep the text in one paragraph so DOM ranges remain valid across highlights.
export const ReaderLineItem = memo(function ReaderLineItem({
  line,
  vocabularyVersion,
  fontSize,
  lineHeight,
  fontFamily,
  onDelete,
  onHover,
  highlight,
}: ReaderLineItemProps) {
  const { t } = useI18n();
  const paragraph = useRef<HTMLParagraphElement>(null);
  const [ranges, setRanges] = useState<[number, number][]>([]);
  useEffect(() => {
    const node = paragraph.current;
    if (!node) return;
    let active = true;
    const observer = new IntersectionObserver(entries => {
      if (!entries.some(e => e.isIntersecting)) return;
      observer.disconnect();
      void dictionary.unknown(line.content).then(words => {
        if (active) setRanges(words);
      }).catch(() => { if (active) setRanges([]); });
    });
    observer.observe(node);
    return () => {
      active = false;
      observer.disconnect();
    };
  }, [line.content, vocabularyVersion]);

  function renderText() {
    if (!highlight && !ranges.length) return line.content;
    const chars = Array.from(line.content);
    const edges = new Set([0, chars.length, ...ranges.flat()]);
    if (highlight) {
      edges.add(highlight.start);
      edges.add(highlight.start + highlight.length);
    }
    const sorted = [...edges].sort((a, b) => a - b);
    return sorted.slice(0, -1).map((start, i) => {
      const selected = highlight && start >= highlight.start && start < highlight.start + highlight.length;
      const unknown = ranges.some(([a, b]) => start >= a && start < b);
      const style = selected ? "rounded bg-amber-accent/20 text-amber-soft" : "";
      return <span key={start} className={unknown ? style + " underline decoration-amber-400/70 underline-offset-4" : style}>{chars.slice(start, sorted[i + 1]).join("")}</span>;
    });
  }
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(line.content);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // Clipboard may be unavailable in restricted contexts.
    }
  };

  return (
    <article
      data-line-id={line.id > 0 ? line.id : undefined}
      data-char-count={line.charCount}
      data-captured-at={line.capturedAt}
      className="kotozumi-reader-line group relative rounded-xl border border-transparent px-3 py-2 transition-colors hover:border-white/[0.06] hover:bg-white/[0.03]"
    >
      {/* Hover actions: copy or delete garbage line */}
      <div className="absolute top-1.5 right-1.5 flex items-center gap-1 rounded-lg border border-white/10 bg-ink-900/95 p-0.5 opacity-0 shadow-md transition-opacity group-focus-within:opacity-100 group-hover:opacity-100">
        <button
          type="button"
          onClick={() => void handleCopy()}
          title={t("reader.copyLine")}
          aria-label={t("reader.copyLine")}
          className="rounded-md p-1 text-washi-300 transition-colors hover:bg-white/10 hover:text-washi-100"
        >
          {copied ? (
            <Check className="h-3 w-3 text-emerald-400" />
          ) : (
            <Copy className="h-3 w-3" />
          )}
        </button>
        <button
          type="button"
          onClick={() => onDelete(line)}
          title={t("reader.deleteLineTip")}
          aria-label={t("reader.deleteLineAria")}
          className="rounded-md p-1 text-washi-300 transition-colors hover:bg-rose-500/20 hover:text-rose-300"
        >
          <Trash2 className="h-3 w-3" />
        </button>
      </div>

      {/* Main Japanese text block */}
      <p
        ref={paragraph}
        onMouseMove={(e) => onHover(e, line.key, line.content)}
        className="kotozumi-line-text pr-10 break-words whitespace-pre-wrap text-washi-100 select-text"
        style={{
          fontSize: `${fontSize}px`,
          lineHeight,
          fontFamily,
        }}
      >
        {renderText()}
      </p>

      {/* Subtle line metadata */}
      <div className="mt-1 flex items-center gap-2 font-mono text-[10px] text-washi-500/70 opacity-60 transition-opacity group-hover:opacity-100">
        <span>{formatTimeOfDay(line.capturedAt)}</span>
        <span>·</span>
        <span>
          {line.charCount} {t("format.charsShort")}
        </span>
      </div>
    </article>
  );
});
