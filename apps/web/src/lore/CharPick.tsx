// The figures a lorebook belongs to: their pictures and names as toggles, with a filter once there
// are many. The book's own section and the question after an import share it.

import { useState } from "react";
import type { CharInfo } from "../api";
import { t } from "../i18n";
import { Icon, Portrait } from "../ui";

/** From so many characters on, the picker has a filter. */
const MANY = 12;

export function CharPick({ characters, chosen, onChange }: { characters: CharInfo[]; chosen: number[]; onChange: (ids: number[]) => void }) {
  const [find, setFind] = useState("");
  const q = find.trim().toLocaleLowerCase();
  const found = q ? characters.filter((c) => c.name.toLocaleLowerCase().includes(q)) : characters;
  const toggle = (id: number) => onChange(chosen.includes(id) ? chosen.filter((x) => x !== id) : [...chosen, id]);
  return (
    <>
      {characters.length > MANY && (
        <div className="lb-filter">
          <Icon name="search" small />
          <input className="input" type="search" value={find} placeholder={t("lore.where.filter")} aria-label={t("lore.where.filter")} onChange={(e) => setFind(e.target.value)} onKeyDown={(e) => e.key === "Enter" && e.preventDefault()} />
        </div>
      )}
      {characters.length === 0 ? (
        <p className="help">{t("lore.where.noChars")}</p>
      ) : found.length === 0 ? (
        <p className="help">{t("lore.where.noneFound")}</p>
      ) : (
        <div className="lb-pick" role="group" aria-label={t("lore.where.pick")}>
          {found.map((c) => {
            const on = chosen.includes(c.id);
            return (
              <button key={c.id} type="button" className="lb-char" aria-pressed={on} data-log-label="Figur zuordnen" onClick={() => toggle(c.id)}>
                <Portrait who={c} className="av" />
                <span>{c.name}</span>
                {on && <Icon name="check" small />}
              </button>
            );
          })}
        </div>
      )}
    </>
  );
}
