// The row of actions under a message. In sight is what is used often: on the chat's last reply
// "Neu generieren" and "Weiter schreiben", then copy, edit and reading aloud (handed in as
// `children`). The rest (keep as a fact, branch off, rewind) is behind "Mehr", so the row fits a phone.
//
// Adding an action: one more item of the menu, or an `.icon-btn` with an `aria-label` and a `title`
// if it is needed all the time. `disabled: locked` for anything that must wait while the model writes.

import { useRef, type ReactNode } from "react";
import type { Msg } from "../api";
import { t } from "../i18n";
import { selectedIn, shorten } from "../memory/Tray";
import { Icon } from "../ui";
import { MoreMenu, type MenuItem } from "./Menu";

/** What can be done with a message. One stable object, so a message re-renders only when it changes. */
export type Actions = {
  copy: (m: Msg) => void;
  edit: (m: Msg) => void;
  editText: (id: number, text: string) => void;
  saveEdit: () => void;
  cancelEdit: () => void;
  rewind: (m: Msg) => void;
  fork: (id: number) => void;
  /** Another variant of the chat's last reply. */
  regen: (m: Msg) => void;
  /** More text at the end of the chat's last reply. */
  more: (m: Msg) => void;
  /** Opens "Merken" with this text: a fact the character keeps. */
  remember: (text: string) => void;
};

/** Whether this message can be written again or on: not this one (only the chat's last reply to a
 *  message of yours), yes, or not right now (the model writes somewhere, or cannot be reached). */
export type Write = "no" | "ready" | "wait";

type Props = {
  m: Msg;
  /** The model writes in this chat: the story must not change under it. */
  locked: boolean;
  /** The greeting stays: a chat without it would not be this card's chat. */
  canRewind: boolean;
  copied: boolean;
  write: Write;
  act: Actions;
  /** Further actions in sight, drawn before "Mehr". */
  children?: ReactNode;
};

export function MessageActions({ m, locked, canRewind, copied, write, act, children }: Props) {
  // Opening the menu can drop the selection, so it is read when the finger goes down.
  const picked = useRef("");
  const rest: MenuItem[] = [
    { key: "remember", icon: "memory", label: t("memory.remember"), run: () => act.remember(picked.current || shorten(m.content)) },
    { key: "fork", icon: "fork", label: t("chat.act.fork"), disabled: locked, run: () => act.fork(m.id) },
  ];
  if (canRewind) rest.push({ key: "rewind", icon: "rewind", label: t("chat.act.rewind"), disabled: locked, run: () => act.rewind(m) });
  return (
    <div className="msg-actions">
      {write !== "no" && (
        <span className="cv-write">
          {/* `x7-regen`: on a tablet a swipe past the last variant clicks this (tablet/swipe.ts). */}
          <button
            className="icon-btn x7-regen"
            title={t("chat.act.regen.title")}
            aria-label={t("chat.act.regen")}
            disabled={locked || write === "wait"}
            onClick={() => act.regen(m)}
          >
            <Icon name="refresh" small />
          </button>
          <button
            className="icon-btn"
            title={t("chat.act.more.title")}
            aria-label={t("chat.act.more")}
            disabled={locked || write === "wait"}
            onClick={() => act.more(m)}
          >
            <Icon name="goon" small />
          </button>
        </span>
      )}
      <button className="icon-btn" title={copied ? t("chat.act.copied") : t("chat.act.copy")} aria-label={t("chat.act.copy")} onClick={() => act.copy(m)}>
        <Icon name={copied ? "check" : "copy"} small />
      </button>
      <button className="icon-btn" title={t("chat.act.edit")} aria-label={t("chat.edit.label")} disabled={locked} onClick={() => act.edit(m)}>
        <Icon name="pencil" small />
      </button>
      {children}
      <MoreMenu label={t("chat.more.message")} title={t("chat.more")} items={rest} onPress={(b) => (picked.current = selectedIn(b))} />
    </div>
  );
}
