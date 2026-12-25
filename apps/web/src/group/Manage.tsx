// "Mitglieder" of an open group: its name, who is in, their order, who stays quiet, who answers.
// Every change is saved at once.

import { useEffect, useRef, useState } from "react";
import type { CharInfo } from "../api";
import { t } from "../i18n";
import { Icon } from "../ui";
import { GROUP_MAX, GROUP_MIN } from "./data";
import { ModeChoice, moved, Picker, SeatList } from "./Members";
import type { GroupChat } from "./useGroupChat";

export function Manage({ g, title, characters, onRename, onClose }: { g: GroupChat; title: string; characters: CharInfo[]; onRename?: (title: string) => void; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [name, setName] = useState(title);
  const [adding, setAdding] = useState(false);
  useEffect(() => {
    const d = dialog.current;
    d?.showModal();
    return () => d?.close();
  }, []);
  const { group } = g;
  const ids = group.members.map((m) => m.character_id);
  const full = ids.length >= GROUP_MAX;
  const rename = () => {
    if (name.trim() !== title.trim()) onRename?.(name.trim());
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
                  <input className="input" value={name} maxLength={120} onChange={(e) => setName(e.target.value)} onBlur={rename} onKeyDown={(e) => e.key === "Enter" && rename()} placeholder={t("group.name.hint")} />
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
