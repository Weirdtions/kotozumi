import { useLibraryStore } from "../../store/useLibraryStore";
import { Clock, Link2, Pencil, Play, RefreshCw, Trash2 } from "lucide-react";

import { CoverArtwork } from "../../components/CoverArtwork";
import { useI18n } from "../../i18n";
import {
  coverageBarColor,
  describeDifficulty,
  formatCharCount,
  formatCoverage,
  formatPlaytime,
  formatRelativeDate,
} from "../../lib/format";
import type { Vn } from "../../types/models";

interface VnCardProps {
  vn: Vn;
  isRunning: boolean;
  isRefreshing: boolean;
  onLaunch: (vn: Vn) => void;
  onLinkExecutable: (vn: Vn) => void;
  onEdit: (vn: Vn) => void;
  onRefresh: (vn: Vn) => void;
  onDelete: (vn: Vn) => void;
}

export function VnCard({
  vn,
  isRunning,
  isRefreshing,
  onLaunch,
  onLinkExecutable,
  onEdit,
  onRefresh,
  onDelete,
}: VnCardProps) {
  const { t } = useI18n();
  const launching = useLibraryStore(s => s.launching[vn.id]);
  const isUnlinked = !vn.exePath.trim();
  const difficulty = describeDifficulty(vn.difficultyScore);
  const coverageWidth = vn.coveragePct !== null ? Math.min(100, Math.max(0, vn.coveragePct)) : 0;
  const charLabel = formatCharCount(vn.totalCharsJiten);
  const showOriginal =
    vn.originalTitle && vn.originalTitle.trim().toLowerCase() !== vn.title.trim().toLowerCase();

  const coverageTitle =
    vn.coveragePct !== null
      ? `${t("vnCard.coverageTipTotal", { total: formatCoverage(vn.coveragePct) })}${
          vn.uniqueCoveragePct !== null
            ? t("vnCard.coverageTipUnique", { unique: formatCoverage(vn.uniqueCoveragePct) })
            : ""
        }${charLabel ? ` · ${charLabel}` : ""}`
      : vn.jitenDeckId !== null
        ? t("vnCard.coverageTipNeedKey")
        : t("vnCard.coverageTipUnlinked");

  return (
    <article
      className={`group relative flex flex-col overflow-hidden rounded-2xl border bg-ink-850/90 transition-all duration-200 hover:-translate-y-0.5 hover:shadow-xl hover:shadow-black/50 ${
        isRunning
          ? "border-emerald-500/50 ring-1 ring-emerald-500/25"
          : "border-white/[0.07] hover:border-white/20"
      }`}
    >
      {/* Portrait cover area */}
      <div className="relative aspect-[2/3] w-full overflow-hidden bg-ink-900">
        <CoverArtwork
          title={vn.title}
          originalTitle={vn.originalTitle}
          localPath={vn.coverLocalPath}
          remoteUrl={vn.coverRemoteUrl}
          cacheKey={vn.lastJitenSyncAt}
          className="transition-transform duration-300 group-hover:scale-[1.03]"
        />

        {/* Top gradient for badges */}
        <div className="pointer-events-none absolute inset-x-0 top-0 h-20 bg-gradient-to-b from-black/75 via-black/30 to-transparent" />
        {/* Bottom gradient for Play CTA */}
        <div className="pointer-events-none absolute inset-x-0 bottom-0 h-28 bg-gradient-to-t from-ink-950/95 via-ink-950/45 to-transparent" />

        {/* Top-left: Jiten Difficulty badge + Unlinked badge */}
        <div className="absolute top-2.5 left-2.5 flex flex-wrap items-center gap-1.5">
          {difficulty ? (
            <span
              title={t("vnCard.diffTip", { score: difficulty.scoreText, label: difficulty.label })}
              className={`inline-flex items-center gap-1 rounded-lg border px-2 py-0.5 font-mono text-[11px] font-semibold backdrop-blur-md ${difficulty.className}`}
            >
              <span className="opacity-75">{t("vnCard.diffShort")}</span>
              <span>{difficulty.scoreText}</span>
            </span>
          ) : vn.jitenDeckId !== null ? (
            <span className="rounded-lg border border-white/15 bg-black/55 px-2 py-0.5 text-[10px] font-medium text-washi-300 backdrop-blur-md">
              Jiten
            </span>
          ) : null}
          {isUnlinked && (
            <span
              title={t("vnCard.linkExecutableTip")}
              className="rounded-lg border border-sky-400/35 bg-sky-950/85 px-2 py-0.5 text-[10px] font-medium text-sky-200 backdrop-blur-md"
            >
              {t("vnCard.unlinkedBadge")}
            </span>
          )}
        </div>

        {/* Top-right: Running badge OR quick actions */}
        <div className="absolute top-2.5 right-2.5 flex items-center gap-1">
          {isRunning ? (
            <span className="inline-flex items-center gap-1.5 rounded-lg border border-emerald-400/40 bg-emerald-950/90 px-2 py-0.5 text-[11px] font-semibold text-emerald-300 backdrop-blur-md">
              <span className="relative flex h-1.5 w-1.5">
                <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-emerald-400 opacity-75" />
                <span className="relative inline-flex h-1.5 w-1.5 rounded-full bg-emerald-400" />
              </span>
              {t("vnCard.playing")}
            </span>
          ) : (
            <div className="flex items-center gap-1 opacity-0 transition-opacity duration-150 group-focus-within:opacity-100 group-hover:opacity-100">
              {vn.jitenDeckId !== null && (
                <button
                  type="button"
                  disabled={isRefreshing}
                  onClick={() => onRefresh(vn)}
                  title={t("vnCard.refreshTip")}
                  aria-label={t("vnCard.refreshAria", { title: vn.title })}
                  className="rounded-lg border border-white/15 bg-ink-950/80 p-1.5 text-washi-300 backdrop-blur-md transition-colors hover:border-amber-accent/50 hover:text-amber-soft disabled:opacity-50"
                >
                  <RefreshCw className={`h-3.5 w-3.5 ${isRefreshing ? "animate-spin text-amber-soft" : ""}`} />
                </button>
              )}
              <button
                type="button"
                onClick={() => onEdit(vn)}
                title={t("vnCard.editTip")}
                aria-label={t("vnCard.editAria", { title: vn.title })}
                className="rounded-lg border border-white/15 bg-ink-950/80 p-1.5 text-washi-300 backdrop-blur-md transition-colors hover:border-white/30 hover:text-washi-100"
              >
                <Pencil className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => onDelete(vn)}
                title={t("vnCard.deleteTip")}
                aria-label={t("vnCard.deleteAria", { title: vn.title })}
                className="rounded-lg border border-white/15 bg-ink-950/80 p-1.5 text-washi-300 backdrop-blur-md transition-colors hover:border-rose-500/50 hover:text-rose-400"
              >
                <Trash2 className="h-3.5 w-3.5" />
              </button>
            </div>
          )}
        </div>

        {/* Bottom Play OR Link local executable button */}
        <div className="absolute inset-x-2.5 bottom-2.5 flex items-center justify-between gap-2">
          {isUnlinked ? (
            <button
              type="button"
              onClick={() => onLinkExecutable(vn)}
              title={t("vnCard.linkExecutableTip")}
              className="flex w-full items-center justify-center gap-1.5 rounded-xl border border-sky-400/40 bg-sky-950/90 px-3 py-2 text-xs font-semibold text-sky-200 shadow-lg backdrop-blur-md transition-colors hover:border-sky-300/60 hover:bg-sky-900/90"
            >
              <Link2 className="h-3.5 w-3.5 shrink-0" />
              <span className="truncate">{t("vnCard.linkExecutable")}</span>
            </button>
          ) : (
            <button
              type="button"
              disabled={isRunning || launching}
              onClick={() => onLaunch(vn)}
              className={`flex w-full items-center justify-center gap-1.5 rounded-xl px-3 py-2 text-xs font-semibold shadow-lg transition-all ${
                isRunning
                  ? "cursor-default border border-emerald-500/35 bg-emerald-950/85 text-emerald-300"
                  : "bg-amber-accent/95 text-ink-950 opacity-95 hover:bg-amber-soft hover:opacity-100"
              }`}
            >
              <Play className="h-3.5 w-3.5 fill-current" />
              <span>{isRunning ? t("vnCard.playing") : launching ? t("common.loading") : t("vnCard.play")}</span>
            </button>
          )}
        </div>
      </div>

      {/* Metadata footer */}
      <div className="flex flex-1 flex-col justify-between gap-2.5 p-3">
        <div className="min-w-0">
          <h3
            title={vn.title}
            className="truncate text-sm font-semibold leading-snug text-washi-100"
          >
            {vn.title}
          </h3>
          {showOriginal ? (
            <p title={vn.originalTitle ?? undefined} className="mt-0.5 truncate text-[11px] text-washi-500">
              {vn.originalTitle}
            </p>
          ) : charLabel ? (
            <p className="mt-0.5 truncate font-mono text-[11px] text-washi-500">{charLabel}</p>
          ) : null}
        </div>

        {/* Vocabulary coverage bar */}
        <div title={coverageTitle} className="space-y-1">
          <div className="flex items-center justify-between text-[11px]">
            <span className="text-washi-500">{t("vnCard.coverage")}</span>
            <span className="font-mono font-medium tabular-nums text-washi-300">
              {formatCoverage(vn.coveragePct)}
            </span>
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/[0.07]">
            <div
              className={`h-full rounded-full transition-all duration-300 ${coverageBarColor(vn.coveragePct)}`}
              style={{ width: `${coverageWidth}%` }}
            />
          </div>
        </div>

        {/* Playtime + last played */}
        <div className="flex items-center justify-between gap-2 border-t border-white/[0.05] pt-2 text-[11px] text-washi-500">
          <span className="flex items-center gap-1 truncate">
            <Clock className="h-3 w-3 shrink-0 opacity-70" />
            <span className="truncate tabular-nums">{formatPlaytime(vn.totalActiveSeconds)}</span>
          </span>
          <span className="shrink-0 truncate">{formatRelativeDate(vn.lastPlayedAt)}</span>
        </div>
      </div>
    </article>
  );
}
