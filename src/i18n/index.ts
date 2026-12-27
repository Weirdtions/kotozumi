import { useCallback } from "react";
import { create } from "zustand";

import { en, type TranslationDict, type TranslationKey } from "./en";
import { es } from "./es";
import { ja } from "./ja";
import {
  DEFAULT_LANGUAGE,
  intlLocale,
  normalizeLanguage,
  SUPPORTED_LANGUAGES,
  type Language,
} from "./types";

export { DEFAULT_LANGUAGE, SUPPORTED_LANGUAGES, intlLocale, normalizeLanguage };
export type { Language, TranslationKey };

const STORAGE_KEY = "kotozumi.uiLanguage";

const CATALOGS: Record<Language, TranslationDict> = { en, es, ja };

function readInitialLanguage(): Language {
  try {
    return normalizeLanguage(window.localStorage.getItem(STORAGE_KEY));
  } catch {
    return DEFAULT_LANGUAGE;
  }
}

function applyDocumentLang(lang: Language) {
  if (typeof document !== "undefined") {
    document.documentElement.lang = lang;
  }
  try {
    window.localStorage.setItem(STORAGE_KEY, lang);
  } catch {
    // Ignore storage errors in restricted contexts.
  }
}

interface I18nState {
  language: Language;
  setLanguage: (lang: string | null | undefined) => void;
}

const initialLanguage = readInitialLanguage();
if (typeof document !== "undefined") {
  document.documentElement.lang = initialLanguage;
}

export const useI18nStore = create<I18nState>((set) => ({
  language: initialLanguage,
  setLanguage: (raw) => {
    const next = normalizeLanguage(raw);
    applyDocumentLang(next);
    set({ language: next });
  },
}));

export function formatMessage(
  lang: Language,
  key: TranslationKey,
  vars?: Record<string, string | number>,
): string {
  const template = CATALOGS[lang][key] ?? en[key];
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : match,
  );
}

/** Non-React translation helper for stores, dialogs, and formatters. */
export function translate(
  key: TranslationKey,
  vars?: Record<string, string | number>,
): string {
  return formatMessage(useI18nStore.getState().language, key, vars);
}

export function getLanguage(): Language {
  return useI18nStore.getState().language;
}

export function getLocale(): string {
  return intlLocale(useI18nStore.getState().language);
}

/** React hook that re-renders components when the active UI language changes. */
export function useI18n() {
  const language = useI18nStore((s) => s.language);
  const setLanguage = useI18nStore((s) => s.setLanguage);
  const locale = intlLocale(language);

  const t = useCallback(
    (key: TranslationKey, vars?: Record<string, string | number>) =>
      formatMessage(language, key, vars),
    [language],
  );

  return { language, locale, setLanguage, t };
}
