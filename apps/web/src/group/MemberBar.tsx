// The members above the message box: tap one and they write next. Shows who writes and who waits.

import { useEffect, useRef } from "react";
import { t } from "../i18n";
import { hueStyle, Icon, Portrait } from "../ui";
import { nameList } from "./data";
import type { GroupChat } from "./useGroupChat";

export function MemberBar({ g, blocked, onManage }: { g: GroupChat; blocked: boolean; onManage: () => void }) {
  const row = useRef<HTMLDivElement>(null);
  const { writing } = g;
  // With many members the one writing scrolls into view inside the row (never the page).
  useEffect(() => {
    const box = row.current;
    const chip = writing === null ? null : box?.querySelector<HTMLElement>(`[data-seat="${writing}"]`);
    if (!box || !chip) return;
    const a = box.getBoundingClientRect();
    const b = chip.getBoundingClientRect();
    if (b.left < a.left || b.right > a.right) box.scrollBy({ left: b.left - a.left - 24 });
  }, [writing]);

  // Out of use they keep the focus: whoever tapped with the keyboard stays where they were.
  const still = blocked || writing !== null;
  const name = (id: number) => g.cast.get(id)?.name ?? "";
  const status =
    writing !== null
      ? g.waiting.length > 0
        ? t("group.bar.next", { name: name(writing), next: nameList(g.waiting.map(name)) })
        : t("group.bar.writes", { name: name(writing) })
      : g.members.every((m) => m.muted)
        ? t("group.bar.allMuted")
        : g.group.mode === "manual"
          ? t("group.bar.manual")
          : g.group.mode === "order"
            ? t("group.bar.order")
            : t("group.bar.auto");
  return (
    <div className="gr-bar" role="group" aria-label={t("group.members")}>
      <div className="gr-bar-row">
        <div className="gr-chips" ref={row}>
          {g.members.map((m) => {
            const writes = writing === m.id;
            const place = g.waiting.indexOf(m.id);
            return (
              <span key={m.id} data-seat={m.id} className={`gr-chip${writes ? " writes" : ""}${place >= 0 ? " waits" : ""}${m.muted ? " quiet" : ""}`} style={hueStyle(m.name)}>
                <button
                  type="button"
                  className="gr-say"
                  aria-disabled={still || undefined}
                  onClick={() => !still && g.tap(m.id)}
                  aria-label={writes ? t("group.bar.writes", { name: m.name }) : place >= 0 ? t("group.bar.waits", { name: m.name, n: place + 1 }) : t("group.say", { name: m.name })}
                  title={still ? undefined : t("group.say", { name: m.name })}
                  data-log-label="Figur spricht jetzt"
                >
                  <Portrait who={m} className="av" />
                  <span className="gr-chip-name">{m.name}</span>
                  {writes && (
                    <span className="gr-dots" aria-hidden="true">
                      <i />
                      <i />
                      <i />
                    </span>
                  )}
                  {place >= 0 && (
                    <span className="gr-place num" aria-hidden="true">
                      {place + 1}
                    </span>
                  )}
                </button>
                <button type="button" className="gr-mute" aria-pressed={m.muted} aria-disabled={g.saving || undefined} onClick={() => !g.saving && g.mute(m.id)} aria-label={t("group.mute", { name: m.name })} title={m.muted ? t("group.mute.off") : t("group.mute.on")}>
                  <Icon name={m.muted ? "mute" : "voice"} small />
                </button>
              </span>
            );
          })}
        </div>
        <p className={g.error ? "gr-status bad" : "gr-status"} role={g.error ? "alert" : "status"} title={g.error ? undefined : status}>
          {g.error || status}
        </p>
        <button type="button" className="icon-btn gr-manage" onClick={onManage} aria-label={t("group.manage")} title={t("group.manage")}>
          <Icon name="sliders" small />
        </button>
      </div>
    </div>
  );
}
