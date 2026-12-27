import type { TranslationKey } from "../i18n";

export type WsPresetId = "lunaOrigin" | "lunaRoot" | "textractor" | "custom";

export interface WsPreset {
  id: Exclude<WsPresetId, "custom">;
  labelKey: TranslationKey;
  url: string;
}

export const WS_PRESETS: readonly WsPreset[] = [
  {
    id: "lunaOrigin",
    labelKey: "wsPreset.lunaOrigin",
    url: "ws://127.0.0.1:2333/api/ws/text/origin",
  },
  {
    id: "lunaRoot",
    labelKey: "wsPreset.lunaRoot",
    url: "ws://127.0.0.1:2333",
  },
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
