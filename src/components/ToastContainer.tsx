import { AlertTriangle, CheckCircle2, Info, X, XCircle } from "lucide-react";

import { useI18n } from "../i18n";
import { useLibraryStore, type ToastTone } from "../store/useLibraryStore";

const TONE_STYLES: Record<ToastTone, { border: string; icon: typeof Info; iconColor: string }> = {
  info: {
    border: "border-white/12 bg-ink-850/95",
    icon: Info,
    iconColor: "text-sky-400",
  },
  success: {
    border: "border-emerald-500/30 bg-ink-850/95",
    icon: CheckCircle2,
    iconColor: "text-emerald-400",
  },
  warning: {
    border: "border-amber-500/35 bg-ink-850/95",
    icon: AlertTriangle,
    iconColor: "text-amber-400",
  },
  error: {
    border: "border-rose-500/40 bg-ink-850/95",
    icon: XCircle,
    iconColor: "text-rose-400",
  },
};

export function ToastContainer() {
  const { t } = useI18n();
  const toasts = useLibraryStore((s) => s.toasts);
  const dismissToast = useLibraryStore((s) => s.dismissToast);

  if (toasts.length === 0) return null;

  return (
    <div
      aria-live="polite"
      className="pointer-events-none fixed right-5 bottom-5 z-50 flex w-88 max-w-[calc(100vw-2rem)] flex-col gap-2"
    >
      {toasts.map((toast) => {
        const style = TONE_STYLES[toast.tone];
        const Icon = style.icon;
        return (
          <div
            key={toast.id}
            className={`pointer-events-auto flex items-start gap-3 rounded-xl border px-3.5 py-3 shadow-xl shadow-black/50 backdrop-blur-md ${style.border}`}
          >
            <Icon className={`mt-0.5 h-4 w-4 shrink-0 ${style.iconColor}`} />
            <div className="min-w-0 flex-1">
              <p className="text-sm font-medium leading-snug text-washi-100">{toast.title}</p>
              {toast.detail && (
                <p className="mt-0.5 text-xs leading-relaxed text-washi-300/80">{toast.detail}</p>
              )}
            </div>
            <button
              type="button"
              onClick={() => dismissToast(toast.id)}
              aria-label={t("common.dismissNotice")}
              className="rounded-md p-0.5 text-washi-500 transition-colors hover:bg-white/10 hover:text-washi-100"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        );
      })}
    </div>
  );
}
