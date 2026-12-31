import type { TranslationKey } from "../i18n";

export type WsPresetId = "textractor" | "custom";

export interface WsPreset {
  id: Exclude<WsPresetId, "custom">;
  labelKey: TranslationKey;
  url: string;
}

export const WS_PRESETS: readonly WsPreset[] = [
  {
    id: "textractor",
    labelKey: "wsPreset.textractor",
    url: "ws://127.0.0.1:6677",
  },
] as const;

export function detectWsPreset(url: string): WsPresetId {
  const normalized = url.trim().replace(/\/+$/, "");
  for (const preset of WS_PRESETS) {
    if (preset.url.replace(/\/+$/, "") === normalized) {
      return preset.id;
    }
  }
  return "custom";
}
