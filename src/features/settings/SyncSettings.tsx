import { useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  Check,
  Cloud,
  CloudOff,
  Copy,
  Download,
  FolderSync,
  HardDrive,
  Loader2,
  LogOut,
  RefreshCw,
  Upload,
  X,
} from "lucide-react";

import { useI18n } from "../../i18n";
import { formatRelativeDate } from "../../lib/format";
import { dialogs, syncApi, toAppError } from "../../lib/tauri";
import { useLibraryStore } from "../../store/useLibraryStore";
import type { DeviceFlowStart, ImportMode } from "../../types/models";

interface SyncSettingsProps {
  /** Compact layout for Onboarding Step 5 (hides portable backup export/import block). */
  compact?: boolean;
}

function GitHubIcon({ className = "h-4 w-4" }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" className={className}>
      <path d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0 1 12 6.844a9.59 9.59 0 0 1 2.504.337c1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.02 10.02 0 0 0 22 12.017C22 6.484 17.522 2 12 2Z" />
    </svg>
  );
}

export function SyncSettings({ compact = false }: SyncSettingsProps) {
  const { t } = useI18n();
  const settings = useLibraryStore((s) => s.settings);
  const syncStatus = useLibraryStore((s) => s.syncStatus);
  const syncing = useLibraryStore((s) => s.syncing);
  const saveSettings = useLibraryStore((s) => s.saveSettings);
  const loadSyncStatus = useLibraryStore((s) => s.loadSyncStatus);
  const loadLibrary = useLibraryStore((s) => s.loadLibrary);
  const syncNow = useLibraryStore((s) => s.syncNow);
  const pushToast = useLibraryStore((s) => s.pushToast);

  const [customClientId, setCustomClientId] = useState(
    syncStatus?.customGithubClientId ?? settings.syncGithubClientId ?? "",
  );
  const [deviceFlow, setDeviceFlow] = useState<DeviceFlowStart | null>(null);
  const [authStatusMsg, setAuthStatusMsg] = useState<string | null>(null);
  const [authError, setAuthError] = useState<string | null>(null);
  const [authBusy, setAuthBusy] = useState(false);
  const [copiedCode, setCopiedCode] = useState(false);

  const [folderBusy, setFolderBusy] = useState(false);
  const [backupBusy, setBackupBusy] = useState(false);
  const [pendingImportPath, setPendingImportPath] = useState<string | null>(null);
  const [importMode, setImportMode] = useState<ImportMode>("merge");

  const pollTimerRef = useRef<number | null>(null);

  useEffect(() => {
    setCustomClientId(syncStatus?.customGithubClientId ?? settings.syncGithubClientId ?? "");
  }, [syncStatus?.customGithubClientId, settings.syncGithubClientId]);

  // Clean up polling timer on unmount.
  useEffect(() => {
    return () => {
      if (pollTimerRef.current !== null) {
        window.clearTimeout(pollTimerRef.current);
      }
    };
  }, []);

  const stopPolling = () => {
    if (pollTimerRef.current !== null) {
      window.clearTimeout(pollTimerRef.current);
      pollTimerRef.current = null;
    }
    setDeviceFlow(null);
    setAuthStatusMsg(null);
  };

  const startGitHubAuth = async () => {
    setAuthError(null);
    setAuthBusy(true);
    try {
      const override = customClientId.trim() || null;
      const flow = await syncApi.githubAuthStart(override);
      setDeviceFlow(flow);
      setAuthStatusMsg(t("settings.sync.deviceCodeWaiting"));

      const schedulePoll = (delaySec: number) => {
        pollTimerRef.current = window.setTimeout(async () => {
          try {
            const res = await syncApi.githubAuthPoll(flow.deviceCode, override);
            if (res.status === "authorized") {
              stopPolling();
              await loadSyncStatus();
              pushToast({
                tone: "success",
                title: t("toast.githubConnected", { user: res.username ?? "GitHub" }),
              });
            } else if (res.status === "pending") {
              schedulePoll(flow.interval);
            } else if (res.status === "slowDown") {
              schedulePoll(res.interval ?? flow.interval + 5);
            } else if (res.status === "expired") {
              stopPolling();
              setAuthError(t("settings.sync.deviceCodeExpired"));
            } else if (res.status === "denied") {
              stopPolling();
              setAuthError(t("settings.sync.deviceCodeDenied"));
            }
          } catch (err) {
            stopPolling();
            setAuthError(toAppError(err).message);
          }
        }, delaySec * 1000);
      };

      schedulePoll(flow.interval);
    } catch (err) {
      setAuthError(toAppError(err).message);
    } finally {
      setAuthBusy(false);
    }
  };

  const handleGitHubLogout = async () => {
    setAuthBusy(true);
    setAuthError(null);
    try {
      await syncApi.githubAuthLogout();
      await loadSyncStatus();
      pushToast({ tone: "info", title: t("toast.githubDisconnected") });
    } catch (err) {
      setAuthError(toAppError(err).message);
    } finally {
      setAuthBusy(false);
    }
  };

  const handlePickFolder = async () => {
    const picked = await dialogs.pickDirectory(t("dialog.pickSyncFolderTitle"));
    if (!picked) return;
    setFolderBusy(true);
    try {
      await syncApi.configureFolder(picked);
      await loadSyncStatus();
    } catch (err) {
      pushToast({
        tone: "error",
        title: t("toast.syncFailed"),
        detail: toAppError(err).message,
      });
    } finally {
      setFolderBusy(false);
    }
  };

  const handleClearFolder = async () => {
    setFolderBusy(true);
    try {
      await syncApi.configureFolder(null);
      await loadSyncStatus();
    } catch (err) {
      pushToast({
        tone: "error",
        title: t("toast.syncFailed"),
        detail: toAppError(err).message,
      });
    } finally {
      setFolderBusy(false);
    }
  };

  const handleToggleAutoSync = async (checked: boolean) => {
    try {
      await saveSettings({ ...settings, syncAutoEnabled: checked });
      await loadSyncStatus();
    } catch {
      // Toast already emitted by saveSettings
    }
  };

  const handleExportBackup = async () => {
    const target = await dialogs.saveBackup();
    if (!target) return;
    setBackupBusy(true);
    try {
      const summary = await syncApi.exportBackup(target);
      pushToast({
        tone: "success",
        title: t("toast.backupExported", {
          vns: summary.vnCount,
          sessions: summary.sessionCount,
        }),
        detail: summary.path,
      });
    } catch (err) {
      pushToast({
        tone: "error",
        title: t("toast.backupError"),
        detail: toAppError(err).message,
      });
    } finally {
      setBackupBusy(false);
    }
  };

  const handleStartImportBackup = async () => {
    const picked = await dialogs.pickBackup();
    if (!picked) return;
    setImportMode("merge");
    setPendingImportPath(picked);
  };

  const handleConfirmImport = async () => {
    if (!pendingImportPath) return;
    setBackupBusy(true);
    try {
      const outcome = await syncApi.importBackup(pendingImportPath, importMode);
      await Promise.all([loadLibrary(), loadSyncStatus()]);
      setPendingImportPath(null);
      pushToast({
        tone: "success",
        title: t("toast.backupImported", {
          mode:
            outcome.mode === "merge"
              ? t("settings.sync.importMergeTitle")
              : t("settings.sync.importReplaceTitle"),
        }),
        detail: outcome.backupPath,
      });
    } catch (err) {
      pushToast({
        tone: "error",
        title: t("toast.backupError"),
        detail: toAppError(err).message,
      });
    } finally {
      setBackupBusy(false);
    }
  };

  const copyUserCode = async (code: string) => {
    try {
      await navigator.clipboard.writeText(code);
      setCopiedCode(true);
      window.setTimeout(() => setCopiedCode(false), 1800);
    } catch {
      // Clipboard may be unavailable.
    }
  };

  const mode = syncStatus?.mode ?? settings.syncMode;
  const canSyncNow = mode === "folder" || (mode === "github" && Boolean(syncStatus?.githubConnected));
  const githubReady =
    Boolean(syncStatus?.githubClientIdConfigured) || customClientId.trim().length > 0;

  return (
    <section
      className={
        compact
          ? "space-y-4"
          : "rounded-2xl border border-white/[0.07] bg-ink-850/90 p-5 space-y-5"
      }
    >
      {/* Header & Live Status */}
      {!compact && (
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="flex items-start gap-3">
            <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-sky-500/15 text-sky-300">
              <Cloud className="h-4 w-4" />
            </div>
            <div>
              <h2 className="text-sm font-semibold text-washi-100">{t("settings.sync.title")}</h2>
              <p className="mt-0.5 max-w-xl text-xs text-washi-500">{t("settings.sync.desc")}</p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <span
              className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs font-medium ${
                mode === "github" && syncStatus?.githubConnected
                  ? "border-emerald-500/35 bg-emerald-950/55 text-emerald-300"
                  : mode === "folder"
                    ? "border-sky-500/35 bg-sky-950/55 text-sky-300"
                    : "border-white/10 bg-ink-900 text-washi-400"
              }`}
            >
              {mode === "github" && syncStatus?.githubConnected ? (
                <>
                  <GitHubIcon className="h-3.5 w-3.5" />
                  <span>
                    {t("settings.sync.statusGithub", {
                      user: syncStatus.githubUser ?? "GitHub",
                    })}
                  </span>
                </>
              ) : mode === "folder" ? (
                <>
                  <FolderSync className="h-3.5 w-3.5" />
                  <span>{t("settings.sync.statusFolder")}</span>
                </>
              ) : (
                <>
                  <HardDrive className="h-3.5 w-3.5" />
                  <span>{t("settings.sync.statusLocal")}</span>
                </>
              )}
            </span>

            {canSyncNow && (
              <button
                type="button"
                disabled={syncing}
                onClick={() => void syncNow()}
                className="flex items-center gap-1.5 rounded-xl bg-amber-accent px-3.5 py-1.5 text-xs font-semibold text-ink-950 transition-colors hover:bg-amber-soft disabled:opacity-50"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${syncing ? "animate-spin" : ""}`} />
                <span>{syncing ? t("settings.sync.syncing") : t("settings.sync.syncNow")}</span>
              </button>
            )}
          </div>
        </div>
      )}

      {/* Metadata strip + Auto-sync toggle */}
      {!compact && syncStatus && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-white/[0.06] bg-ink-900/70 px-3.5 py-2.5 text-[11px] text-washi-500">
          <span>
            {syncStatus.lastSyncAt
              ? t("settings.sync.lastSync", { time: formatRelativeDate(syncStatus.lastSyncAt) })
              : t("settings.sync.neverSynced")}
          </span>
          <span className="font-mono text-[10px]">
            {t("settings.sync.deviceId")}: {syncStatus.deviceId.slice(0, 8)}
          </span>
        </div>
      )}

      {/* Provider 1: GitHub Cloud Sync (Device Flow + Private Gist) */}
      <div className="rounded-xl border border-white/[0.07] bg-ink-900/65 p-4 space-y-3">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="flex items-start gap-2.5">
            <GitHubIcon className="mt-0.5 h-4 w-4 shrink-0 text-washi-100" />
            <div>
              <p className="text-xs font-semibold text-washi-100">
                {t("settings.sync.githubSection")}
              </p>
              <p className="mt-0.5 text-[11px] text-washi-500">{t("settings.sync.githubDesc")}</p>
            </div>
          </div>

          {syncStatus?.githubConnected ? (
            <div className="flex items-center gap-2">
              <span className="rounded-lg border border-emerald-500/30 bg-emerald-950/50 px-2.5 py-1 text-[11px] font-medium text-emerald-300">
                {t("settings.sync.githubConnectedAs", {
                  user: syncStatus.githubUser ?? "GitHub",
                })}
              </span>
              <button
                type="button"
                disabled={authBusy}
                onClick={() => void handleGitHubLogout()}
                className="flex items-center gap-1 rounded-lg border border-rose-500/25 bg-rose-950/30 px-2.5 py-1 text-[11px] font-medium text-rose-300 transition-colors hover:border-rose-500/45 hover:bg-rose-950/55 disabled:opacity-50"
              >
                <LogOut className="h-3 w-3" />
                <span>{t("settings.sync.githubSignOut")}</span>
              </button>
            </div>
          ) : (
            <button
              type="button"
              disabled={authBusy || !githubReady || deviceFlow !== null}
              onClick={() => void startGitHubAuth()}
              className="flex shrink-0 items-center gap-1.5 rounded-xl border border-white/15 bg-ink-850 px-3 py-1.5 text-xs font-medium text-washi-100 transition-colors hover:border-amber-accent/50 hover:bg-ink-800 disabled:opacity-45"
            >
              {authBusy ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin text-amber-soft" />
              ) : (
                <GitHubIcon className="h-3.5 w-3.5" />
              )}
              <span>{t("settings.sync.githubSignIn")}</span>
            </button>
          )}
        </div>

        {/* Notice when build has no compile-time GitHub OAuth Client ID */}
        {!syncStatus?.githubConnected && !syncStatus?.hasCompileTimeClientId && (
          <div className="rounded-xl border border-amber-500/25 bg-amber-950/25 p-3 space-y-2.5">
            <div className="flex items-start gap-2 text-[11px] text-amber-200/90">
              <CloudOff className="mt-0.5 h-3.5 w-3.5 shrink-0 text-amber-soft" />
              <p className="leading-relaxed">{t("settings.sync.githubMissingClientId")}</p>
            </div>
            <div className="space-y-1">
              <label className="block text-[11px] font-medium text-washi-300">
                {t("settings.sync.githubCustomClientIdLabel")}
              </label>
              <input
                type="text"
                spellCheck={false}
                value={customClientId}
                onChange={(e) => setCustomClientId(e.target.value)}
                placeholder={t("settings.sync.githubCustomClientIdPlaceholder")}
                className="w-full rounded-lg border border-white/10 bg-ink-950 px-2.5 py-1.5 font-mono text-xs text-washi-100 placeholder-washi-500 outline-none focus:border-amber-accent/60"
              />
            </div>
          </div>
        )}

        {/* Active GitHub Device Flow code box */}
        {deviceFlow && (
          <div className="rounded-xl border border-amber-accent/35 bg-ink-950/90 p-3.5 space-y-2.5">
            <div className="flex items-center justify-between gap-2">
              <p className="text-xs font-semibold text-amber-soft">
                {t("settings.sync.deviceCodeTitle")}
              </p>
              <button
                type="button"
                onClick={stopPolling}
                className="rounded-md px-2 py-0.5 text-[11px] text-washi-400 hover:bg-white/10 hover:text-washi-100"
              >
                {t("settings.sync.cancelAuth")}
              </button>
            </div>
            <p className="text-xs text-washi-300">
              {t("settings.sync.deviceCodeStep1", { url: deviceFlow.verificationUri })}
            </p>
            <p className="text-xs text-washi-300">{t("settings.sync.deviceCodeStep2")}</p>
            <div className="flex items-center justify-between gap-2 rounded-lg border border-white/10 bg-ink-900 px-3 py-2">
              <code className="font-mono text-base font-bold tracking-[0.2em] text-washi-100">
                {deviceFlow.userCode}
              </code>
              <button
                type="button"
                onClick={() => void copyUserCode(deviceFlow.userCode)}
                className="flex items-center gap-1 rounded-lg border border-white/10 bg-ink-850 px-2.5 py-1 text-[11px] text-washi-300 hover:border-amber-accent/50 hover:text-washi-100"
              >
                {copiedCode ? (
                  <>
                    <Check className="h-3.5 w-3.5 text-emerald-400" />
                    <span className="text-emerald-300">{t("common.copied")}</span>
                  </>
                ) : (
                  <>
                    <Copy className="h-3.5 w-3.5" />
                    <span>{t("common.copy")}</span>
                  </>
                )}
              </button>
            </div>
            {authStatusMsg && (
              <p className="flex items-center gap-2 text-[11px] text-washi-400">
                <Loader2 className="h-3 w-3 animate-spin text-amber-soft" />
                <span>{authStatusMsg}</span>
              </p>
            )}
          </div>
        )}

        {authError && <p className="text-xs text-rose-300">{authError}</p>}
      </div>

      {/* Provider 2: Local Sync Folder */}
      <div className="rounded-xl border border-white/[0.07] bg-ink-900/65 p-4 space-y-3">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="flex items-start gap-2.5">
            <FolderSync className="mt-0.5 h-4 w-4 shrink-0 text-sky-300" />
            <div>
              <p className="text-xs font-semibold text-washi-100">
                {t("settings.sync.folderSection")}
              </p>
              <p className="mt-0.5 text-[11px] text-washi-500">{t("settings.sync.folderDesc")}</p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={folderBusy}
              onClick={() => void handlePickFolder()}
              className="flex items-center gap-1.5 rounded-xl border border-white/15 bg-ink-850 px-3 py-1.5 text-xs font-medium text-washi-100 transition-colors hover:border-sky-400/50 hover:bg-ink-800 disabled:opacity-50"
            >
              {folderBusy ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin text-sky-300" />
              ) : (
                <FolderSync className="h-3.5 w-3.5 text-sky-300" />
              )}
              <span>{t("settings.sync.chooseFolder")}</span>
            </button>
            {syncStatus?.folderPath && (
              <button
                type="button"
                disabled={folderBusy}
                onClick={() => void handleClearFolder()}
                className="rounded-xl border border-white/10 bg-ink-950 px-2.5 py-1.5 text-[11px] text-washi-400 transition-colors hover:border-rose-500/40 hover:text-rose-300"
              >
                {t("settings.sync.clearFolder")}
              </button>
            )}
          </div>
        </div>

        <p className="truncate rounded-lg border border-white/[0.06] bg-ink-950/75 px-3 py-1.5 font-mono text-[11px] text-washi-300">
          {syncStatus?.folderPath ?? t("settings.sync.folderNone")}
        </p>
      </div>

      {/* Auto-sync toggle */}
      {!compact && (
        <label className="flex cursor-pointer items-start gap-3 rounded-xl border border-white/[0.06] bg-ink-900/60 px-3.5 py-3">
          <input
            type="checkbox"
            checked={settings.syncAutoEnabled}
            onChange={(e) => void handleToggleAutoSync(e.target.checked)}
            className="mt-0.5 h-4 w-4 rounded accent-amber-500"
          />
          <span className="space-y-0.5">
            <span className="block text-xs font-medium text-washi-100">
              {t("settings.sync.autoTitle")}
            </span>
            <span className="block text-[11px] text-washi-500">
              {t("settings.sync.autoDesc")}
            </span>
          </span>
        </label>
      )}

      {/* Portable Backup Export / Import (.kotozumi.json) */}
      {!compact && (
        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-white/[0.06] pt-4">
          <div className="max-w-md space-y-0.5">
            <p className="text-xs font-semibold text-washi-100">
              {t("settings.sync.backupSection")}
            </p>
            <p className="text-[11px] leading-relaxed text-washi-500">
              {t("settings.sync.backupDesc")}
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={backupBusy}
              onClick={() => void handleExportBackup()}
              className="flex items-center gap-1.5 rounded-xl border border-white/12 bg-ink-900 px-3 py-2 text-xs font-medium text-washi-100 transition-colors hover:border-amber-accent/50 hover:bg-ink-800 disabled:opacity-50"
            >
              <Download className="h-3.5 w-3.5 text-amber-soft" />
              <span>{t("settings.sync.exportBtn")}</span>
            </button>
            <button
              type="button"
              disabled={backupBusy}
              onClick={() => void handleStartImportBackup()}
              className="flex items-center gap-1.5 rounded-xl border border-white/12 bg-ink-900 px-3 py-2 text-xs font-medium text-washi-100 transition-colors hover:border-sky-400/50 hover:bg-ink-800 disabled:opacity-50"
            >
              <Upload className="h-3.5 w-3.5 text-sky-300" />
              <span>{t("settings.sync.importBtn")}</span>
            </button>
          </div>
        </div>
      )}

      {/* Import Mode Confirmation Dialog (Merge vs Replace) */}
      {pendingImportPath && (
        <div
          role="dialog"
          aria-modal="true"
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-xs"
          onClick={() => {
            if (!backupBusy) setPendingImportPath(null);
          }}
        >
          <div
            className="w-full max-w-lg rounded-2xl border border-white/12 bg-ink-850 p-5 shadow-2xl shadow-black/75 space-y-4"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-start justify-between gap-3">
              <div>
                <h3 className="text-sm font-semibold text-washi-100">
                  {t("settings.sync.importModalTitle")}
                </h3>
                <p className="mt-1 text-xs text-washi-500">
                  {t("settings.sync.importModalDesc")}
                </p>
              </div>
              <button
                type="button"
                disabled={backupBusy}
                onClick={() => setPendingImportPath(null)}
                className="rounded-lg p-1 text-washi-500 hover:bg-white/10 hover:text-washi-100"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <p className="truncate rounded-lg border border-white/[0.07] bg-ink-950 px-3 py-2 font-mono text-[11px] text-washi-300">
              {t("settings.sync.importModalFile", { path: pendingImportPath })}
            </p>

            <div className="space-y-2.5">
              <label
                className={`flex cursor-pointer items-start gap-3 rounded-xl border p-3 transition-colors ${
                  importMode === "merge"
                    ? "border-amber-accent/55 bg-amber-accent/10"
                    : "border-white/10 bg-ink-900/70 hover:border-white/20"
                }`}
              >
                <input
                  type="radio"
                  name="import-mode"
                  checked={importMode === "merge"}
                  onChange={() => setImportMode("merge")}
                  className="mt-1 accent-amber-500"
                />
                <span className="space-y-0.5">
                  <span className="block text-xs font-semibold text-washi-100">
                    {t("settings.sync.importMergeTitle")}
                  </span>
                  <span className="block text-[11px] leading-relaxed text-washi-400">
                    {t("settings.sync.importMergeDesc")}
                  </span>
                </span>
              </label>

              <label
                className={`flex cursor-pointer items-start gap-3 rounded-xl border p-3 transition-colors ${
                  importMode === "replace"
                    ? "border-rose-500/55 bg-rose-950/35"
                    : "border-white/10 bg-ink-900/70 hover:border-white/20"
                }`}
              >
                <input
                  type="radio"
                  name="import-mode"
                  checked={importMode === "replace"}
                  onChange={() => setImportMode("replace")}
                  className="mt-1 accent-rose-500"
                />
                <span className="space-y-0.5">
                  <span className="flex items-center gap-1.5 text-xs font-semibold text-washi-100">
                    <AlertTriangle className="h-3.5 w-3.5 text-rose-400" />
                    <span>{t("settings.sync.importReplaceTitle")}</span>
                  </span>
                  <span className="block text-[11px] leading-relaxed text-washi-400">
                    {t("settings.sync.importReplaceDesc")}
                  </span>
                </span>
              </label>
            </div>

            <div className="flex items-center justify-end gap-2 pt-2">
              <button
                type="button"
                disabled={backupBusy}
                onClick={() => setPendingImportPath(null)}
                className="rounded-xl border border-white/10 bg-ink-900 px-3.5 py-2 text-xs font-medium text-washi-300 hover:bg-ink-800 hover:text-washi-100"
              >
                {t("common.cancel")}
              </button>
              <button
                type="button"
                disabled={backupBusy}
                onClick={() => void handleConfirmImport()}
                className={`flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold transition-colors disabled:opacity-50 ${
                  importMode === "replace"
                    ? "bg-rose-500 text-white hover:bg-rose-400"
                    : "bg-amber-accent text-ink-950 hover:bg-amber-soft"
                }`}
              >
                {backupBusy && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                <span>
                  {importMode === "replace"
                    ? t("settings.sync.importConfirmReplace")
                    : t("settings.sync.importConfirmMerge")}
                </span>
              </button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
