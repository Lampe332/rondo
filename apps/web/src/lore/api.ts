// Lorebooks as the server has them: types, the one loading hook and the news that something changed.

import { useCallback, useEffect, useRef, useState } from "react";
import { api, ApiError, errorText } from "../api";

export type LoreEntry = {
  id: string;
  title: string;
  /** One of them in the last messages brings the entry into the chat. */
  keys: string[];
  /** When there are any, one of these has to occur as well. */
  secondary: string[];
  content: string;
  enabled: boolean;
  /** Always in the chat, whatever is written. */
  constant: boolean;
  case_sensitive: boolean;
  whole_word: boolean;
  order: number;
  priority: number;
};

/** What the editor changes. */
export type BookDraft = {
  name: string;
  description: string;
  global: boolean;
  characters: number[];
  scan_depth: number;
  budget: number;
  recursive: boolean;
  entries: LoreEntry[];
};
/** `id` is null for the book inside a character's card. */
export type Book = BookDraft & { id: number | null; updated_at: number };
export type BookRow = { id: number; name: string; description: string; entries: number; global: boolean; characters: number[]; updated_at: number };

export type Hit = { id: string; title: string; by: string };

export type ChatLore = {
  card: { entries: number; on: boolean };
  books: { id: number; name: string; entries: number; on: boolean; why: "global" | "character" | "chat" | "" }[];
  /** The entries the last reply was written with; null: not known, nothing was written since the app started. */
  last: { title: string; book: string; by: string }[] | null;
};

/** What the address asks for: a book, a new one, the book in a character's card, or the list. */
export type LoreSel = number | "new" | `card:${number}`;

const EVENT = "rp-lorebooks";
/** A lorebook changed, here or on another device: everything on screen reads again. */
export const tellLoreChanged = () => window.dispatchEvent(new Event(EVENT));

/** Reads `path` and reads it again after every change of a lorebook (and when `again` changes). An
 *  answer that was overtaken by a newer request is dropped. */
export function useLore<T>(path: string | null, again: unknown = null) {
  const [state, setState] = useState<{ path: string | null; data: T | null; error: string }>({ path: null, data: null, error: "" });
  const turn = useRef(0);
  const reload = useCallback(async () => {
    if (path === null) return;
    const mine = ++turn.current;
    try {
      const data = await api<T>(path);
      if (mine === turn.current) setState({ path, data, error: "" });
    } catch (e) {
      const gone = e instanceof ApiError && e.status === 404;
      if (mine === turn.current) setState((s) => ({ path, data: s.path === path && !gone ? s.data : null, error: errorText(e) }));
    }
  }, [path]);
  useEffect(() => {
    const read = () => void reload();
    read();
    window.addEventListener(EVENT, read);
    return () => {
      turn.current++;
      window.removeEventListener(EVENT, read);
    };
  }, [reload, again]);
  /** Shows what a change answered, without asking again. */
  const set = useCallback(
    (data: T) => {
      turn.current++;
      setState({ path, data, error: "" });
    },
    [path],
  );
  const here = state.path === path;
  return { data: here ? state.data : null, error: here ? state.error : "", reload, set };
}

let made = 0;
/** An id for an entry made here (no `randomUUID`: a phone over Wi-Fi is no secure context). */
const newId = () => `e${Date.now().toString(36)}${(++made).toString(36)}`;

export const emptyEntry = (): LoreEntry => ({
  id: newId(),
  title: "",
  keys: [],
  secondary: [],
  content: "",
  enabled: true,
  constant: false,
  case_sensitive: false,
  whole_word: true,
  order: 100,
  priority: 10,
});

/** A new book applies to all chats: one that works nowhere would look broken. */
export const emptyBook = (): BookDraft => ({ name: "", description: "", global: true, characters: [], scan_depth: 4, budget: 800, recursive: false, entries: [emptyEntry()] });

export const draftOf = ({ name, description, global, characters, scan_depth, budget, recursive, entries }: Book): BookDraft => ({ name, description, global, characters, scan_depth, budget, recursive, entries });

/** Nothing written in it yet: such an entry is not saved. */
export const isBlank = (e: LoreEntry) => !e.title.trim() && !e.content.trim() && e.keys.length === 0 && e.secondary.length === 0;

const escaped = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** The places of `text` where one of the hits' words stands, as [from, to] in order, without overlaps. */
export function hitPlaces(text: string, hits: Hit[], entries: LoreEntry[]): [number, number][] {
  const found: [number, number][] = [];
  for (const h of hits) {
    if (!h.by.trim()) continue;
    const e = entries.find((x) => x.id === h.id);
    if (e?.constant) continue;
    const word = escaped(h.by.trim());
    const source = e?.whole_word === false ? word : `(?<![\\p{L}\\p{N}_])${word}(?![\\p{L}\\p{N}_])`;
    for (const m of text.matchAll(new RegExp(source, e?.case_sensitive ? "gu" : "giu"))) found.push([m.index, m.index + m[0].length]);
  }
  found.sort((a, b) => a[0] - b[0] || b[1] - a[1]);
  return found.filter(([from], i) => !found.slice(0, i).some(([f, to]) => from >= f && from < to));
}
