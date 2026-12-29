import { BarChart3, BookMarked, Cpu, HelpCircle, PanelRightOpen, Play, Settings } from "lucide-react";

import { useI18n } from "../i18n";
import { useLibraryStore } from "../store/useLibraryStore";

export type AppView = "library" | "stats" | "settings";

interface SidebarProps {
  activeView: AppView;
  onSelectView: (view: AppView) => void;
  onOpenHelp: () => void;
}

export function Sidebar({ activeView, onSelectView, onOpenHelp }: SidebarProps) {
  const { language, t } = useI18n();
  const vns = useLibraryStore((s) => s.vns);
  const running = useLibraryStore((s) => s.running);
  const platform = useLibraryStore((s) => s.platform);
  const appInfo = useLibraryStore((s) => s.appInfo);
  const keyStatus = useLibraryStore((s) => s.keyStatus);
  const openReaderWindow = useLibraryStore((s) => s.openReaderWindow);

  const runningEntries = Object.values(running);
  const firstRunning = runningEntries[0];
  const runningVn = firstRunning ? vns.find((v) => v.id === firstRunning.vnId) : undefined;

  const navItems: Array<{
    id: AppView;
    label: string;
    jpLabel: string;
    icon: typeof BookMarked;
    badge?: string | number;
    dot?: boolean;
  }> = [
    {
      id: "library",
      label: t("sidebar.library"),
      jpLabel: "書庫",
      icon: BookMarked,
      badge: vns.length,
    },
    {
      id: "stats",
      label: t("sidebar.stats"),
      jpLabel: "統計",
      icon: BarChart3,
    },
    {
      id: "settings",
      label: t("sidebar.settings"),
      jpLabel: "設定",
      icon: Settings,
      dot: keyStatus !== null && !keyStatus.configured,
    },
  ];

  return (
    <aside className="koto-nav flex w-56 shrink-0 flex-col border-r border-white/[0.06] bg-ink-900/95">
      {/* Brand header */}
      <div className="flex items-center gap-3 border-b border-white/[0.06] px-4 py-4">
        <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-amber-accent/90 text-base font-bold text-ink-950 shadow-sm shadow-amber-accent/25">
          言
        </div>
        <div className="min-w-0">
          <div className="flex items-baseline gap-1.5">
            <span className="text-sm font-semibold tracking-tight text-washi-100">Kotozumi</span>
            <span className="text-[11px] font-medium text-amber-soft/90">言積み</span>
          </div>
          <p className="truncate text-[11px] text-washi-500">{t("sidebar.subtitle")}</p>
        </div>
      </div>

      {/* Primary navigation */}
      <nav className="flex-1 space-y-1 p-2.5">
        {navItems.map((item) => {
          const Icon = item.icon;
          const active = activeView === item.id;
          return (
            <button
              key={item.id}
              title={item.label}
              aria-label={item.label}
              aria-current={active ? "page" : undefined}
              type="button"
              onClick={() => onSelectView(item.id)}
              className={`group flex w-full items-center justify-between rounded-lg px-3 py-2.5 text-left text-sm transition-colors ${
                active
                  ? "bg-white/[0.08] font-medium text-washi-100 shadow-inner shadow-white/[0.03]"
                  : "text-washi-300/80 hover:bg-white/[0.04] hover:text-washi-100"
              }`}
            >
              <span className="flex items-center gap-2.5">
                <Icon
                  className={`h-4 w-4 ${
                    active ? "text-amber-soft" : "text-washi-500 group-hover:text-washi-300"
                  }`}
                />
                <span>{item.label}</span>
              </span>

              <span className="flex items-center gap-1.5">
                {item.dot && (
                  <span
                    title={t("sidebar.jitenMissingTip")}
                    className="h-2 w-2 rounded-full bg-amber-soft"
                  />
                )}
                {item.badge !== undefined ? (
                  <span className="rounded-md bg-white/[0.06] px-1.5 py-0.5 font-mono text-[11px] tabular-nums text-washi-300">
                    {item.badge}
                  </span>
                ) : language !== "ja" ? (
                  <span className="text-[10px] text-washi-500/70">{item.jpLabel}</span>
                ) : null}
              </span>
            </button>
          );
        })}

        {/* Secondary Reader window shortcut */}
        <div className="pt-3">
          <button
            type="button"
            title={t("sidebar.openReader")}
            aria-label={t("sidebar.openReader")}
            onClick={() => void openReaderWindow()}
            className="flex w-full items-center justify-between rounded-lg border border-white/[0.08] bg-ink-850/80 px-3 py-2 text-left text-xs font-medium text-washi-300 transition-colors hover:border-amber-accent/45 hover:bg-ink-800 hover:text-washi-100"
          >
            <span className="flex items-center gap-2">
              <PanelRightOpen className="h-3.5 w-3.5 text-amber-soft" />
              <span>{t("sidebar.openReader")}</span>
            </span>
            {language !== "ja" && <span className="text-[10px] text-washi-500">読</span>}
          </button>
        </div>
      </nav>

      {/* Live running indicator */}
      {runningEntries.length > 0 && (
        <div className="nav-playing mx-2.5 mb-2.5 rounded-lg border border-emerald-500/25 bg-emerald-950/35 px-3 py-2.5">
          <div className="flex items-center gap-2 text-[11px] font-medium text-emerald-300">
            <span className="relative flex h-2 w-2">
              <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-emerald-400 opacity-75" />
              <span className="relative inline-flex h-2 w-2 rounded-full bg-emerald-400" />
            </span>
            <Play className="h-3 w-3 fill-current" />
            <span>{t("sidebar.playingNow")}</span>
          </div>
          <p className="mt-1 truncate text-xs font-medium text-washi-100">
            {runningVn?.title ?? t("sidebar.runningCount", { count: runningEntries.length })}
          </p>
          {runningEntries.length > 1 && (
            <p className="text-[11px] text-emerald-300/70">
              {t("sidebar.moreRunning", { count: runningEntries.length - 1 })}
            </p>
          )}
        </div>
      )}

      {/* Footer status + '?' Help button */}
      <div className="nav-footer border-t border-white/[0.06] px-4 py-3 text-[11px] text-washi-500">
        <div className="flex items-center justify-between gap-2">
          <span className="flex items-center gap-1.5 truncate">
            <Cpu className="h-3.5 w-3.5 shrink-0 text-washi-500/80" />
            <span className="truncate">
              {platform
                ? platform.usesCompatLayer
                  ? t("sidebar.platformLinux")
                  : platform.os === "windows"
                    ? t("sidebar.platformWindows")
                    : platform.os
                : t("common.detecting")}
            </span>
          </span>
          <div className="flex shrink-0 items-center gap-1.5">
            {appInfo && <span className="font-mono text-[10px] opacity-75">v{appInfo.version}</span>}
            <button
              type="button"
              onClick={onOpenHelp}
              title={t("sidebar.helpGuide")}
              aria-label={t("sidebar.helpGuide")}
              className="rounded-md p-1 text-washi-400 transition-colors hover:bg-white/10 hover:text-amber-soft"
            >
              <HelpCircle className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
      </div>
    </aside>
  );
}
