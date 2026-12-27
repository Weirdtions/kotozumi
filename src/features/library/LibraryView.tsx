import { useState } from "react";
import { BookOpen, Loader2, Plus, SearchX, Settings } from "lucide-react";

import { ConfirmDialog } from "../../components/ConfirmDialog";
import { useI18n } from "../../i18n";
import { dialogs } from "../../lib/tauri";
import { useLibraryStore } from "../../store/useLibraryStore";
import type { Vn } from "../../types/models";
import { LibraryToolbar } from "./LibraryToolbar";
import { VnCard } from "./VnCard";
import { VnFormModal } from "./VnFormModal";

interface LibraryViewProps {
  onOpenSettings: () => void;
}

export function LibraryView({ onOpenSettings }: LibraryViewProps) {
  const { t } = useI18n();
  const vns = useLibraryStore((s) => s.vns);
  const filter = useLibraryStore((s) => s.filter);
  const running = useLibraryStore((s) => s.running);
  const refreshingIds = useLibraryStore((s) => s.refreshingIds);
  const libraryRefresh = useLibraryStore((s) => s.libraryRefresh);
  const bootstrapping = useLibraryStore((s) => s.bootstrapping);
  const keyStatus = useLibraryStore((s) => s.keyStatus);

  const launchVn = useLibraryStore((s) => s.launchVn);
  const linkVnExecutable = useLibraryStore((s) => s.linkVnExecutable);
  const platform = useLibraryStore((s) => s.platform);
  const refreshVn = useLibraryStore((s) => s.refreshVn);
  const deleteVn = useLibraryStore((s) => s.deleteVn);
  const resetFilters = useLibraryStore((s) => s.resetFilters);

  const handleLinkExecutable = async (vn: Vn) => {
    const picked = await dialogs.pickExecutable(!(platform?.usesCompatLayer ?? false));
    if (!picked) return;
    await linkVnExecutable(vn.id, picked);
  };

  const [modalOpen, setModalOpen] = useState(false);
  const [editingVn, setEditingVn] = useState<Vn | null>(null);
  const [deletingVn, setDeletingVn] = useState<Vn | null>(null);
  const [deletingBusy, setDeletingBusy] = useState(false);

  const hasActiveFilter = Boolean(
    filter.search?.trim() ||
      filter.minDifficulty !== null ||
      filter.maxDifficulty !== null ||
      filter.minCoverage !== null ||
      filter.maxCoverage !== null,
  );

  const openAddModal = () => {
    setEditingVn(null);
    setModalOpen(true);
  };

  const openEditModal = (vn: Vn) => {
    setEditingVn(vn);
    setModalOpen(true);
  };

  const confirmDelete = async () => {
    if (!deletingVn) return;
    setDeletingBusy(true);
    try {
      await deleteVn(deletingVn.id);
      setDeletingVn(null);
    } finally {
      setDeletingBusy(false);
    }
  };

  const progressPct =
    libraryRefresh && libraryRefresh.total > 0
      ? Math.round((libraryRefresh.current / libraryRefresh.total) * 100)
      : 0;

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <LibraryToolbar onAddVn={openAddModal} />

      {/* Live Jiten bulk-refresh progress bar */}
      {libraryRefresh && (
        <div className="shrink-0 border-b border-amber-accent/25 bg-amber-accent/[0.07] px-6 py-2.5">
          <div className="flex items-center justify-between gap-3 text-xs">
            <span className="flex items-center gap-2 text-amber-soft">
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
              <span>
                {t("library.syncingBanner")}
                {libraryRefresh.title ? ` — ${libraryRefresh.title}` : "…"}
              </span>
            </span>
            {libraryRefresh.total > 0 && (
              <span className="font-mono tabular-nums text-washi-300">
                {libraryRefresh.current} / {libraryRefresh.total} ({progressPct}%)
              </span>
            )}
          </div>
          <div className="mt-1.5 h-1 w-full overflow-hidden rounded-full bg-white/10">
            <div
              className="h-full rounded-full bg-amber-soft transition-all duration-200"
              style={{ width: `${progressPct}%` }}
            />
          </div>
        </div>
      )}

      {/* Main grid area */}
      <main className="flex-1 overflow-y-auto px-6 py-6">
        {bootstrapping ? (
          <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 2xl:grid-cols-7">
            {Array.from({ length: 6 }).map((_, i) => (
              <div
                key={i}
                className="overflow-hidden rounded-2xl border border-white/[0.06] bg-ink-850/60"
              >
                <div className="aspect-[2/3] animate-pulse bg-ink-800/80" />
                <div className="space-y-2 p-3">
                  <div className="h-3.5 w-3/4 animate-pulse rounded bg-ink-800" />
                  <div className="h-1.5 w-full animate-pulse rounded bg-ink-800" />
                </div>
              </div>
            ))}
          </div>
        ) : vns.length === 0 ? (
          hasActiveFilter ? (
            <div className="flex h-full min-h-[340px] flex-col items-center justify-center text-center">
              <div className="flex h-14 w-14 items-center justify-center rounded-2xl border border-white/10 bg-ink-850 text-washi-500">
                <SearchX className="h-6 w-6" />
              </div>
              <h2 className="mt-4 text-base font-semibold text-washi-100">
                {t("library.noMatchesTitle")}
              </h2>
              <p className="mt-1 max-w-sm text-sm text-washi-500">{t("library.noMatchesDesc")}</p>
              <button
                type="button"
                onClick={resetFilters}
                className="mt-5 rounded-xl border border-white/12 bg-ink-850 px-4 py-2 text-sm font-medium text-washi-100 transition-colors hover:border-amber-accent/50 hover:bg-ink-800"
              >
                {t("library.clearFilters")}
              </button>
            </div>
          ) : (
            <div className="flex h-full min-h-[380px] flex-col items-center justify-center text-center">
              <div className="relative flex h-16 w-16 items-center justify-center rounded-2xl border border-amber-accent/30 bg-amber-accent/10 text-amber-soft shadow-lg shadow-amber-accent/10">
                <BookOpen className="h-7 w-7" />
              </div>
              <p className="mt-5 text-xs font-medium tracking-[0.2em] text-amber-soft/80 uppercase">
                言積み · Kotozumi
              </p>
              <h2 className="mt-1.5 text-xl font-semibold tracking-tight text-washi-100">
                {t("library.emptyTitle")}
              </h2>
              <p className="mt-2 max-w-md text-sm leading-relaxed text-washi-500">
                {t("library.emptyDesc")}
              </p>
              <div className="mt-6 flex flex-wrap items-center justify-center gap-3">
                <button
                  type="button"
                  onClick={openAddModal}
                  className="flex items-center gap-2 rounded-xl bg-amber-accent px-5 py-2.5 text-sm font-semibold text-ink-950 shadow-md shadow-amber-accent/20 transition-colors hover:bg-amber-soft"
                >
                  <Plus className="h-4 w-4 stroke-[2.5]" />
                  <span>{t("library.addFirstVn")}</span>
                </button>
                {keyStatus && !keyStatus.configured && (
                  <button
                    type="button"
                    onClick={onOpenSettings}
                    className="flex items-center gap-2 rounded-xl border border-white/10 bg-ink-850 px-4 py-2.5 text-sm font-medium text-washi-300 transition-colors hover:border-white/20 hover:text-washi-100"
                  >
                    <Settings className="h-4 w-4 text-washi-500" />
                    <span>{t("library.configureJitenKey")}</span>
                  </button>
                )}
              </div>
            </div>
          )
        ) : (
          <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 2xl:grid-cols-7">
            {vns.map((vn) => (
              <VnCard
                key={vn.id}
                vn={vn}
                isRunning={Boolean(running[vn.id])}
                isRefreshing={Boolean(refreshingIds[vn.id])}
                onLaunch={(item) => void launchVn(item.id)}
                onLinkExecutable={(item) => void handleLinkExecutable(item)}
                onEdit={openEditModal}
                onRefresh={(item) => void refreshVn(item.id)}
                onDelete={setDeletingVn}
              />
            ))}
          </div>
        )}
      </main>

      <VnFormModal open={modalOpen} editingVn={editingVn} onClose={() => setModalOpen(false)} />

      <ConfirmDialog
        open={deletingVn !== null}
        danger
        busy={deletingBusy}
        title={t("library.deleteTitle")}
        description={deletingVn ? t("library.deleteDesc", { title: deletingVn.title }) : ""}
        confirmLabel={t("common.delete")}
        onCancel={() => setDeletingVn(null)}
        onConfirm={() => void confirmDelete()}
      />
    </div>
  );
}
