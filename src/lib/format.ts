import { getLocale, translate } from "../i18n";

export interface DifficultyBadge {
  scoreText: string;
  label: string;
  className: string;
}

/** Formats Jiten's 0–5 difficulty score into a colour-coded tier badge. */
export function describeDifficulty(score: number | null): DifficultyBadge | null {
  if (score === null || Number.isNaN(score)) return null;
  const scoreText = score.toFixed(1);

  if (score < 1.5) {
    return {
      scoreText,
      label: translate("format.diff.beginner"),
      className: "bg-emerald-950/85 text-emerald-300 border-emerald-500/35",
    };
  }
  if (score < 2.5) {
    return {
      scoreText,
      label: translate("format.diff.easy"),
      className: "bg-teal-950/85 text-teal-300 border-teal-500/35",
    };
  }
  if (score < 3.5) {
    return {
      scoreText,
      label: translate("format.diff.intermediate"),
      className: "bg-amber-950/85 text-amber-300 border-amber-500/40",
    };
  }
  if (score < 4.5) {
    return {
      scoreText,
      label: translate("format.diff.hard"),
      className: "bg-orange-950/85 text-orange-300 border-orange-500/40",
    };
  }
  return {
    scoreText,
    label: translate("format.diff.advanced"),
    className: "bg-rose-950/85 text-rose-300 border-rose-500/40",
  };
}

export function formatCoverage(pct: number | null): string {
  if (pct === null || Number.isNaN(pct)) return "—";
  return `${Math.min(100, Math.max(0, pct)).toFixed(1)}%`;
}

export function coverageBarColor(pct: number | null): string {
  if (pct === null) return "bg-ink-600";
  if (pct >= 90) return "bg-emerald-400";
  if (pct >= 80) return "bg-teal-400";
  if (pct >= 65) return "bg-amber-400";
  return "bg-orange-400";
}

export function formatCharCount(count: number | null): string | null {
  if (count === null || count <= 0) return null;
  const unit = translate("format.charsShort");
  if (count >= 1_000_000) return `${(count / 1_000_000).toFixed(2)}M ${unit}`;
  if (count >= 1_000) return `${(count / 1_000).toFixed(1)}k ${unit}`;
  return `${count} ${unit}`;
}

export function formatPlaytime(seconds: number): string {
  if (seconds <= 0) return translate("format.noTime");
  if (seconds < 60) return translate("format.lessThanMin");
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (hours === 0) return translate("format.minutes", { m: minutes });
  return minutes > 0
    ? translate("format.hoursMinutes", { h: hours, m: minutes })
    : translate("format.hoursOnly", { h: hours });
}

export function formatRelativeDate(iso: string | null): string {
  if (!iso) return translate("format.never");
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "—";

  const diffMs = Date.now() - date.getTime();
  const diffMin = Math.floor(diffMs / 60_000);
  if (diffMin < 1) return translate("format.justNow");
  if (diffMin < 60) return translate("format.minsAgo", { n: diffMin });
  const diffHours = Math.floor(diffMin / 60);
  if (diffHours < 24) return translate("format.hoursAgo", { n: diffHours });
  const diffDays = Math.floor(diffHours / 24);
  if (diffDays === 1) return translate("format.yesterday");
  if (diffDays < 7) return translate("format.daysAgo", { n: diffDays });

  return date.toLocaleDateString(getLocale(), {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
}

export function formatInt(value: number): string {
  return Math.round(value).toLocaleString(getLocale());
}

export function formatCompactNumber(value: number): string {
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(2)}M`;
  if (value >= 10_000) return `${(value / 1_000).toFixed(1)}k`;
  return Math.round(value).toLocaleString(getLocale());
}

export function formatHours(hours: number | null): string {
  if (hours === null || !Number.isFinite(hours)) return "—";
  if (hours <= 0) return translate("format.hoursCompact", { h: 0 });
  if (hours < 0.1) return translate("format.lessThanTenthHour");
  if (hours >= 100) return translate("format.hoursCompact", { h: Math.round(hours) });
  return translate("format.hoursCompact", { h: hours.toFixed(1) });
}

export function formatTimeOfDay(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleTimeString(getLocale(), {
    hour: "2-digit",
    minute: "2-digit",
  });
}
