// The voices this device has. Browsers hand the list over late (`voiceschanged`), some never:
// after a moment without any the list counts as empty.

import { useSyncExternalStore } from "react";
import { lang, locale } from "../i18n";

export const synth: SpeechSynthesis | null = "speechSynthesis" in window && "SpeechSynthesisUtterance" in window ? window.speechSynthesis : null;

export type VoiceList = { state: "unsupported" | "loading" | "none" | "ready"; list: SpeechSynthesisVoice[] };

const WAIT_MS = 3000;
let now: VoiceList = { state: synth ? "loading" : "unsupported", list: [] };
let asked = false;
const listeners = new Set<() => void>();

function refresh(settle: boolean) {
  if (!synth) return;
  const list = synth.getVoices();
  if (list.length === 0 && !settle && now.state === "loading") return;
  now = { state: list.length ? "ready" : "none", list };
  listeners.forEach((fn) => fn());
}

function ask() {
  if (asked || !synth) return;
  asked = true;
  synth.addEventListener("voiceschanged", () => refresh(false));
  window.setTimeout(() => now.state === "loading" && refresh(true), WAIT_MS);
  refresh(false);
}

function subscribe(fn: () => void) {
  listeners.add(fn);
  ask();
  return () => void listeners.delete(fn);
}

export const useVoices = () => useSyncExternalStore(subscribe, () => now);

/** Calls back once the list is known (at once if it is). */
export function withVoices(fn: (v: VoiceList) => void) {
  ask();
  if (now.state !== "loading") return fn(now);
  const off = subscribe(() => {
    if (now.state === "loading") return;
    off();
    fn(now);
  });
}

/** Such a voice sends the text to a service on the internet; it is never picked by the app itself. */
export const isOnline = (v: SpeechSynthesisVoice) => !v.localService;

/** Android writes "de_DE". */
const tag = (v: SpeechSynthesisVoice) => v.lang.replace("_", "-");
export const langOf = (v: SpeechSynthesisVoice) => tag(v).split("-")[0].toLowerCase();

/** The voice on this device that suits the app's language best; `not` is left out when there is another. */
export function suggested(list: SpeechSynthesisVoice[], not?: SpeechSynthesisVoice | null): SpeechSynthesisVoice | null {
  const local = list.filter((v) => !isOnline(v));
  const want = not ? langOf(not) : lang();
  const own = local.filter((v) => langOf(v) === want);
  const from = own.length ? own : not ? [] : local;
  const free = from.filter((v) => v !== not);
  const region = free.filter((v) => tag(v) === locale());
  return region.find((v) => v.default) ?? region[0] ?? free.find((v) => v.default) ?? free[0] ?? not ?? null;
}

/** The chosen voice, or the suggested one when none is chosen or it is gone from this device. */
export const voiceOf = (uri: string, list: SpeechSynthesisVoice[], not?: SpeechSynthesisVoice | null) =>
  list.find((v) => uri !== "" && v.voiceURI === uri) ?? suggested(list, not);

function langName(code: string): string {
  try {
    const name = new Intl.DisplayNames([locale()], { type: "language" }).of(code) ?? code;
    return name.charAt(0).toLocaleUpperCase(locale()) + name.slice(1);
  } catch {
    return code;
  }
}

/** "Microsoft Hedda - German (Germany)" is "Hedda", and "Hedda (Schweiz)" outside the usual region. */
export function voiceName(v: SpeechSynthesisVoice): string {
  const name = v.name
    .replace(/^(Microsoft|Google|Apple)\s+(?=\S)/, "")
    .replace(/\s+Online \(Natural\)/i, "")
    .replace(/\s+-\s+.+$/, "")
    .trim();
  const region = tag(v).split("-").find((p, i) => i > 0 && /^[A-Z]{2}$/i.test(p));
  if (!region || region.toLowerCase() === langOf(v) || tag(v) === locale()) return name;
  try {
    return `${name} (${new Intl.DisplayNames([locale()], { type: "region" }).of(region.toUpperCase())})`;
  } catch {
    return name;
  }
}

/** Voices by language, the app's own first; in each the ones on this device before the online ones. */
export function groups(list: SpeechSynthesisVoice[]): { code: string; name: string; voices: SpeechSynthesisVoice[] }[] {
  const by = new Map<string, SpeechSynthesisVoice[]>();
  for (const v of list) by.set(langOf(v), [...(by.get(langOf(v)) ?? []), v]);
  return [...by]
    .map(([code, voices]) => ({ code, name: langName(code), voices: [...voices].sort((a, b) => Number(isOnline(a)) - Number(isOnline(b)) || a.name.localeCompare(b.name)) }))
    .sort((a, b) => Number(b.code === lang()) - Number(a.code === lang()) || a.name.localeCompare(b.name, locale()));
}
