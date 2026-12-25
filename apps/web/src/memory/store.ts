// What a character remembers of a chat (summary, facts), the stage note, and the suggestions for
// your next message: the calls, their errors in words, and the state the chat view shows.

import { useCallback, useEffect, useRef, useState } from "react";
import { api, ApiError, ERROR_TEXT, postJson } from "../api";
import { keysUnder, t } from "../i18n";

export type Fact = { id: number; text: string };

/** `GET /chats/{id}/memory`, and what the socket event `memory` carries. */
export type Memory = {
  summary: string;
  upto_message_id: number | null;
  /** The model extends the summary by itself when old messages drop out of the context. */
  auto: boolean;
  facts: Fact[];
  note: string;
  /** Old messages that did not fit into the context at the last reply. */
  dropped_turns: number;
  /** The model is writing the summary right now. */
  writing: boolean;
  /** The summary was changed by hand. */
  edited: boolean;
  updated_at: number | null;
};

const at = (chatId: number) => `/chats/${chatId}/memory`;

export const getMemory = (chatId: number) => api<Memory>(at(chatId));
export const putMemory = (chatId: number, change: Partial<Pick<Memory, "summary" | "auto" | "note">>) => postJson<Memory>(at(chatId), change, "PUT");
/** Answers without a body worth reading (202, 204): only whether it worked counts. */
const done = async (path: string, init: RequestInit) => {
  try {
    await api(path, init);
  } catch (e) {
    if (e instanceof ApiError) throw e; // anything else is a success without JSON in it
    if (!(e instanceof SyntaxError)) throw e;
  }
};
const json = (method: string, body: unknown): RequestInit => ({ method, headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
export const writeSummary = (chatId: number, full: boolean) => done(`${at(chatId)}/write`, json("POST", { full }));
export const stopSummary = (chatId: number) => done(`${at(chatId)}/stop`, { method: "POST" });
export const addFact = (chatId: number, text: string) => done(`${at(chatId)}/facts`, json("POST", { text }));
export const changeFact = (id: number, text: string) => done(`/memory/facts/${id}`, json("PUT", { text }));
export const deleteFact = (id: number) => done(`/memory/facts/${id}`, { method: "DELETE" });
const fetchSuggestions = (chatId: number, hint: string) =>
  postJson<{ suggestions: string[] }>(`/chats/${chatId}/suggest`, { n: 3, kind: "reply", ...(hint && { hint }) });
const stopSuggestions = (chatId: number) => done(`/chats/${chatId}/suggest/stop`, { method: "POST" });

/** What went wrong, in words; `code` decides whether loading the model would help. */
export type Fault = { code: string; text: string };

const OWN = keysUnder("memory.err.");

export function fault(e: unknown): Fault {
  const code = e instanceof ApiError ? e.code : "unknown";
  const own = OWN.find((k) => k === `memory.err.${code}`);
  return { code, text: own ? t(own) : (ERROR_TEXT[code] ?? t("memory.err.failed")) };
}

const EVENT = "rp-memory";

/** The socket event `memory`: handed to the chat on screen. */
export const tellMemory = (ev: unknown) => window.dispatchEvent(new CustomEvent(EVENT, { detail: ev }));

export type MemoryState = { mem: Memory | null; failed: Fault | null; set: (m: Memory) => void; reload: () => void };

/** The memory of the chat on screen. Read when the chat opens, when the server is back and when a
 *  reply ended (what dropped out can have changed); every other change comes over the socket. */
export function useMemory(chatId: number | undefined, online: boolean, writing: boolean): MemoryState {
  const [state, setState] = useState<{ chatId: number; mem: Memory | null; failed: Fault | null } | null>(null);
  const reload = useCallback(() => {
    if (chatId === undefined) return;
    getMemory(chatId).then(
      (mem) => setState({ chatId, mem, failed: null }),
      (e) => setState((s) => ({ chatId, mem: s?.chatId === chatId ? s.mem : null, failed: fault(e) })),
    );
  }, [chatId]);
  useEffect(() => {
    if (online && !writing) reload();
  }, [reload, online, writing]);
  useEffect(() => {
    const on = (e: Event) => {
      const ev = (e as CustomEvent<Memory & { chat_id: number }>).detail;
      if (ev.chat_id === chatId) setState({ chatId, mem: ev, failed: null });
    };
    window.addEventListener(EVENT, on);
    return () => window.removeEventListener(EVENT, on);
  }, [chatId]);
  const set = useCallback((mem: Memory) => chatId !== undefined && setState({ chatId, mem, failed: null }), [chatId]);
  const here = state?.chatId === chatId ? state : null;
  return { mem: here?.mem ?? null, failed: here?.failed ?? null, set, reload };
}

export type Suggest = {
  open: boolean;
  running: boolean;
  items: string[];
  error: Fault | null;
  hint: string;
  setHint: (hint: string) => void;
  toggle: () => void;
  roll: () => void;
  stop: () => void;
  /** Closes the cards; resolves once a running request has let go of the model. */
  close: () => Promise<void>;
};

const NONE = { open: false, running: false, items: [] as string[], error: null as Fault | null, hint: "" };

/** Suggestions for your next message. They belong to one state of the story (`story`): once it moves
 *  on they are gone; closed and opened again before that, they are still there. */
export function useSuggest(chatId: number | undefined, story: string): Suggest {
  const [s, setS] = useState(NONE);
  const run = useRef(0);
  const asking = useRef<number | null>(null); // the chat a request is on its way for
  const stop = useCallback(async () => {
    const id = asking.current;
    if (id === null) return;
    asking.current = null;
    run.current++;
    setS((o) => ({ ...o, running: false }));
    await stopSuggestions(id).catch(() => {});
  }, []);
  useEffect(
    () => () => {
      void stop();
      setS(NONE);
    },
    [chatId, story, stop],
  );
  const ask = (hint: string) => {
    if (chatId === undefined || asking.current !== null) return;
    const mine = ++run.current;
    asking.current = chatId;
    setS((o) => ({ ...o, open: true, running: true, error: null }));
    fetchSuggestions(chatId, hint.trim()).then(
      ({ suggestions }) => {
        if (mine !== run.current) return;
        asking.current = null;
        const items = suggestions.map((x) => x.trim()).filter(Boolean);
        setS((o) => ({ ...o, running: false, items, error: items.length > 0 ? null : fault(new ApiError("suggest_failed")) }));
      },
      (e) => {
        if (mine !== run.current) return;
        asking.current = null;
        setS((o) => ({ ...o, running: false, error: fault(e) }));
      },
    );
  };
  const close = useCallback(async () => {
    setS((o) => ({ ...o, open: false, error: null }));
    await stop();
  }, [stop]);
  return {
    ...s,
    setHint: (hint) => setS((o) => ({ ...o, hint })),
    toggle: () => {
      if (s.open) void close();
      else if (s.items.length > 0) setS((o) => ({ ...o, open: true }));
      else ask(s.hint);
    },
    roll: () => ask(s.hint),
    stop: () => void stop(),
    close,
  };
}

/** Text put into the message field from a card: behind what you wrote yourself, and in place of a
 *  card taken before it (`last`, if it still stands there unchanged). */
export function placeSuggestion(text: string, card: string, last: string): { text: string; placed: string } {
  const own = (last && text.endsWith(last) ? text.slice(0, -last.length) : text).trimEnd();
  const placed = own ? `\n${card}` : card;
  return { text: own + placed, placed };
}
