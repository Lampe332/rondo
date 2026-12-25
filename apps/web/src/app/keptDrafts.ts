// Unsaved edits of cards and personas: kept on this device until they are saved or thrown away, so a
// reload or a look at another screen does not lose them. One localStorage entry per draft.

import { useSyncExternalStore } from "react";
import type { Card } from "../api";

const MAX_CHARS = 300_000; // a longer draft lives as long as the page
const MAX_COUNT = 20;
const MAX_AGE = 30 * 24 * 3600 * 1000;

type Entry<T> = { at: number; draft: T };

export type KeptDrafts<T> = {
  subscribe: (l: () => void) => () => void;
  all: () => Record<string, T>;
  /** null drops the draft; with `sent` only while it still is what was sent. */
  set: (key: string, draft: T | null, sent?: T) => void;
  /** The draft belongs to another key now; one that still is what was sent is dropped. */
  move: (from: string, to: string, sent: T) => void;
};

const equal = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

export function keptDrafts<T extends object>(prefix: string): KeptDrafts<T> {
  let drafts: Record<string, T> | null = null;
  const listeners = new Set<() => void>();

  /** The stored drafts, newest first; old, broken and surplus ones are removed. */
  const tidy = (): Record<string, T> => {
    const found: [string, Entry<T>][] = [];
    try {
      const keys = Array.from({ length: localStorage.length }, (_, i) => localStorage.key(i)).filter((k) => k?.startsWith(prefix)) as string[];
      for (const k of keys) {
        let e: Partial<Entry<T>> | null = null;
        try {
          e = JSON.parse(localStorage.getItem(k) ?? "null") as Partial<Entry<T>> | null;
        } catch {
          // broken: removed below
        }
        if (e && typeof e.at === "number" && Date.now() - e.at < MAX_AGE && e.draft && typeof e.draft === "object") found.push([k, e as Entry<T>]);
        else localStorage.removeItem(k);
      }
      found.sort((a, b) => b[1].at - a[1].at);
      for (const [k] of found.splice(MAX_COUNT)) localStorage.removeItem(k);
    } catch {
      // blocked storage: the drafts live as long as the page
    }
    return Object.fromEntries(found.map(([k, e]) => [k.slice(prefix.length), e.draft]));
  };

  const all = () => (drafts ??= tidy());
  const set = (key: string, draft: T | null, sent?: T) => {
    const { [key]: old, ...rest } = all();
    if (!draft && (!old || (sent && !equal(old, sent)))) return;
    drafts = draft ? { ...rest, [key]: draft } : rest;
    try {
      const text = draft ? JSON.stringify({ at: Date.now(), draft } satisfies Entry<T>) : "";
      if (text && text.length <= MAX_CHARS) localStorage.setItem(prefix + key, text);
      else localStorage.removeItem(prefix + key);
      if (draft && !old) tidy();
    } catch {
      // full or blocked storage: the draft lives as long as the page
    }
    for (const l of listeners) l();
  };
  return {
    subscribe: (l) => {
      listeners.add(l);
      return () => void listeners.delete(l);
    },
    all,
    set,
    move: (from, to, sent) => {
      const old = all()[from];
      if (!old) return;
      if (!equal(old, sent)) set(to, old);
      set(from, null);
    },
  };
}

export const useKeptDrafts = <T,>(store: KeptDrafts<T>) => useSyncExternalStore(store.subscribe, store.all);

/** Unsaved card edits: "char:3", "chat:12". */
export const cardDrafts = keptDrafts<Card>("rp-card-draft:");
