// Voices belong to the device (each has other ones installed), so the choices live in its
// localStorage: `rp-voice` for everyone, `rp-voice:<character>` what one figure does differently,
// `rp-voice-auto:<chat>` for "read answers aloud by themselves".

import { useSyncExternalStore } from "react";

/** How narration is read: in the figure's voice, in one of its own, or not at all. */
export type Teller = "same" | "other" | "off";
/** `voice`/`tellVoice`: the voiceURI, "" = the one that suits the app's language. */
export type VoiceSettings = { voice: string; rate: number; pitch: number; teller: Teller; tellVoice: string };

export const RATE = { min: 0.5, max: 2, step: 0.05 };
export const PITCH = { min: 0.5, max: 1.5, step: 0.05 };
const DEFAULTS: VoiceSettings = { voice: "", rate: 1, pitch: 1, teller: "same", tellVoice: "" };

const listeners = new Set<() => void>();
/** Blocked storage: the choice lives as long as the page. */
const memory = new Map<string, string>();

const changed = () => listeners.forEach((fn) => fn());
window.addEventListener("storage", (e) => {
  if (e.key === null || e.key.startsWith("rp-voice")) changed();
});

function subscribe(fn: () => void) {
  listeners.add(fn);
  return () => void listeners.delete(fn);
}

function read(key: string): string {
  try {
    return localStorage.getItem(key) ?? memory.get(key) ?? "";
  } catch {
    return memory.get(key) ?? "";
  }
}

function write(key: string, value: string) {
  memory.delete(key);
  try {
    if (value) localStorage.setItem(key, value);
    else localStorage.removeItem(key);
  } catch {
    memory.set(key, value);
  }
  changed();
}

const within = (n: unknown, r: { min: number; max: number }) => (typeof n === "number" && n >= r.min && n <= r.max ? n : undefined);

function parse(raw: string): Partial<VoiceSettings> {
  try {
    const v = JSON.parse(raw || "{}") as Record<string, unknown>;
    const out: Partial<VoiceSettings> = {};
    if (typeof v.voice === "string") out.voice = v.voice;
    if (typeof v.tellVoice === "string") out.tellVoice = v.tellVoice;
    if (v.teller === "same" || v.teller === "other" || v.teller === "off") out.teller = v.teller;
    const rate = within(v.rate, RATE);
    const pitch = within(v.pitch, PITCH);
    if (rate !== undefined) out.rate = rate;
    if (pitch !== undefined) out.pitch = pitch;
    return out;
  } catch {
    return {};
  }
}

const keyOf = (characterId: number | null) => (characterId === null ? "rp-voice" : `rp-voice:${characterId}`);

/** What counts for a figure right now (null: for everyone). */
export function settingsOf(characterId: number | null): VoiceSettings {
  return { ...DEFAULTS, ...parse(read("rp-voice")), ...(characterId === null ? {} : parse(read(keyOf(characterId)))) };
}

/** The choices of a figure or of everyone: `own` is what is set right there, `all` what counts. */
export function useVoiceSettings(characterId: number | null) {
  const common = useSyncExternalStore(subscribe, () => read("rp-voice"));
  const raw = useSyncExternalStore(subscribe, () => read(keyOf(characterId)));
  const own = parse(raw);
  const base: VoiceSettings = characterId === null ? DEFAULTS : { ...DEFAULTS, ...parse(common) };
  return {
    own,
    all: { ...base, ...own } as VoiceSettings,
    /** Sets some of them; `undefined` gives one back to the level above. */
    set: (patch: Partial<VoiceSettings>) => {
      const next = Object.fromEntries(Object.entries({ ...own, ...patch }).filter(([, v]) => v !== undefined));
      write(keyOf(characterId), Object.keys(next).length ? JSON.stringify(next) : "");
    },
    reset: () => write(keyOf(characterId), ""),
  };
}

const autoKey = (chatId: number) => `rp-voice-auto:${chatId}`;
export const useAuto = (chatId: number) => useSyncExternalStore(subscribe, () => read(autoKey(chatId)) === "1");
export const setAuto = (chatId: number, on: boolean) => write(autoKey(chatId), on ? "1" : "");

// "Show me the voices of this chat": Ctrl+K and a failed reading ask, the chat on screen opens the
// tab "Vorlesen" of its panel (chat/panel.ts).
const PANEL = "rp-voice-panel";
export const showVoicePanel = (_on = true) => void window.dispatchEvent(new Event(PANEL));
export function onVoicePanelRequest(fn: () => void): () => void {
  window.addEventListener(PANEL, fn);
  return () => window.removeEventListener(PANEL, fn);
}
