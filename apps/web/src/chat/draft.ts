// The unsent text of each chat stays on this device until it is sent, across reloads and chat
// changes. A message on its way is kept beside it until the chat holds it: refused by the server or
// lost with the connection, it goes back into the field, before anything typed since.

import { useEffect } from "react";

const draftKey = (chatId: number) => `rp-draft:${chatId}`;
const sentKey = (chatId: number) => `rp-sending:${chatId}`;

/** Private windows and blocked storage: the texts live as long as the page. */
const memory = new Map<string, string>();

function read(key: string): string {
  try {
    return memory.get(key) ?? localStorage.getItem(key) ?? "";
  } catch {
    return "";
  }
}

function write(key: string, text: string) {
  memory.delete(key);
  try {
    if (text) localStorage.setItem(key, text);
    else localStorage.removeItem(key);
  } catch {
    memory.set(key, text);
  }
}

export const loadDraft = (chatId: number) => read(draftKey(chatId));
export const saveDraft = (chatId: number, text: string) => write(draftKey(chatId), text);

/** `after`: the newest message the chat had when the text was sent; the text itself comes later. */
export type Sent = { text: string; after: number };

export const holdSent = (chatId: number, sent: Sent) => write(sentKey(chatId), JSON.stringify(sent));
export const dropSent = (chatId: number) => write(sentKey(chatId), "");
export function heldSent(chatId: number): Sent | null {
  try {
    const v = JSON.parse(read(sentKey(chatId)) || "null") as Partial<Sent> | null;
    return v && typeof v.text === "string" && typeof v.after === "number" ? { text: v.text, after: v.after } : null;
  } catch {
    return null;
  }
}

const BACK = "rp-draft-back";
/** The message did not arrive: its text is the chat's draft again. */
export function giveBack(chatId: number) {
  const sent = heldSent(chatId);
  if (!sent) return;
  const since = loadDraft(chatId);
  saveDraft(chatId, since.trim() ? `${sent.text}\n\n${since}` : sent.text);
  dropSent(chatId);
  window.dispatchEvent(new CustomEvent<number>(BACK, { detail: chatId }));
}

/** Tells the chat on screen that its draft holds a returned message. */
export function useDraftBack(chatId: number | undefined, fn: (text: string) => void) {
  useEffect(() => {
    if (chatId === undefined) return;
    const onBack = (e: Event) => {
      if ((e as CustomEvent<number>).detail === chatId) fn(loadDraft(chatId));
    };
    window.addEventListener(BACK, onBack);
    return () => window.removeEventListener(BACK, onBack);
  }, [chatId, fn]);
}
