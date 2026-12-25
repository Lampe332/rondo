// Several figures in one picture: overlapping portraits in a row, or the space of a single portrait
// shared by the group.

import { Portrait } from "../ui";
import type { Face } from "./data";
import "./group.css";

/** Overlapping portraits, the rest as a number. */
export function Stack({ faces, max = 4 }: { faces: Face[]; max?: number }) {
  const shown = faces.length > max ? faces.slice(0, max - 1) : faces;
  return (
    <span className="gr-stack" aria-hidden="true">
      {shown.map((f) => (
        <Portrait key={f.id} who={f} className="av" />
      ))}
      {faces.length > shown.length && <span className="av gr-rest num">+{faces.length - shown.length}</span>}
    </span>
  );
}

/** A recent chat's picture: its figure, or for a group the figures inside the same space. A small
 *  picture (`av`) shows two overlapping, a large one up to three side by side. */
export function RecentFace({ who, className }: { who: Face & { group?: Face[] }; className: string }) {
  if (!who.group || who.group.length < 2) return <Portrait who={who} className={className} />;
  const large = className.includes("pic");
  return (
    <span className={`${className} ${large ? "gr-share" : "gr-pair"}`} aria-hidden="true">
      {who.group.slice(0, large ? 3 : 2).map((f) => (
        <Portrait key={f.id} who={f} className="gr-one" />
      ))}
    </span>
  );
}
