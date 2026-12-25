// Group chats: one chat with two to eight figures. The server keeps who is in and whose turn it is;
// here is the list of all groups (one store for the page, the sidebar and the start screen), the calls
// that change a group, and the small sums the chat needs (who said this, who still waits).

import { useEffect, useSyncExternalStore } from "react";
import { api, postJson, errorText, type CharInfo, type Group, type GroupMember, type Library, type Msg, type Recent } from "../api";
import { t } from "../i18n";

export const GROUP_MIN = 2;
export const GROUP_MAX = 8;
/** Longest name of a chat the server takes. */
export const TITLE_MAX = 80;

/** What a portrait needs to know about a figure. */
export type Face = Pick<CharInfo, "id" | "name" | "has_avatar" | "avatar_rev" | "avatar_pos">;

/** A group as `GET /groups` lists it. */
export type GroupInfo = {
  chat_id: number;
  title: string;
  updated_at: number;
  messages: number;
  last: string;
  last_character_id: number | null;
  members: GroupMember[];
};

type Store = { groups: GroupInfo[] | null; error: string };

let store: Store = { groups: null, error: "" };
let asked = 0;
const watchers = new Set<() => void>();
const put = (next: Store) => {
  store = next;
  watchers.forEach((w) => w());
};

export async function loadGroups(): Promise<void> {
  const mine = ++asked;
  try {
    const { groups } = await api<{ groups: GroupInfo[] }>("/groups");
    if (mine === asked) put({ groups, error: "" });
  } catch (e) {
    if (mine === asked) put({ groups: store.groups, error: errorText(e) });
  }
}

const watch = (w: () => void) => {
  watchers.add(w);
  return () => void watchers.delete(w);
};

/** All groups, newest first as the server sorts them; asked again whenever `rev` changes. */
export function useGroups(rev?: unknown): Store {
  useEffect(() => {
    if (rev !== null) void loadGroups();
  }, [rev]);
  return useSyncExternalStore(watch, () => store);
}

/** The groups the store already has, without asking for them. */
export const useKnownGroups = (): Store => useSyncExternalStore(watch, () => store);

/** "Mia, Ruben und Ada" in the app's language. */
export function nameList(names: string[]): string {
  try {
    return new Intl.ListFormat(document.documentElement.lang || "de", { type: "conjunction" }).format(names);
  } catch {
    return names.join(", ");
  }
}

export const groupTitle = (title: string, members: { name: string }[]): string => title.trim() || nameList(members.map((m) => m.name));

/** A member's face: the library's figure, or its first letter once the figure is gone. */
export function faceOf(member: { character_id: number; name: string }, characters: readonly CharInfo[]): Face {
  return characters.find((c) => c.id === member.character_id) ?? { id: member.character_id, name: member.name, has_avatar: false, avatar_rev: 0, avatar_pos: [50, 50] };
}

/** The library with its recent group chats under the group's name and faces instead of the first
 *  member's, so every list of recent chats shows them right. */
export function withGroups(library: Library | null, groups: GroupInfo[] | null): Library | null {
  if (!library || !groups || groups.length === 0) return library;
  const byChat = new Map(groups.map((g) => [g.chat_id, g]));
  if (!library.recent.some((r) => byChat.has(r.chat.id))) return library;
  return {
    ...library,
    recent: library.recent.map((r) => {
      const g = byChat.get(r.chat.id);
      if (!g) return r;
      const names = nameList(g.members.map((m) => m.name));
      return { ...r, name: g.title.trim() || names, chat: { ...r.chat, title: g.title.trim() ? names : "" }, group: g.members.map((m) => faceOf(m, library.characters)) };
    }),
  };
}

/** Lists that show each figure once: a group counts as its own entry. */
export const recentKey = (r: Recent): string => (r.group ? `g${r.chat.id}` : `c${r.chat.character_id}`);

/** Group errors in the user's words (the server's code for a wrong size has no general text). */
export function groupError(e: unknown): string {
  const text = errorText(e);
  return /group_size/.test(text) || (e instanceof Error && /group_size/.test(e.message)) ? t("group.err.size") : text;
}

export async function createGroup(ids: number[], title: string, mode: Group["mode"], greeting: "first" | "none"): Promise<number> {
  const name = title.trim();
  const { chat_id } = await postJson<{ chat_id: number }>("/groups", { character_ids: ids, ...(name ? { title: name } : {}), mode, greeting });
  void loadGroups();
  return chat_id;
}

export async function saveGroup(chatId: number, group: Group): Promise<void> {
  await postJson(`/chats/${chatId}/group`, { mode: group.mode, members: group.members.map((m, position) => ({ ...m, position })) }, "PUT");
  void loadGroups();
}

export const speak = (chatId: number, characterId: number) => postJson(`/chats/${chatId}/speak`, { character_id: characterId });

/** Who wrote a reply; without a mark it was the chat's first figure. */
export const authorId = (m: Msg, mainId: number): number => m.character_id ?? mainId;

const wordAt = (text: string, name: string): number => {
  const esc = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return text.search(new RegExp(`(?<![\\p{L}\\p{N}])${esc}(?![\\p{L}\\p{N}])`, "iu"));
};

/** Who writes after the one writing now, in order. The server does not send its queue, so this follows
 *  its rules: in turn, or the up to three figures your message names. */
export function waitingFor(group: Group, messages: Msg[], generating: number | null, mainId: number): number[] {
  if (generating === null || group.mode === "manual") return [];
  let asked = messages.length - 1;
  while (asked >= 0 && messages[asked].role !== "user") asked--;
  if (asked < 0) return [];
  const done = new Set(messages.slice(asked + 1).map((m) => authorId(m, mainId)));
  const awake = group.members.filter((m) => !m.muted);
  const turn =
    group.mode === "order"
      ? awake
      : awake
          .map((m) => {
            const at = [m.name, m.name.trim().split(/\s+/)[0]].map((n) => wordAt(messages[asked].content, n)).filter((n) => n >= 0);
            return { m, at: at.length > 0 ? Math.min(...at) : -1 };
          })
          .filter((x) => x.at >= 0)
          .sort((a, b) => a.at - b.at)
          .slice(0, 3)
          .map((x) => x.m);
  return turn.map((m) => m.character_id).filter((id) => !done.has(id));
}
