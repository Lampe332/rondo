// "Weltwissen" in a chat: which entries the last reply was written with and why, and which books may
// add to this chat.

import { useState } from "react";
import { errorText, postJson } from "../api";
import { t } from "../i18n";
import { Icon } from "../ui";
import { useLore, type ChatLore } from "./api";
import "./lore.css";

type Props = {
  chatId: number;
  character: { id: number; name: string };
  /** A reply is being written; when it is done, the entries it used are read. */
  busy: boolean;
  /** Several figures write here: then the texts speak of the group. */
  group: boolean;
};

export function LorePanel({ chatId, character, busy, group }: Props) {
  const path = `/chats/${chatId}/lore`;
  const { data, error, reload, set } = useLore<ChatLore>(path, busy);
  const [failed, setFailed] = useState("");

  /** Shown at once; the server's answer (or the state from before) follows. */
  const change = async (next: ChatLore, body: { card_on?: boolean; books?: Record<number, boolean> }) => {
    const before = data;
    set(next);
    setFailed("");
    try {
      set(await postJson<ChatLore>(path, body, "PUT"));
    } catch (e) {
      if (before) set(before);
      setFailed(t("lore.saveFailed", { error: errorText(e) }));
    }
  };

  const why = (w: ChatLore["books"][number]["why"]) =>
    w === "global" ? t("lore.chat.why.global") : w === "character" ? t("lore.chat.why.character", { name: character.name }) : w === "chat" ? t("lore.chat.why.chat") : "";
  const none = data && data.books.length === 0 && data.card.entries === 0;

  return (
    <div className="cv-tab lb-panel">
        {!data ? (
          error ? (
            <div className="lb-panel-empty">
              <p className="bad" role="alert">
                {t("lore.chat.loadFailed", { error })}
              </p>
              <button type="button" className="btn sm" onClick={() => void reload()}>
                {t("lore.retry")}
              </button>
            </div>
          ) : (
            <div className="lb-panel-empty" aria-busy="true">
              <span className="bar-ph short" />
              <span className="bar-ph" />
              <span className="bar-ph" />
            </div>
          )
        ) : none ? (
          <div className="lb-panel-empty">
            <p>{t("lore.chat.empty", { name: group ? t("group.noun") : character.name })}</p>
            <a className="btn solid" href="#/lore">
              <Icon name="book" small />
              {t("lore.chat.create")}
            </a>
          </div>
        ) : (
          <>
            <section className="cv-sec" aria-label={t("lore.chat.last")}>
              <h3>{t("lore.chat.last")}</h3>
              {!data.last?.length ? (
                <p className="help">{t(data.last ? "lore.chat.last.none" : "lore.chat.last.unknown")}</p>
              ) : (
                <ul className="lb-used">
                  {data.last.map((l, i) => (
                    <li key={i}>
                      <b>{l.title || l.by || t("lore.entry.untitled")}</b>
                      <span>
                        {l.by.trim() ? t("lore.by", { word: l.by }) : t("lore.by.always")} · {l.book || t("lore.chat.card")}
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </section>
            <section className="cv-sec" aria-label={t("lore.chat.books")}>
              <h3>{t("lore.chat.books")}</h3>
              <div className="lb-switches">
                {data.card.entries > 0 && (
                  <label className="switch-row">
                    <span className="sw-text">
                      <b>{t("lore.chat.card")}</b>
                      <span>
                        {t("lore.entries", { n: data.card.entries })} · {t("lore.chat.why.character", { name: character.name })}
                      </span>
                    </span>
                    <input type="checkbox" role="switch" className="switch" checked={data.card.on} data-log-label="Buch der Karte" onChange={(e) => void change({ ...data, card: { ...data.card, on: e.target.checked } }, { card_on: e.target.checked })} />
                  </label>
                )}
                {data.books.map((b) => (
                  <label className="switch-row" key={b.id}>
                    <span className="sw-text">
                      <b>{b.name}</b>
                      <span>{[t("lore.entries", { n: b.entries }), why(b.why)].filter(Boolean).join(" · ")}</span>
                    </span>
                    <input
                      type="checkbox"
                      role="switch"
                      className="switch"
                      checked={b.on}
                      data-log-label="Lorebook im Chat"
                      onChange={(e) => void change({ ...data, books: data.books.map((x) => (x.id === b.id ? { ...x, on: e.target.checked } : x)) }, { books: { [b.id]: e.target.checked } })}
                    />
                  </label>
                ))}
              </div>
              {(failed || error) && (
                <p className="bad" role="alert">
                  {failed || t("lore.chat.loadFailed", { error })}
                </p>
              )}
            </section>
            <div className="btn-row">
              <a className="btn sm" href="#/lore">
                <Icon name="book" small />
                {t("lore.chat.manage")}
              </a>
              {data.card.entries > 0 && (
                <a className="btn sm ghost" href={`#/lore/card/${character.id}`}>
                  {t("lore.chat.card.view")}
                </a>
              )}
            </div>
          </>
        )}
    </div>
  );
}
