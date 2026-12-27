import { useEffect, useId, useRef, useState } from "react";
import { Check, ChevronDown } from "lucide-react";

export interface DarkSelectOption {
  value: string;
  label: string;
  muted?: boolean;
}

interface DarkSelectProps {
  value: string;
  options: DarkSelectOption[];
  onChange: (value: string) => void;
  onOpen?: () => void;
  ariaLabel: string;
  placeholder?: string;
  className?: string;
  size?: "sm" | "xs";
  disabled?: boolean;
}

/**
 * Custom dark dropdown that renders consistently across WebKitGTK (Linux),
 * WebView2 (Windows), and WebKit (macOS) without native white GTK select popups.
 */
export function DarkSelect({
  value,
  options,
  onChange,
  onOpen,
  ariaLabel,
  placeholder,
  className = "",
  size = "sm",
  disabled = false,
}: DarkSelectProps) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const listboxId = useId();

  const selected = options.find((o) => o.value === value);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(false);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  const toggle = () => {
    if (disabled) return;
    setOpen((prev) => {
      const next = !prev;
      if (next) onOpen?.();
      return next;
    });
  };

  const triggerPadding = size === "xs" ? "px-2 py-1 text-[11px]" : "px-2.5 py-1.5 text-xs";

  return (
    <div ref={rootRef} className={`relative min-w-0 ${className}`}>
      <button
        type="button"
        disabled={disabled}
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listboxId}
        onClick={toggle}
        className={`flex w-full items-center justify-between gap-1.5 rounded-lg border border-white/10 bg-ink-850 text-left text-washi-100 outline-none transition-colors hover:border-white/20 focus:border-amber-accent/60 disabled:opacity-50 ${triggerPadding}`}
      >
        <span
          className={`min-w-0 flex-1 truncate ${
            selected?.muted || !selected ? "text-washi-300" : "text-washi-100"
          }`}
        >
          {selected?.label ?? placeholder ?? ""}
        </span>
        <ChevronDown
          className={`h-3.5 w-3.5 shrink-0 text-washi-500 transition-transform ${
            open ? "rotate-180 text-amber-soft" : ""
          }`}
        />
      </button>

      {open && (
        <ul
          id={listboxId}
          role="listbox"
          aria-label={ariaLabel}
          className="absolute right-0 left-0 z-50 mt-1 max-h-60 overflow-y-auto rounded-xl border border-white/12 bg-ink-900 p-1 shadow-2xl shadow-black/75"
        >
          {options.map((opt) => {
            const isSelected = opt.value === value;
            return (
              <li key={opt.value} role="option" aria-selected={isSelected}>
                <button
                  type="button"
                  onClick={() => {
                    onChange(opt.value);
                    setOpen(false);
                  }}
                  className={`flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs transition-colors ${
                    isSelected
                      ? "bg-amber-accent/15 font-medium text-amber-soft"
                      : opt.muted
                        ? "text-washi-300 hover:bg-white/[0.06] hover:text-washi-100"
                        : "text-washi-100 hover:bg-white/[0.06]"
                  }`}
                >
                  <span className="min-w-0 flex-1 truncate">{opt.label}</span>
                  {isSelected && <Check className="h-3.5 w-3.5 shrink-0 text-amber-soft" />}
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
