// The pieces "Neuer Gruppen-Chat" and "Mitglieder" share: finding figures, the order of the members,
// and who answers.

import { useDeferredValue, useState } from "react";
import type { CharInfo, Group } from "../api";
import { t, texts } from "../i18n";
import { hueStyle, Icon, Portrait } from "../ui";
import type { Face } from "./data";

/** Every figure as a button that puts it into the group or takes it out again. */
export function Picker({ characters, picked, full, onToggle }: { characters: CharInfo[]; picked: number[]; full: boolean; onToggle: (id: number) => void }) {
  const [q, setQ] = useState("");
  const words = useDeferredValue(q).trim().toLowerCase().split(/\s+/).filter(Boolean);
  const found = characters.filter((c) => {
    const hay = `${c.name} ${c.tagline ?? ""} ${c.own_tags.join(" ")} ${c.tags.join(" ")}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  });
  return (
    <div className="gr-picker">
      <label className="search">
        <Icon name="search" small />
        <input className="input" type="search" value={q} onChange={(e) => setQ(e.target.value)} placeholder={t("group.pick.search")} aria-label={t("group.pick.search")} />
      </label>
      {found.length === 0 ? (
        <p className="muted gr-none">{t("group.pick.none")}</p>
      ) : (
        <ul className="gr-grid" role="list">
          {found.map((c) => {
            const at = picked.indexOf(c.id);
            return (
              <li key={c.id}>
                <button type="button" className="gr-pick" aria-pressed={at >= 0} disabled={full && at < 0} title={full && at < 0 ? t("group.pick.full") : undefined} onClick={() => onToggle(c.id)} style={hueStyle(c.name)}>
                  <Portrait who={c} className="av" />
                  <span className="gr-pick-text">
                    <b>{c.name}</b>
                    {c.tagline && <span>{c.tagline}</span>}
                  </span>
                  <span className="gr-tick" aria-hidden="true">
                    {at >= 0 ? <Icon name="check" small /> : <Icon name="plus" small />}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

export type Seat = Face & { muted?: boolean };

/** The members in the order they answer, with everything one can do to each. */
export function SeatList({ seats, busy = false, min = 0, onMove, onRemove, onMute }: { seats: Seat[]; busy?: boolean; min?: number; onMove: (from: number, to: number) => void; onRemove: (id: number) => void; onMute?: (id: number) => void }) {
  return (
    <ol className="gr-seats" role="list">
      {seats.map((s, i) => (
        <li key={s.id} className={s.muted ? "muted-seat" : undefined}>
          <span className="gr-no num" aria-hidden="true">
            {i + 1}
          </span>
          <Portrait who={s} className="av" />
          <span className="gr-seat-name">
            <b>{s.name}</b>
            {s.muted && <span>{t("group.muted")}</span>}
          </span>
          <span className="gr-seat-tools">
            <button type="button" className="icon-btn gr-up" disabled={busy || i === 0} onClick={() => onMove(i, i - 1)} aria-label={t("group.up", { name: s.name })} title={t("group.up.short")}>
              <Icon name="chevron" small />
            </button>
            <button type="button" className="icon-btn" disabled={busy || i === seats.length - 1} onClick={() => onMove(i, i + 1)} aria-label={t("group.down", { name: s.name })} title={t("group.down.short")}>
              <Icon name="chevron" small />
            </button>
            {onMute && (
              <button type="button" className="icon-btn" disabled={busy} aria-pressed={!!s.muted} onClick={() => onMute(s.id)} aria-label={t("group.mute", { name: s.name })} title={s.muted ? t("group.mute.off") : t("group.mute.on")}>
                <Icon name={s.muted ? "mute" : "voice"} small />
              </button>
            )}
            <button type="button" className="icon-btn" disabled={busy || seats.length <= min} onClick={() => onRemove(s.id)} aria-label={t("group.remove", { name: s.name })} title={seats.length <= min ? t("group.err.size") : t("group.remove.short")}>
              <Icon name="close" small />
            </button>
          </span>
        </li>
      ))}
    </ol>
  );
}

const MODES = [
  texts({ id: "auto" }, { name: "group.mode.auto", note: "group.mode.auto.note" }),
  texts({ id: "order" }, { name: "group.mode.order", note: "group.mode.order.note" }),
  texts({ id: "manual" }, { name: "group.mode.manual", note: "group.mode.manual.note" }),
] as { id: Group["mode"]; name: string; note: string }[];

/** Who answers a message. */
export function ModeChoice({ mode, disabled = false, onMode }: { mode: Group["mode"]; disabled?: boolean; onMode: (mode: Group["mode"]) => void }) {
  return (
    <fieldset className="gr-modes" disabled={disabled}>
      <legend>{t("group.mode")}</legend>
      {MODES.map((x) => (
        <label key={x.id}>
          <input type="radio" name="gr-mode" checked={mode === x.id} onChange={() => onMode(x.id)} />
          <span>
            <b>{x.name}</b>
            <span>{x.note}</span>
          </span>
        </label>
      ))}
    </fieldset>
  );
}

export function moved<T>(list: T[], from: number, to: number): T[] {
  const next = [...list];
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}
