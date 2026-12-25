// "#/groups": every group chat with its figures, who spoke last and what they said.

import { snippet, when, type Library } from "../api";
import { t } from "../i18n";
import { hueStyle, Icon } from "../ui";
import { faceOf, groupTitle, loadGroups, nameList, useKnownGroups, type GroupInfo } from "./data";
import { Stack } from "./Faces";
import "./group.css";

export function Groups({ library, onDelete }: { library: Library | null; onDelete: (chatId: number, label: string) => void }) {
  const { groups, error } = useKnownGroups();
  const characters = library?.characters ?? [];
  const few = library !== null && characters.length < 2;
  return (
    <div className="view">
      <div className="page narrow gr-page">
        <div className="title-row">
          <h1>{t("group.title")}</h1>
          {groups && groups.length > 0 && (
            <div className="actions">
              <a className="btn primary" href="#/groups/new">
                <Icon name="plus" small />
                {t("group.new")}
              </a>
            </div>
          )}
        </div>
        {error && (
          <div className="gr-error" role="alert">
            <p>{t("group.err.load", { error })}</p>
            <button type="button" className="btn sm" onClick={() => void loadGroups()}>
              <Icon name="refresh" small />
              {t("group.retry")}
            </button>
          </div>
        )}
        {!groups && !error && (
          <div className="gr-wait" aria-busy="true" aria-label={t("group.loading")}>
            <i />
            <i />
            <i />
          </div>
        )}
        {groups?.length === 0 && (
          <div className="empty gr-empty">
            {characters.length > 1 && <Stack faces={characters.slice(0, 4)} />}
            <p>{t("group.empty")}</p>
            <p className="muted">{few ? t("group.empty.few") : t("group.empty.how")}</p>
            <a className="btn primary" href={few ? "#/chars" : "#/groups/new"}>
              <Icon name={few ? "users" : "plus"} small />
              {few ? t("group.empty.toChars") : t("group.new")}
            </a>
          </div>
        )}
        {groups && groups.length > 0 && (
          <ul className="gr-list" role="list">
            {groups.map((g) => (
              <Row key={g.chat_id} g={g} library={library} onDelete={onDelete} />
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}

function Row({ g, library, onDelete }: { g: GroupInfo; library: Library | null; onDelete: (chatId: number, label: string) => void }) {
  const title = groupTitle(g.title, g.members);
  const last = snippet(g.last);
  const speaker = g.last_character_id === null ? null : (g.members.find((m) => m.character_id === g.last_character_id)?.name ?? library?.characters.find((c) => c.id === g.last_character_id)?.name);
  return (
    <li className="gr-row">
      <a href={`#/chat/${g.chat_id}`} data-log-label="Gruppen-Chat öffnen">
        <Stack faces={g.members.map((m) => faceOf(m, library?.characters ?? []))} />
        <span className="gr-row-text">
          <b className="gr-row-title">{title}</b>
          {g.title.trim() && <span className="gr-row-names">{nameList(g.members.map((m) => m.name))}</span>}
          <span className="gr-row-last">
            {last ? (
              <>
                <b style={speaker ? hueStyle(speaker) : undefined}>{speaker ?? t("group.you")}: </b>
                {last}
              </>
            ) : (
              t("group.noMessage")
            )}
          </span>
        </span>
        <span className="gr-row-meta num">
          <span>{when(g.updated_at)}</span>
          <span>{t("chat.messages", { n: g.messages })}</span>
        </span>
      </a>
      <button type="button" className="icon-btn" onClick={() => onDelete(g.chat_id, title)} aria-label={t("group.delete", { name: title })} title={t("group.delete.short")}>
        <Icon name="trash" small />
      </button>
    </li>
  );
}
