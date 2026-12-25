// "Mitglieder" of an open group: its name, who is in, their order, who stays quiet, who answers.
// Every change is saved at once.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { CharInfo } from "../api";
import { t } from "../i18n";
import { Icon } from "../ui";
import { GROUP_MAX, GROUP_MIN, TITLE_MAX } from "./data";
import { ModeChoice, moved, Picker, SeatList } from "./Members";
import type { GroupChat } from "./useGroupChat";

export function Manage({ g, title, characters, onRename, onClose }: { g: GroupChat; title: string; characters: CharInfo[]; onRename?: (title: string) => void; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [name, setName] = useState(title);
  const [adding, setAdding] = useState(false);
  // Closed while it is still in the page: only then the browser hands the focus back.
  useLayoutEffect(() => {
    const d = dialog.current;
    d?.showModal();
    return () => d?.close();
  }, []);
  const wasAdding = useRef(false);
  useEffect(() => {
    if (adding === wasAdding.current) return;
    wasAdding.current = adding;
    const d = dialog.current;
    const to = adding ? (window.matchMedia("(pointer: coarse)").matches ? null : d?.querySelector<HTMLElement>(".gr-picker input")) : d?.querySelector<HTMLElement>(".gr-add:not(:disabled)");
    (to ?? d?.querySelector<HTMLElement>("header button"))?.focus();
  }, [adding]);
  const { group } = g;
  const ids = group.members.map((m) => m.character_id);
  const full = ids.length >= GROUP_MAX;
  const sent = useRef(title.trim());
  const rename = () => {
    // Leaving the field and closing the window both come here: one change is sent once.
    if (name.trim() === sent.current) return;
    sent.current = name.trim();
    onRename?.(sent.current);
  };
  const toggle = (id: number) => {
    if (ids.includes(id)) {
      if (ids.length > GROUP_MIN) g.save({ ...group, members: group.members.filter((m) => m.character_id !== id) });
      return;
    }
    const c = characters.find((x) => x.id === id);
    if (c) g.save({ ...group, members: [...group.members, { character_id: id, name: c.name, muted: false }] });
  };
  return (
    <dialog
      ref={dialog}
      className="gr-dialog"
      aria-labelledby="gr-manage-title"
      onCancel={(e) => {
        e.preventDefault();
        // Escape leaves the search for figures first, then the window.
        if (adding) return setAdding(false);
        rename();
        onClose();
      }}
      // The browser may close it without asking (a second Escape in a row).
      onClose={() => {
        if (!dialog.current || dialog.current.open) return;
        rename();
        onClose();
      }}
      onClick={(e) => {
        if (e.target !== dialog.current) return;
        rename();
        onClose();
      }}
    >
      <div className="gr-dialog-in">
        <header>
          <h2 id="gr-manage-title">{adding ? t("group.add") : t("group.manage")}</h2>
          <button
            type="button"
            className="icon-btn"
            onClick={() => {
              rename();
              onClose();
            }}
            aria-label={t("group.close")}
            title={t("group.close")}
          >
            <Icon name="close" />
          </button>
        </header>
        {g.error && (
          <p className="gr-error" role="alert">
            {g.error}
          </p>
        )}
        <div className="gr-dialog-body">
          {adding ? (
            <Picker characters={characters} picked={ids} full={full} onToggle={toggle} />
          ) : (
            <>
              <SeatList
                seats={g.members}
                busy={g.saving}
                min={GROUP_MIN}
                onMove={(a, b) => g.save({ ...group, members: moved(group.members, a, b) })}
                onRemove={toggle}
                onMute={g.mute}
              />
              <button type="button" className="btn gr-add" disabled={full} onClick={() => setAdding(true)} title={full ? t("group.pick.full") : undefined}>
                <Icon name="plus" small />
                {t("group.add")}
              </button>
              <ModeChoice mode={group.mode} disabled={g.saving} onMode={(mode) => g.save({ ...group, mode })} />
              {onRename && (
                <label className="field">
                  <span className="field-label">{t("group.name")}</span>
                  <input className="input" value={name} maxLength={TITLE_MAX} onChange={(e) => setName(e.target.value)} onBlur={rename} onKeyDown={(e) => e.key === "Enter" && rename()} placeholder={t("group.name.hint")} />
                </label>
              )}
            </>
          )}
        </div>
        {adding && (
          <footer>
            <span className="muted num" role="status">
              {t("group.count", { n: ids.length, max: GROUP_MAX })}
            </span>
            <button type="button" className="btn primary" onClick={() => setAdding(false)}>
              {t("group.done")}
            </button>
          </footer>
        )}
      </div>
    </dialog>
  );
}
