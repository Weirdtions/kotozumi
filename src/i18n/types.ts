export type Language = "en" | "es" | "ja";

export const DEFAULT_LANGUAGE: Language = "en";

export interface LanguageOption {
  code: Language;
  nativeName: string;
  locale: string;
}

export const SUPPORTED_LANGUAGES: readonly LanguageOption[] = [
  { code: "en", nativeName: "English", locale: "en-US" },
  { code: "es", nativeName: "Español", locale: "es-ES" },
  { code: "ja", nativeName: "日本語", locale: "ja-JP" },
] as const;

export function normalizeLanguage(raw: string | null | undefined): Language {
  const lower = raw?.trim().toLowerCase();
  if (lower === "es" || lower === "ja" || lower === "en") return lower;
  return DEFAULT_LANGUAGE;
}

export function intlLocale(lang: Language): string {
  switch (lang) {
    case "es":
      return "es-ES";
    case "ja":
      return "ja-JP";
    default:
      return "en-US";
  }
}
