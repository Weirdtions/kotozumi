import { useEffect, useRef, useState, type FormEvent } from "react";
import {
  ChevronDown,
  ChevronRight,
  FolderOpen,
  Link2,
  Loader2,
  Search,
  Sparkles,
  Unlink,
  X,
} from "lucide-react";

import { CoverArtwork } from "../../components/CoverArtwork";
import { useI18n } from "../../i18n";
import { describeDifficulty, formatCharCount, formatCoverage } from "../../lib/format";
import { api, dialogs, games as gameApi, type SteamGame, toAppError } from "../../lib/tauri";
import { useLibraryStore } from "../../store/useLibraryStore";
import type { JitenDeckPreview, Vn, VnInput } from "../../types/models";

interface VnFormModalProps {
  open: boolean;
  editingVn: Vn | null;
  onClose: () => void;
}

export function VnFormModal({ open, editingVn, onClose }: VnFormModalProps) {
  const { t } = useI18n();
  const platform = useLibraryStore((s) => s.platform);
  const settings = useLibraryStore((s) => s.settings);
  const createVn = useLibraryStore((s) => s.createVn);
  const updateVn = useLibraryStore((s) => s.updateVn);

  const [steamId, setSteamId] = useState<number | null>(null);
  const [autoHook, setAutoHook] = useState(true);
  const [games, setGames] = useState<SteamGame[]>([]);
  const [showSteam, setShowSteam] = useState(false);
  const [filter, setFilter] = useState("");
  const [scanning, setScanning] = useState(false);
  const [arch, setArch] = useState("");
  const [exePath, setExePath] = useState("");
  const [title, setTitle] = useState("");
  const [titleWasManual, setTitleWasManual] = useState(false);
  const [originalTitle, setOriginalTitle] = useState("");
  const [launchArgs, setLaunchArgs] = useState("");
  const [wineBinary, setWineBinary] = useState("");
  const [winePrefix, setWinePrefix] = useState("");
  const [jitenDeckId, setJitenDeckId] = useState<number | null>(null);
  const [vndbId, setVndbId] = useState<string | null>(null);
  const [selectedDeck, setSelectedDeck] = useState<JitenDeckPreview | null>(null);

  const searchGeneration = useRef(0);
  const [jitenQuery, setJitenQuery] = useState("");
  const [jitenResults, setJitenResults] = useState<JitenDeckPreview[]>([]);
  const [searchingJiten, setSearchingJiten] = useState(false);
  const [jitenError, setJitenError] = useState<string | null>(null);
  const [jitenSearched, setJitenSearched] = useState(false);

  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    setArch("");
    if (open && exePath) void gameApi.detect(exePath).then(value => {
      if (active) setArch(value);
    }).catch(() => {});
    return () => { active = false; };
  }, [exePath, open]);

  useEffect(() => {
    if (!open) return;
    setSteamId(editingVn?.steamAppId ?? null);
    setAutoHook(editingVn?.autoHook ?? true);
    searchGeneration.current++;
    setSearchingJiten(false);
    setFilter("");
    setShowSteam(false);
    setGames([]);

    if (editingVn) {
      setExePath(editingVn.exePath);
      setTitle(editingVn.title);
      setTitleWasManual(true);
      setOriginalTitle(editingVn.originalTitle ?? "");
      setLaunchArgs(editingVn.launchArgs ?? "");
      setWineBinary(editingVn.wineBinary ?? "");
      setWinePrefix(editingVn.winePrefix ?? "");
      setJitenDeckId(editingVn.jitenDeckId);
      setVndbId(editingVn.vndbId);
      setSelectedDeck(null);
      setJitenQuery(editingVn.vndbId ?? editingVn.originalTitle ?? editingVn.title);
      setAdvancedOpen(
        Boolean(editingVn.launchArgs || editingVn.wineBinary || editingVn.winePrefix),
      );
    } else {
      setExePath("");
      setTitle("");
      setTitleWasManual(false);
      setOriginalTitle("");
      setLaunchArgs("");
      setWineBinary("");
      setWinePrefix("");
      setJitenDeckId(null);
      setVndbId(null);
      setSelectedDeck(null);
      setJitenQuery("");
      setAdvancedOpen(false);
    }
    setJitenResults([]);
    setJitenError(null);
    setJitenSearched(false);
    setFormError(null);
    setSubmitting(false);
  }, [open, editingVn]);

  if (!open) return null;

  const isLinuxCompat = platform?.usesCompatLayer ?? false;
  const defaultRunnerLabel = settings.defaultWineBinary || platform?.defaultRunner || "wine";

  const handlePickExe = async () => {
    try {
      const picked = await dialogs.pickExecutable(!isLinuxCompat);
      if (!picked) return;
      if (steamId) setWinePrefix("");
      setSteamId(null);
      setExePath(picked);
      setFormError(null);

      const suggested = await api.suggestTitle(picked);
      if (suggested) {
        if (!titleWasManual || !title.trim()) {
          setTitle(suggested);
          setTitleWasManual(false);
        }
        if (!jitenQuery.trim()) {
          setJitenQuery(suggested);
        }
      }
    } catch (err) {
      setFormError(toAppError(err).message);
    }
  };

  const handlePickPrefix = async () => {
    try {
      const picked = await dialogs.pickDirectory(t("dialog.pickWinePrefix"));
      if (picked) setWinePrefix(picked);
    } catch (err) {
      setFormError(toAppError(err).message);
    }
  };

  const handleSearchJiten = async (query = jitenQuery) => {
    const generation = ++searchGeneration.current;
    const q = query.trim();
    setJitenResults([]);
    setSearchingJiten(false);
    if (q.length < 2) {
      setJitenError(t("vnModal.searchMinError"));
      return;
    }
    setSearchingJiten(true);
    setJitenError(null);
    setJitenSearched(true);
    try {
      const results = await api.jitenSearch(q);
      if (generation === searchGeneration.current) setJitenResults(results);
    } catch (err) {
      if (generation !== searchGeneration.current) return;
      setJitenResults([]);
      setJitenError(toAppError(err).message);
    } finally {
      if (generation === searchGeneration.current) setSearchingJiten(false);
    }
  };

  const handleSelectDeck = (deck: JitenDeckPreview) => {
    setSelectedDeck(deck);
    setJitenDeckId(deck.deckId);
    setVndbId(deck.vndbId);
    if (!titleWasManual || !title.trim()) {
      setTitle(deck.englishTitle || deck.romajiTitle || deck.title);
    }
    if (deck.originalTitle) {
      setOriginalTitle(deck.originalTitle);
    }
  };

  const handleUnlinkDeck = () => {
    setSelectedDeck(null);
    setJitenDeckId(null);
    setVndbId(null);
  };

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setFormError(null);
    const allowEmptyExe = Boolean(editingVn && !editingVn.exePath.trim());
    if (!allowEmptyExe && !exePath.trim()) {
      setFormError(t("vnModal.errorMissingExe"));
      return;
    }
    if (!title.trim()) {
      setFormError(t("vnModal.errorMissingTitle"));
      return;
    }

    const payload: VnInput = {
      title: title.trim(),
      originalTitle: originalTitle.trim() || null,
      exePath: exePath.trim(),
      autoHook, steamAppId: steamId,
      launchArgs: launchArgs.trim() || null,
      winePrefix: isLinuxCompat ? winePrefix.trim() || null : null,
      wineBinary: isLinuxCompat ? wineBinary.trim() || null : null,
      jitenDeckId,
      vndbId,
    };

    setSubmitting(true);
    try {
      if (editingVn) {
        await updateVn(editingVn.id, payload);
      } else {
        await createVn(payload);
      }
      onClose();
    } catch (err) {
      setFormError(toAppError(err).message);
      setSubmitting(false);
    }
  };

  const selectedGame = games.find(g => g.appId === steamId);
  const results = games.filter(g => g.name.toLowerCase().includes(filter.trim().toLowerCase()));
  const importGame = (game: SteamGame) => {
    setSteamId(game.appId);
    setTitle(game.name);
    setTitleWasManual(true);
    setWinePrefix(game.prefix ?? "");
    setWineBinary("");
    setExePath(game.executables[0] ?? "");
    setShowSteam(false);
    setOriginalTitle("");
    handleUnlinkDeck();
    setJitenQuery(game.name);
    void handleSearchJiten(game.name);
  };

  const existingLinkedPreview =
    !selectedDeck && editingVn && jitenDeckId !== null && editingVn.jitenDeckId === jitenDeckId;

  const previewDifficulty = describeDifficulty(
    selectedDeck ? selectedDeck.difficulty : existingLinkedPreview ? editingVn.difficultyScore : null,
  );

  return (
    <div
      role="dialog"
      aria-modal="true"
      className="fixed inset-0 z-40 flex items-center justify-center bg-black/75 p-4 backdrop-blur-xs"
      onClick={() => {
        if (!submitting) onClose();
      }}
    >
      <div
        className="flex max-h-[90vh] w-full max-w-2xl flex-col overflow-hidden rounded-2xl border border-white/10 bg-ink-850 shadow-2xl shadow-black/70"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-white/[0.07] px-6 py-4">
          <div>
            <h2 className="text-base font-semibold text-washi-100">
              {editingVn ? t("vnModal.editTitle") : t("vnModal.addTitle")}
            </h2>
            <p className="text-xs text-washi-500">{t("vnModal.subtitle")}</p>
          </div>
          <button
            type="button"
            disabled={submitting}
            onClick={onClose}
            aria-label={t("vnModal.closeAria")}
            className="rounded-lg p-1.5 text-washi-500 hover:bg-white/10 hover:text-washi-100 disabled:opacity-40"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Scrollable body */}
        <form onSubmit={handleSubmit} className="flex flex-1 flex-col overflow-hidden">
          <div className="flex-1 space-y-5 overflow-y-auto px-6 py-5">
            {formError && (
              <div className="rounded-xl border border-rose-500/35 bg-rose-950/40 px-3.5 py-2.5 text-xs text-rose-200">
                {formError}
              </div>
            )}

            <div className="space-y-2 text-xs">
              <button type="button" disabled={scanning} className="rounded-lg border border-amber-accent/40 px-3 py-2 text-amber-soft hover:bg-amber-accent/10"
                onClick={async () => {
                  setShowSteam(!showSteam);
                  if (showSteam) return;
                  setScanning(true);
                  try { setGames(await gameApi.scan()); }
                  catch (e) { setFormError(toAppError(e).message); }
                  finally { setScanning(false); }
                }}>{scanning ? t("common.detecting") : t("engine.steam")}</button>
              {steamId && <span className="ml-3 text-washi-400">Steam · {steamId}</span>}
              {showSteam && !scanning && <div className="rounded-xl border border-white/10 bg-ink-950 p-2">
                <input type="search" autoFocus placeholder={t("engine.search")} value={filter}
                  onChange={e => setFilter(e.target.value)} onKeyDown={e => {if(e.key==="Enter") e.preventDefault()}}
                  className="mb-1 w-full rounded bg-ink-850 px-3 py-2"/>
                <div className="max-h-48 overflow-auto">
                  {!results.length && <p className="p-3 text-washi-400">{t("engine.none")}</p>}
                  {results.map(g => <button key={g.appId} type="button" disabled={!g.executables.length}
                    onClick={() => importGame(g)} className="block w-full rounded px-3 py-2 text-left hover:bg-ink-800 disabled:opacity-50">
                    {g.name}<span className="block truncate text-[11px] text-washi-500">{g.executables[0] ?? t("engine.missingExe")}</span>
                  </button>)}
                </div>
              </div>}
              {selectedGame && selectedGame.executables.length > 1 && <select className="w-full rounded-lg bg-ink-950 p-2"
                value={exePath} onChange={e => setExePath(e.target.value)}>
                {selectedGame.executables.map(path => <option key={path} value={path}>{path}</option>)}
              </select>}
              {selectedGame?.prefix && !selectedGame.prefixExists && <p className="text-amber-soft">{t("engine.protonMissing")}</p>}
              <label className="flex items-center gap-2 text-washi-300"><input type="checkbox" checked={autoHook} onChange={e => setAutoHook(e.target.checked)}/>{t("engine.vn")}</label>
            </div>
            {/* Executable picker */}
            <div className="space-y-1.5">
              <label className="block text-xs font-medium text-washi-300">
                {t("vnModal.exeLabel")} {arch && <span className="text-teal-300">· {arch === "unknown" ? t("engine.unknown") : arch}</span>} <span className="text-amber-soft">*</span>
              </label>
              <div className="flex gap-2">
                <input
                  type="text"
                  value={exePath}
                  onChange={(e) => { if (steamId) setWinePrefix(""); setSteamId(null); setExePath(e.target.value); }}
                  placeholder={
                    isLinuxCompat ? t("vnModal.exePlaceholderLinux") : t("vnModal.exePlaceholderWin")
                  }
                  className="min-w-0 flex-1 rounded-xl border border-white/10 bg-ink-900 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                />
                <button
                  type="button"
                  onClick={() => void handlePickExe()}
                  className="flex shrink-0 items-center gap-1.5 rounded-xl border border-white/12 bg-ink-800 px-3.5 py-2 text-xs font-medium text-washi-100 transition-colors hover:border-amber-accent/50 hover:bg-ink-700"
                >
                  <FolderOpen className="h-3.5 w-3.5 text-amber-soft" />
                  <span>{t("vnModal.browse")}</span>
                </button>
              </div>
            </div>

            {/* Titles */}
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div className="space-y-1.5">
                <label className="block text-xs font-medium text-washi-300">
                  {t("vnModal.titleLabel")} <span className="text-amber-soft">*</span>
                </label>
                <input
                  type="text"
                  value={title}
                  onChange={(e) => {
                    setTitle(e.target.value);
                    setTitleWasManual(true);
                  }}
                  placeholder={t("vnModal.titlePlaceholder")}
                  className="w-full rounded-xl border border-white/10 bg-ink-900 px-3 py-2 text-sm text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                />
              </div>

              <div className="space-y-1.5">
                <label className="block text-xs font-medium text-washi-300">
                  {t("vnModal.originalTitleLabel")}
                </label>
                <input
                  type="text"
                  value={originalTitle}
                  onChange={(e) => setOriginalTitle(e.target.value)}
                  placeholder={t("vnModal.originalTitlePlaceholder")}
                  className="w-full rounded-xl border border-white/10 bg-ink-900 px-3 py-2 text-sm text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                />
              </div>
            </div>

            {/* Jiten integration section */}
            <div className="space-y-3 rounded-2xl border border-white/[0.08] bg-ink-900/60 p-4">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <Sparkles className="h-4 w-4 text-amber-soft" />
                  <span className="text-xs font-semibold text-washi-100">
                    {t("vnModal.jitenSection")}
                  </span>
                </div>
                {jitenDeckId !== null && (
                  <button
                    type="button"
                    onClick={handleUnlinkDeck}
                    className="flex items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-medium text-washi-300 transition-colors hover:bg-rose-500/15 hover:text-rose-300"
                  >
                    <Unlink className="h-3 w-3" />
                    <span>{t("vnModal.unlink")}</span>
                  </button>
                )}
              </div>

              {/* Currently linked preview */}
              {(selectedDeck || existingLinkedPreview) && (
                <div className="flex items-center gap-3.5 rounded-xl border border-amber-accent/30 bg-amber-accent/[0.06] p-3">
                  <div className="h-20 w-14 shrink-0 overflow-hidden rounded-lg border border-white/10 bg-ink-950">
                    <CoverArtwork
                      compact
                      title={selectedDeck ? selectedDeck.title : editingVn!.title}
                      originalTitle={selectedDeck ? selectedDeck.originalTitle : editingVn!.originalTitle}
                      localPath={selectedDeck ? null : editingVn!.coverLocalPath}
                      remoteUrl={selectedDeck?.coverUrl ?? null}
                      cacheKey={selectedDeck ? null : editingVn!.lastJitenSyncAt}
                    />
                  </div>
                  <div className="min-w-0 flex-1 space-y-1">
                    <div className="flex items-center gap-2">
                      <Link2 className="h-3.5 w-3.5 shrink-0 text-amber-soft" />
                      <p className="truncate text-sm font-semibold text-washi-100">
                        {selectedDeck ? selectedDeck.title : editingVn!.title}
                      </p>
                    </div>
                    <div className="flex flex-wrap items-center gap-2 text-[11px] text-washi-300">
                      <span className="rounded bg-white/[0.07] px-1.5 py-0.5 font-mono text-[10px]">
                        {t("vnModal.deckBadge", { id: jitenDeckId! })}
                      </span>
                      {vndbId && (
                        <span className="rounded bg-white/[0.07] px-1.5 py-0.5 font-mono text-[10px]">
                          VNDB {vndbId}
                        </span>
                      )}
                      {previewDifficulty && (
                        <span
                          className={`rounded border px-1.5 py-0.5 font-mono text-[10px] font-semibold ${previewDifficulty.className}`}
                        >
                          {t("vnCard.diffShort")} {previewDifficulty.scoreText}
                        </span>
                      )}
                      {selectedDeck?.coverage !== null && selectedDeck?.coverage !== undefined ? (
                        <span className="font-mono text-emerald-300">
                          {t("vnModal.covShort", { pct: formatCoverage(selectedDeck.coverage) })}
                        </span>
                      ) : existingLinkedPreview && editingVn.coveragePct !== null ? (
                        <span className="font-mono text-emerald-300">
                          {t("vnModal.covShort", { pct: formatCoverage(editingVn.coveragePct) })}
                        </span>
                      ) : null}
                      {formatCharCount(
                        selectedDeck ? selectedDeck.characterCount : editingVn?.totalCharsJiten ?? null,
                      ) && (
                        <span className="text-washi-500">
                          {formatCharCount(
                            selectedDeck
                              ? selectedDeck.characterCount
                              : editingVn?.totalCharsJiten ?? null,
                          )}
                        </span>
                      )}
                    </div>
                  </div>
                </div>
              )}

              {/* Search bar */}
              <div className="flex gap-2">
                <div className="relative flex-1">
                  <Search className="pointer-events-none absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 text-washi-500" />
                  <input
                    type="text"
                    value={jitenQuery}
                    onChange={(e) => setJitenQuery(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        void handleSearchJiten();
                      }
                    }}
                    placeholder={t("vnModal.searchPlaceholder")}
                    className="w-full rounded-xl border border-white/10 bg-ink-950 py-2 pr-3 pl-8 text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                  />
                </div>
                <button
                  type="button"
                  disabled={searchingJiten}
                  onClick={() => void handleSearchJiten()}
                  className="flex shrink-0 items-center gap-1.5 rounded-xl border border-white/12 bg-ink-800 px-3.5 py-2 text-xs font-medium text-washi-100 transition-colors hover:border-amber-accent/50 hover:bg-ink-700 disabled:opacity-50"
                >
                  {searchingJiten ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin text-amber-soft" />
                  ) : (
                    <Search className="h-3.5 w-3.5 text-amber-soft" />
                  )}
                  <span>{t("vnModal.search")}</span>
                </button>
              </div>

              {jitenError && <p className="text-xs text-rose-300">{jitenError}</p>}

              {jitenResults.length > 0 && (
                <div className="max-h-56 space-y-1.5 overflow-y-auto pr-1">
                  {jitenResults.map((deck) => {
                    const diff = describeDifficulty(deck.difficulty);
                    const isPicked = jitenDeckId === deck.deckId;
                    const chars = formatCharCount(deck.characterCount);
                    return (
                      <button
                        key={deck.deckId}
                        type="button"
                        onClick={() => handleSelectDeck(deck)}
                        className={`flex w-full items-center gap-3 rounded-xl border p-2 text-left transition-colors ${
                          isPicked
                            ? "border-amber-accent/60 bg-amber-accent/12"
                            : "border-white/[0.06] bg-ink-950/70 hover:border-white/15 hover:bg-ink-850"
                        }`}
                      >
                        <div className="h-14 w-10 shrink-0 overflow-hidden rounded-md bg-ink-900">
                          <CoverArtwork
                            compact
                            title={deck.title}
                            originalTitle={deck.originalTitle}
                            remoteUrl={deck.coverUrl}
                          />
                        </div>
                        <div className="min-w-0 flex-1">
                          <p className="truncate text-xs font-semibold text-washi-100">{deck.title}</p>
                          {(deck.englishTitle || deck.romajiTitle) && (
                            <p className="truncate text-[11px] text-washi-500">
                              {deck.englishTitle ?? deck.romajiTitle}
                            </p>
                          )}
                          <div className="mt-1 flex flex-wrap items-center gap-1.5 text-[10px]">
                            {diff && (
                              <span
                                className={`rounded border px-1.5 py-0.2 font-mono font-semibold ${diff.className}`}
                              >
                                {t("vnCard.diffShort")} {diff.scoreText}
                              </span>
                            )}
                            {deck.coverage !== null && (
                              <span className="rounded bg-emerald-950/70 px-1.5 py-0.2 font-mono text-emerald-300">
                                {t("vnModal.covShort", { pct: formatCoverage(deck.coverage) })}
                              </span>
                            )}
                            {chars && <span className="font-mono text-washi-500">{chars}</span>}
                            {deck.releaseYear && (
                              <span className="font-mono text-washi-500">{deck.releaseYear}</span>
                            )}
                            {deck.vndbId && (
                              <span className="font-mono text-washi-500">{deck.vndbId}</span>
                            )}
                          </div>
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}

              {jitenSearched && !searchingJiten && !jitenError && jitenResults.length === 0 && (
                <p className="text-xs text-washi-500">
                  {t("vnModal.noJitenResults", { query: jitenQuery.trim() })}
                </p>
              )}
            </div>

            {/* Collapsible advanced options */}
            <div className="rounded-2xl border border-white/[0.07] bg-ink-900/40">
              <button
                type="button"
                onClick={() => setAdvancedOpen((o) => !o)}
                className="flex w-full items-center justify-between px-4 py-3 text-xs font-medium text-washi-300 transition-colors hover:text-washi-100"
              >
                <span className="flex items-center gap-2">
                  {advancedOpen ? (
                    <ChevronDown className="h-3.5 w-3.5 text-amber-soft" />
                  ) : (
                    <ChevronRight className="h-3.5 w-3.5 text-washi-500" />
                  )}
                  <span>{t("vnModal.advancedToggle")}</span>
                </span>
                <span className="text-[11px] text-washi-500">
                  {isLinuxCompat ? t("vnModal.advancedHintLinux") : t("vnModal.advancedHintWin")}
                </span>
              </button>

              {advancedOpen && (
                <div className="space-y-3.5 border-t border-white/[0.06] px-4 py-4">
                  <div className="space-y-1.5">
                    <label className="block text-xs font-medium text-washi-300">
                      {t("vnModal.launchArgsLabel")}
                    </label>
                    <input
                      type="text"
                      value={launchArgs}
                      onChange={(e) => setLaunchArgs(e.target.value)}
                      placeholder={t("vnModal.launchArgsPlaceholder")}
                      className="w-full rounded-xl border border-white/10 bg-ink-950 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                    />
                  </div>

                  {/* Linux-only Wine / Proton overrides (driven purely by backend PlatformInfo) */}
                  {isLinuxCompat && (
                    <>
                      <div className="space-y-1.5">
                        <label className="block text-xs font-medium text-washi-300">
                          {t("vnModal.runnerLabel")}
                        </label>
                        <input
                          type="text"
                          value={wineBinary}
                          onChange={(e) => setWineBinary(e.target.value)}
                          placeholder={t("vnModal.defaultWithValue", { value: defaultRunnerLabel })}
                          className="w-full rounded-xl border border-white/10 bg-ink-950 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                        />
                        {platform && platform.runners.length > 0 && (
                          <div className="flex flex-wrap gap-1.5 pt-0.5">
                            <button
                              type="button"
                              onClick={() => setWineBinary("")}
                              className={`rounded-lg border px-2 py-1 text-[11px] transition-colors ${
                                !wineBinary
                                  ? "border-amber-accent/50 bg-amber-accent/15 text-amber-soft"
                                  : "border-white/10 bg-ink-950 text-washi-300 hover:border-white/20"
                              }`}
                            >
                              {t("vnModal.defaultChip")}
                            </button>
                            {platform.runners.map((runner) => (
                              <button
                                key={runner.command}
                                type="button"
                                onClick={() => setWineBinary(runner.command)}
                                title={runner.command}
                                className={`rounded-lg border px-2 py-1 text-[11px] transition-colors ${
                                  wineBinary === runner.command
                                    ? "border-amber-accent/50 bg-amber-accent/15 text-amber-soft"
                                    : "border-white/10 bg-ink-950 text-washi-300 hover:border-white/20"
                                }`}
                              >
                                {runner.label}
                                {!runner.available && t("vnModal.notInstalled")}
                              </button>
                            ))}
                          </div>
                        )}
                      </div>

                      <div className="space-y-1.5">
                        <label className="block text-xs font-medium text-washi-300">
                          {t("vnModal.prefixLabel")}
                        </label>
                        <div className="flex gap-2">
                          <input
                            type="text"
                            value={winePrefix}
                            onChange={(e) => setWinePrefix(e.target.value)}
                            placeholder={
                              settings.defaultWinePrefix
                                ? t("vnModal.defaultWithValue", { value: settings.defaultWinePrefix })
                                : "~/.wine"
                            }
                            className="min-w-0 flex-1 rounded-xl border border-white/10 bg-ink-950 px-3 py-2 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
                          />
                          <button
                            type="button"
                            onClick={() => void handlePickPrefix()}
                            className="flex shrink-0 items-center gap-1.5 rounded-xl border border-white/12 bg-ink-800 px-3 py-2 text-xs text-washi-300 transition-colors hover:text-washi-100"
                          >
                            <FolderOpen className="h-3.5 w-3.5" />
                            <span>{t("vnModal.folder")}</span>
                          </button>
                        </div>
                        <p className="text-[11px] text-washi-500">
                          {t("vnModal.linuxLocaleNote", {
                            lang: "LANG=ja_JP.UTF-8",
                            lcAll: "LC_ALL=ja_JP.UTF-8",
                          })}
                        </p>
                      </div>
                    </>
                  )}
                </div>
              )}
            </div>
          </div>

          {/* Footer */}
          <div className="flex items-center justify-end gap-2.5 border-t border-white/[0.07] bg-ink-900/50 px-6 py-4">
            <button
              type="button"
              disabled={submitting}
              onClick={onClose}
              className="rounded-xl border border-white/10 bg-ink-800 px-4 py-2 text-sm font-medium text-washi-300 transition-colors hover:bg-ink-700 hover:text-washi-100 disabled:opacity-40"
            >
              {t("common.cancel")}
            </button>
            <button
              type="submit"
              disabled={submitting}
              className="flex items-center gap-2 rounded-xl bg-amber-accent px-5 py-2 text-sm font-semibold text-ink-950 transition-colors hover:bg-amber-soft disabled:opacity-50"
            >
              {submitting && <Loader2 className="h-4 w-4 animate-spin" />}
              <span>{editingVn ? t("vnModal.saveChanges") : t("vnModal.saveNew")}</span>
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
