// "#/groups/new": pick the figures, put them in order, say who answers, start.

import { useState } from "react";
import type { Group, Library } from "../api";
import { t } from "../i18n";
import { Icon } from "../ui";
import { createGroup, GROUP_MAX, GROUP_MIN, groupError, nameList, TITLE_MAX } from "./data";
import { ModeChoice, moved, Picker, SeatList } from "./Members";
import "./group.css";

export function NewGroup({ library, ids }: { library: Library | null; ids: number[] }) {
  const [picked, setPicked] = useState<number[]>(() => [...new Set(ids)].slice(0, GROUP_MAX));
  const [mode, setMode] = useState<Group["mode"]>("auto");
  const [title, setTitle] = useState("");
  const [greet, setGreet] = useState(true);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState("");
  if (!library) return <div className="view" aria-busy="true" />;

  // A figure deleted meanwhile falls out by itself.
  const seats = picked.flatMap((id) => library.characters.find((c) => c.id === id) ?? []);
  const members = seats.map((s) => s.id);
  const missing = GROUP_MIN - members.length;
  const start = async () => {
    setStarting(true);
    setError("");
    try {
      location.hash = `#/chat/${await createGroup(members, title, mode, greet ? "first" : "none")}`;
    } catch (e) {
      setError(groupError(e));
      setStarting(false);
    }
  };
  return (
    <div className="view">
      <form
        className="page gr-page gr-new"
        onSubmit={(e) => {
          e.preventDefault();
          if (missing <= 0 && !starting) void start();
        }}
      >
        <div className="title-row">
          <a className="icon-btn" href="#/groups" aria-label={t("group.back")} title={t("group.back")}>
            <Icon name="back" />
          </a>
          <h1>{t("group.new")}</h1>
        </div>
        <div className="gr-cols">
          <section aria-labelledby="gr-who">
            <h2 className="sec" id="gr-who">
              {t("group.pick")}
            </h2>
            <p className="muted gr-lead">{t("group.pick.how")}</p>
            {library.characters.length < GROUP_MIN ? (
              <p className="muted gr-none">{t("group.empty.few")}</p>
            ) : (
              <Picker characters={library.characters} picked={members} full={members.length >= GROUP_MAX} onToggle={(id) => setPicked(members.includes(id) ? members.filter((x) => x !== id) : [...members, id])} />
            )}
          </section>
          <section className="gr-side" aria-labelledby="gr-in">
            <h2 className="sec" id="gr-in">
              {t("group.inGroup")} <span className="num muted">{t("group.count", { n: members.length, max: GROUP_MAX })}</span>
            </h2>
            {seats.length === 0 ? (
              <p className="muted gr-none">{t("group.inGroup.none")}</p>
            ) : (
              <SeatList seats={seats} onMove={(a, b) => setPicked(moved(members, a, b))} onRemove={(id) => setPicked(members.filter((x) => x !== id))} />
            )}
            <ModeChoice mode={mode} onMode={setMode} />
            <label className="field">
              <span className="field-label">{t("group.name")}</span>
              <input className="input" value={title} maxLength={TITLE_MAX} onChange={(e) => setTitle(e.target.value)} placeholder={seats.length > 0 ? nameList(seats.map((s) => s.name)) : t("group.name.hint")} />
            </label>
            <label className="gr-check">
              <input type="checkbox" checked={greet} onChange={(e) => setGreet(e.target.checked)} />
              <span>
                <b>{t("group.greet")}</b>
                <span>{seats[0] ? t("group.greet.note", { name: seats[0].name }) : t("group.greet.noteNone")}</span>
              </span>
            </label>
          </section>
        </div>
        <div className="savebar gr-foot">
          <span className="muted" role={error ? "alert" : "status"}>
            {error || (missing > 0 ? t("group.missing", { n: missing }) : t("group.ready", { n: members.length }))}
          </span>
          <button className="btn primary" disabled={missing > 0 || starting} aria-busy={starting}>
            {starting ? t("group.starting") : t("group.start")}
            <Icon name="next" small />
          </button>
        </div>
      </form>
    </div>
  );
}
