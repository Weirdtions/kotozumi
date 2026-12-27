import { useEffect, useState } from "react";
import { BookOpen } from "lucide-react";

import { coverSrc } from "../lib/tauri";

interface CoverArtworkProps {
  title: string;
  originalTitle?: string | null;
  localPath?: string | null;
  remoteUrl?: string | null;
  cacheKey?: string | null;
  className?: string;
  compact?: boolean;
}

/**
 * Displays a local cached cover (via Tauri asset protocol) or remote preview URL,
 * with a clean Japanese typographic fallback when no image is available.
 */
export function CoverArtwork({
  title,
  originalTitle,
  localPath,
  remoteUrl,
  cacheKey,
  className = "",
  compact = false,
}: CoverArtworkProps) {
  const src = localPath ? coverSrc(localPath, cacheKey) : (remoteUrl ?? null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    setFailed(false);
  }, [src]);

  if (src && !failed) {
    return (
      <img
        src={src}
        alt={title}
        loading="lazy"
        onError={() => setFailed(true)}
        className={`h-full w-full object-cover ${className}`}
      />
    );
  }

  const displayMark = (originalTitle?.trim() || title.trim() || "言").slice(0, compact ? 2 : 12);

  return (
    <div
      className={`relative flex h-full w-full flex-col items-center justify-center overflow-hidden bg-gradient-to-br from-ink-800 via-ink-850 to-ink-950 p-3 text-center ${className}`}
    >
      {/* Subtle paper-grid texture */}
      <div
        className="pointer-events-none absolute inset-0 opacity-[0.06]"
        style={{
          backgroundImage:
            "linear-gradient(to right, #f3f1eb 1px, transparent 1px), linear-gradient(to bottom, #f3f1eb 1px, transparent 1px)",
          backgroundSize: compact ? "14px 14px" : "22px 22px",
        }}
      />
      <div className="pointer-events-none absolute -top-8 -right-8 h-24 w-24 rounded-full bg-amber-accent/10 blur-2xl" />

      <div className="relative flex flex-col items-center gap-2">
        <div
          className={`flex items-center justify-center rounded-xl border border-white/10 bg-ink-900/80 text-amber-soft/80 ${
            compact ? "h-8 w-8" : "h-11 w-11"
          }`}
        >
          <BookOpen className={compact ? "h-4 w-4" : "h-5 w-5"} />
        </div>
        {!compact && (
          <p className="line-clamp-3 max-w-[88%] text-xs font-medium leading-relaxed text-washi-300/80">
            {displayMark}
          </p>
        )}
      </div>
    </div>
  );
}
