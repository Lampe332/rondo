// The large picture beside a group chat on a tablet: whoever speaks, and the others to tap.

import type { CharInfo } from "../api";
import { t } from "../i18n";
import { hueStyle, Icon, Portrait } from "../ui";
import type { GroupChat } from "./useGroupChat";

export function GroupFigure({ g, characters, blocked, onClose }: { g: GroupChat; characters: readonly CharInfo[]; blocked: boolean; onClose: () => void }) {
  const about = characters.find((c) => c.id === g.speaker.id)?.tagline;
  return (
    <aside className="tb-figure gr-figure" aria-label={t("group.speaker", { name: g.speaker.name })} style={hueStyle(g.speaker.name)}>
      <div className="tb-figure-pic">
        <Portrait key={g.speaker.id} who={g.speaker} className="tb-figure-img" full />
        <button type="button" className="icon-btn tb-figure-close" onClick={onClose} aria-label={t("group.speaker.close")} title={t("group.speaker.close")}>
          <Icon name="close" small />
        </button>
      </div>
      <div className="tb-figure-text">
        <p className="tb-figure-name">{g.speaker.name}</p>
        {about && <p className="tb-figure-about">{about}</p>}
      </div>
      <div className="gr-others">
        {g.members.map((m) => (
          <button key={m.id} type="button" disabled={blocked || g.writing !== null} aria-current={m.id === g.speaker.id ? "true" : undefined} onClick={() => g.tap(m.id)} aria-label={t("group.say", { name: m.name })} title={t("group.say", { name: m.name })}>
            <Portrait who={m} className="av" />
          </button>
        ))}
      </div>
    </aside>
  );
}
