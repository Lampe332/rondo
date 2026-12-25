// Reads one text aloud at a time, sentence by sentence (Chromium drops long utterances). Pausing
// ends the running sentence and goes on from its start: the browser's own pause fails on phones and
// with online voices, and it would hold up every other page too.

import { useSyncExternalStore } from "react";
import { maxChars, sentences, type Sentence } from "./speech";
import { settingsOf } from "./store";
import { synth, voiceOf, withVoices } from "./voices";

/** A message's id, or the sample on a settings page. */
export type ReadId = number | "sample";
export type Reading = {
  id: ReadId | null;
  status: "idle" | "playing" | "paused";
  /** The sentence being said, as a place in `text`. */
  at: { start: number; end: number } | null;
  text: string;
  /** Why the last try ended: no voice on this device, or the voice failed. */
  problem: "none" | "failed" | null;
};

const IDLE: Reading = { id: null, status: "idle", at: null, text: "", problem: null };
let now = IDLE;
const listeners = new Set<() => void>();

let queue: Sentence[] = [];
/** The text may still grow: an empty queue waits instead of ending. */
let live = false;
/** Everything before this place is said or queued. */
let taken = 0;
let max = maxChars(1);
let figure: number | null = null;
/** Read narration although it is switched off: a text without any speech, asked for by hand. */
let everything = false;
/** Goes up with every start, pause and stop, so late events of an older utterance change nothing. */
let turn = 0;
/** Kept here: Chromium forgets the `end` event of an utterance nobody holds on to. */
let current: SpeechSynthesisUtterance | null = null;
let watch: number | undefined;

function set(next: Partial<Reading>) {
  now = { ...now, ...next };
  listeners.forEach((fn) => fn());
}

export function subscribeReading(fn: () => void) {
  listeners.add(fn);
  return () => void listeners.delete(fn);
}
export const reading = () => now;
export const useReading = () => useSyncExternalStore(subscribeReading, reading);

function hush() {
  turn++;
  current = null;
  window.clearInterval(watch);
  if (synth && (synth.speaking || synth.pending || synth.paused)) {
    synth.cancel();
    synth.resume();
  }
}

/** Ends reading at once. */
export function stopReading() {
  live = false;
  queue = [];
  if (now === IDLE) return;
  hush();
  now = IDLE;
  listeners.forEach((fn) => fn());
}

function fail(problem: "none" | "failed") {
  const id = now.id;
  stopReading();
  set({ id, problem });
}

function next() {
  const mine = ++turn;
  current = null;
  window.clearInterval(watch);
  const s = settingsOf(figure);
  if (s.teller === "off" && !everything) while (queue[0]?.kind === "tell") queue.shift();
  const job = queue[0];
  if (!job) {
    if (live) set({ at: null });
    else stopReading();
    return;
  }
  withVoices(({ list }) => {
    if (mine !== turn || !synth) return;
    const main = voiceOf(s.voice, list);
    const voice = job.kind === "tell" && s.teller === "other" ? voiceOf(s.tellVoice, list, main) : main;
    if (!voice) return fail("none");
    const u = new SpeechSynthesisUtterance(job.text);
    u.voice = voice;
    u.lang = voice.lang;
    u.rate = s.rate;
    u.pitch = s.pitch;
    const done = () => {
      if (mine !== turn) return;
      queue.shift();
      next();
    };
    u.onend = done;
    u.onerror = (e) => {
      if (mine !== turn) return;
      // Another page took the voice over: that is an end, not a fault.
      if (e.error === "canceled" || e.error === "interrupted") stopReading();
      else fail("failed");
    };
    current = u;
    set({ at: { start: job.start, end: job.end } });
    synth.speak(u);
    // Some voices never report their end: a silent engine counts as one.
    let quiet = 0;
    watch = window.setInterval(() => {
      if (current !== u || !synth) return;
      quiet = synth.speaking || synth.pending ? 0 : quiet + 1;
      if (quiet >= 4) done();
    }, 500);
  });
}

function begin(id: ReadId, text: string, characterId: number | null) {
  stopReading();
  figure = characterId;
  taken = 0;
  max = maxChars(settingsOf(characterId).rate);
  set({ id, status: "playing", at: null, text, problem: null });
}

/** Reads a finished text from its start. */
export function readAloud(id: ReadId, raw: string, characterId: number | null) {
  if (!synth) return set({ ...IDLE, id, problem: "none" });
  const text = raw.trimStart();
  begin(id, text, characterId);
  queue = sentences(text, { done: true, max });
  everything = !queue.some((q) => q.kind === "say");
  next();
}

/** Starts to read a text that is being written, from `from` on; `feedLive` brings the text. */
export function beginLive(id: ReadId, from: number, characterId: number | null) {
  if (!synth) return;
  begin(id, "", characterId);
  everything = false;
  taken = from;
  live = true;
}

/** The text as far as it is written. Each sentence is queued once, as soon as it is complete. */
export function feedLive(id: ReadId, raw: string, done: boolean) {
  if (!live || now.id !== id) return;
  const text = raw.trimStart();
  const more = sentences(text, { done, from: taken, max });
  const waiting = queue.length === 0;
  queue.push(...more);
  if (more.length) taken = more[more.length - 1].end;
  if (done) live = false;
  if (text !== now.text) set({ text });
  if (now.status === "playing" && waiting && (queue.length || done)) next();
}

export function pauseReading() {
  if (now.status !== "playing") return;
  hush();
  set({ status: "paused" });
}

export function resumeReading() {
  if (now.status !== "paused") return;
  set({ status: "playing" });
  next();
}

window.addEventListener("hashchange", stopReading);
window.addEventListener("pagehide", stopReading);
