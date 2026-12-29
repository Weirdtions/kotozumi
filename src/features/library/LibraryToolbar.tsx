import { useEffect, useRef, useState } from "react";
import { ArrowUpDown, Plus, RefreshCw, Search, SlidersHorizontal, X } from "lucide-react";

import { useI18n, type TranslationKey } from "../../i18n";
import { useLibraryStore } from "../../store/useLibraryStore";
import type { VnSort } from "../../types/models";

interface LibraryToolbarProps {
  onAddVn: () => void;
}

const SORT_OPTIONS: Array<{ value: VnSort; key: TranslationKey }> = [
  { value: "coverageDesc", key: "library.sort.coverageDesc" },
  { value: "difficultyAsc", key: "library.sort.difficultyAsc" },
  { value: "difficultyDesc", key: "library.sort.difficultyDesc" },
  { value: "lastPlayed", key: "library.sort.lastPlayed" },
  { value: "title", key: "library.sort.title" },
];

function parseOptionalNumber(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const n = Number(trimmed);
  return Number.isFinite(n) ? n : null;
}

export function LibraryToolbar({ onAddVn }: LibraryToolbarProps) {
  const { t } = useI18n();
  const filter = useLibraryStore((s) => s.filter);
  const setFilter = useLibraryStore((s) => s.setFilter);
  const resetFilters = useLibraryStore((s) => s.resetFilters);
  const refreshLibrary = useLibraryStore((s) => s.refreshLibrary);
  const libraryRefresh = useLibraryStore((s) => s.libraryRefresh);
  const vnsCount = useLibraryStore((s) => s.vns.length);

  const [searchInput, setSearchInput] = useState(filter.search ?? "");
  const [filtersOpen, setFiltersOpen] = useState(false);
  const debounceRef = useRef<number | null>(null);

  useEffect(() => {
    setSearchInput(filter.search ?? "");
  }, [filter.search]);

  useEffect(() => {
    return () => {
      if (debounceRef.current !== null) window.clearTimeout(debounceRef.current);
    };
  }, []);

  const handleSearchChange = (value: string) => {
    setSearchInput(value);
    if (debounceRef.current !== null) window.clearTimeout(debounceRef.current);
    debounceRef.current = window.setTimeout(() => {
      setFilter({ search: value });
    }, 140);
  };

  const clearSearch = () => {
    setSearchInput("");
    if (debounceRef.current !== null) window.clearTimeout(debounceRef.current);
    setFilter({ search: "" });
  };

  const activeRangeCount = [
    filter.minDifficulty,
    filter.maxDifficulty,
    filter.minCoverage,
    filter.maxCoverage,
  ].filter((v) => v !== null && v !== undefined).length;

  const hasAnyFilter = Boolean(filter.search?.trim()) || activeRangeCount > 0;
  const isRefreshingAll = libraryRefresh !== null;

  return (
    <header className="library-tools shrink-0 border-b border-white/[0.06] bg-ink-900/70 px-6 py-4 backdrop-blur-md">
      <div className="flex flex-wrap items-center gap-3">
        {/* Search */}
        <div className="relative min-w-[220px] flex-1">
          <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-washi-500" />
          <input
            type="text"
            value={searchInput}
            onChange={(e) => handleSearchChange(e.target.value)}
            placeholder={t("library.searchPlaceholder")}
            className="w-full rounded-xl border border-white/[0.08] bg-ink-850 py-2 pr-8 pl-9 text-sm text-washi-100 placeholder-washi-500 outline-none transition-colors focus:border-amber-accent/60 focus:bg-ink-800"
          />
          {searchInput && (
            <button
              type="button"
              onClick={clearSearch}
              aria-label={t("library.clearSearch")}
              className="absolute top-1/2 right-2.5 -translate-y-1/2 rounded p-0.5 text-washi-500 hover:bg-white/10 hover:text-washi-100"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          )}
        </div>

        {/* Range filters toggle */}
        <button
          type="button"
          title={t("library.filters")}
          aria-label={t("library.filters")}
          aria-expanded={filtersOpen}
          onClick={() => setFiltersOpen((o) => !o)}
          className={`flex items-center gap-2 rounded-xl border px-3 py-2 text-sm transition-colors ${
            filtersOpen || activeRangeCount > 0
              ? "border-amber-accent/50 bg-amber-accent/12 text-amber-soft"
              : "border-white/[0.08] bg-ink-850 text-washi-300 hover:border-white/15 hover:text-washi-100"
          }`}
        >
          <SlidersHorizontal className="h-4 w-4" />
          <span>{t("library.filters")}</span>
          {activeRangeCount > 0 && (
            <span className="rounded-md bg-amber-accent px-1.5 py-0.2 font-mono text-[11px] font-semibold text-ink-950">
              {activeRangeCount}
            </span>
          )}
        </button>

        {/* Sort selector */}
        <div className="relative flex items-center">
          <ArrowUpDown className="pointer-events-none absolute left-3 h-3.5 w-3.5 text-washi-500" />
          <select
            aria-label={t("library.sortAria")}
            value={filter.sort}
            onChange={(e) => setFilter({ sort: e.target.value as VnSort })}
            className="appearance-none rounded-xl border border-white/[0.08] bg-ink-850 py-2 pr-8 pl-8 text-sm text-washi-100 outline-none transition-colors hover:border-white/15 focus:border-amber-accent/60"
          >
            {SORT_OPTIONS.map((opt) => (
              <option key={opt.value} value={opt.value} className="bg-ink-900 text-washi-100">
                {t(opt.key)}
              </option>
            ))}
          </select>
        </div>

        {/* Refresh all Jiten metadata */}
        <button
          type="button"
          disabled={isRefreshingAll}
          onClick={() => void refreshLibrary()}
          title={t("library.syncJitenTip")}
          className="flex items-center gap-2 rounded-xl border border-white/[0.08] bg-ink-850 px-3 py-2 text-sm text-washi-300 transition-colors hover:border-white/15 hover:text-washi-100 disabled:opacity-50"
        >
          <RefreshCw className={`h-4 w-4 ${isRefreshingAll ? "animate-spin text-amber-soft" : ""}`} />
          <span className="hidden xl:inline">{t("library.syncJiten")}</span>
        </button>

        {/* Add VN */}
        <button
          type="button"
          title={t("library.addVn")}
          aria-label={t("library.addVn")}
          onClick={onAddVn}
          className="flex items-center gap-1.5 rounded-xl bg-amber-accent px-4 py-2 text-sm font-semibold text-ink-950 shadow-sm shadow-amber-accent/20 transition-colors hover:bg-amber-soft"
        >
          <Plus className="h-4 w-4 stroke-[2.5]" />
          <span>{t("library.addVn")}</span>
        </button>
      </div>

      {/* Collapsible range filter panel */}
      {filtersOpen && (
        <div className="mt-3 flex flex-wrap items-end gap-4 rounded-xl border border-white/[0.07] bg-ink-850/90 px-4 py-3">
          {/* Difficulty range */}
          <div className="flex flex-col gap-1">
            <span className="text-[11px] font-medium tracking-wide text-washi-500 uppercase">
              {t("library.filterDiffLabel")}
            </span>
            <div className="flex items-center gap-2">
              <input
                type="number"
                step="0.5"
                min="0"
                max="5"
                placeholder={t("library.min")}
                value={filter.minDifficulty ?? ""}
                onChange={(e) => setFilter({ minDifficulty: parseOptionalNumber(e.target.value) })}
                className="w-20 rounded-lg border border-white/10 bg-ink-900 px-2.5 py-1.5 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
              />
              <span className="text-xs text-washi-500">{t("library.rangeTo")}</span>
              <input
                type="number"
                step="0.5"
                min="0"
                max="5"
                placeholder={t("library.max")}
                value={filter.maxDifficulty ?? ""}
                onChange={(e) => setFilter({ maxDifficulty: parseOptionalNumber(e.target.value) })}
                className="w-20 rounded-lg border border-white/10 bg-ink-900 px-2.5 py-1.5 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
              />
            </div>
          </div>

          {/* Coverage range */}
          <div className="flex flex-col gap-1">
            <span className="text-[11px] font-medium tracking-wide text-washi-500 uppercase">
              {t("library.filterCovLabel")}
            </span>
            <div className="flex items-center gap-2">
              <input
                type="number"
                step="5"
                min="0"
                max="100"
                placeholder={t("library.minPct")}
                value={filter.minCoverage ?? ""}
                onChange={(e) => setFilter({ minCoverage: parseOptionalNumber(e.target.value) })}
                className="w-20 rounded-lg border border-white/10 bg-ink-900 px-2.5 py-1.5 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
              />
              <span className="text-xs text-washi-500">{t("library.rangeTo")}</span>
              <input
                type="number"
                step="5"
                min="0"
                max="100"
                placeholder={t("library.maxPct")}
                value={filter.maxCoverage ?? ""}
                onChange={(e) => setFilter({ maxCoverage: parseOptionalNumber(e.target.value) })}
                className="w-20 rounded-lg border border-white/10 bg-ink-900 px-2.5 py-1.5 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
              />
            </div>
          </div>

          <div className="ml-auto flex items-center gap-3">
            <span className="text-xs text-washi-500">
              {vnsCount === 1
                ? t("library.resultOne")
                : t("library.resultMany", { count: vnsCount })}
            </span>
            {hasAnyFilter && (
              <button
                type="button"
                onClick={resetFilters}
                className="rounded-lg border border-white/10 px-2.5 py-1.5 text-xs font-medium text-washi-300 transition-colors hover:bg-white/10 hover:text-washi-100"
              >
                {t("library.clearFilters")}
              </button>
            )}
          </div>
        </div>
      )}
    </header>
  );
}
