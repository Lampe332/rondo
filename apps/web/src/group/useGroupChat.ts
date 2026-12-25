// What an open chat needs when it is a group: its members with their faces, who writes, who waits,
// and the calls that change it. Null for a chat with one figure, which then looks as it always did.

import { useState } from "react";
import type { CharInfo, ChatInfo, Group, Msg } from "../api";
import { authorId, faceOf, groupError, groupTitle, saveGroup, speak, useKnownGroups, waitingFor, type Face } from "./data";

const lastBy = (messages: readonly Msg[], role: Msg["role"]) => messages.slice().reverse().find((m) => m.role === role);

type Open = { chatId: number; chat: ChatInfo; character: CharInfo; messages: Msg[]; generating: number | null; group?: Group | null };

export type GroupChat = {
  chatId: number;
  group: Group;
  title: string;
  /** Every member, plus those who left but wrote something here. */
  cast: Map<number, Face>;
  members: (Face & { muted: boolean })[];
  /** The one writing now; null while nobody does. */
  writing: number | null;
  /** The one writing, else the last who wrote, else the first member. */
  speaker: Face;
  waiting: number[];
  error: string;
  saving: boolean;
  /** Lets a member write next. */
  tap: (id: number) => void;
  mute: (id: number) => void;
  save: (next: Group) => void;
  /** From here on the user decides who writes, so nobody is shown as waiting for this message. */
  byHand: () => void;
};

export function useGroupChat(chat: Open | null, characters: readonly CharInfo[]): GroupChat | null {
  const known = useKnownGroups().groups;
  // A change made here counts until the server sends the group again.
  const [edited, setEdited] = useState<{ base: Group; now: Group } | null>(null);
  const [failed, setFailed] = useState<{ chatId: number; text: string } | null>(null);
  const [saving, setSaving] = useState(false);
  const [solo, setSolo] = useState<number | null>(null);
  const base = chat?.group;
  if (!chat || !base) return null;

  const { chatId, messages, generating, character } = chat;
  const group = edited?.base === base ? edited.now : base;
  const members = group.members.map((m) => ({ ...faceOf(m, characters), muted: m.muted }));
  const cast = new Map<number, Face>(members.map((m) => [m.id, m]));
  for (const m of messages) {
    const id = authorId(m, character.id);
    if (m.role === "assistant" && !cast.has(id)) cast.set(id, id === character.id ? character : faceOf({ character_id: id, name: "?" }, characters));
  }
  const now = generating === null ? undefined : messages.find((m) => m.id === generating);
  const writing = now ? authorId(now, character.id) : null;
  const lastReply = lastBy(messages, "assistant");
  const speaker = cast.get(writing ?? (lastReply ? authorId(lastReply, character.id) : members[0]?.id)) ?? character;
  const question = lastBy(messages, "user")?.id ?? 0;

  const fail = (e: unknown) => setFailed({ chatId, text: groupError(e) });
  const save = (next: Group) => {
    setEdited({ base, now: next });
    setFailed(null);
    setSaving(true);
    saveGroup(chatId, next)
      .catch((e) => {
        setEdited({ base, now: group });
        fail(e);
      })
      .finally(() => setSaving(false));
  };
  const byHand = () => setSolo(question);
  return {
    chatId,
    group,
    title: groupTitle(known?.find((g) => g.chat_id === chatId)?.title ?? chat.chat.title ?? "", group.members),
    cast,
    members,
    writing,
    speaker,
    waiting: solo === question ? [] : waitingFor(group, messages, generating, character.id).filter((id) => id !== writing),
    error: failed?.chatId === chatId ? failed.text : "",
    saving,
    tap: (id) => {
      byHand();
      setFailed(null);
      speak(chatId, id).catch(fail);
    },
    mute: (id) => save({ ...group, members: group.members.map((m) => (m.character_id === id ? { ...m, muted: !m.muted } : m)) }),
    save,
    byHand,
  };
}
