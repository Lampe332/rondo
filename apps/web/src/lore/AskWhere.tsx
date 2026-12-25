// The question right after an import: a new book applies nowhere until somebody says where, and that
// is easily missed. The answer is saved at once, without the book's save button.

import { useRef, useState } from "react";
import { errorText, postJson, type CharInfo } from "../api";
import { t } from "../i18n";
import { logEvent } from "../log";
import { Icon } from "../ui";
import { tellLoreChanged, type Book } from "./api";
import { CharPick } from "./CharPick";

type Props = {
  book: Book;
  characters: CharInfo[];
  /** The server has the answer. */
  onSaved: (book: Book) => void;
  /** The question is over; `text` says what was set. */
  onDone: (text?: string) => void;
};

export function AskWhere({ book, characters, onSaved, onDone }: Props) {
  const [picking, setPicking] = useState(book.characters.length > 0);
  const [chosen, setChosen] = useState(book.characters);
  const [saving, setSaving] = useState(0);
  const [error, setError] = useState("");
  // One request after the other, so the last press is what the server keeps.
  const queue = useRef<Promise<unknown>>(Promise.resolve());

  const put = (patch: { global: boolean; characters?: number[] }) => {
    logEvent("info", "settings", "Lorebook zuordnen", { data: { book_id: book.id, global: patch.global, characters: patch.characters?.length ?? 0 } });
    setSaving((n) => n + 1);
    setError("");
    const job = queue.current.then(async () => {
      try {
        const saved = await postJson<Book>(`/lorebooks/${book.id}`, patch, "PUT");
        tellLoreChanged();
        onSaved(saved);
        return true;
      } catch (e) {
        setError(t("lore.saveFailed", { error: errorText(e) }));
        return false;
      } finally {
        setSaving((n) => n - 1);
      }
    });
    queue.current = job;
    return job;
  };

  return (
    <section className="lb-ask" aria-labelledby="lb-ask">
      <div className="lb-ask-head">
        <h3 id="lb-ask">{t("lore.ask.title")}</h3>
        <p>{picking ? t("lore.ask.pick") : t("lore.ask.text")}</p>
      </div>
      {picking ? (
        <div className="lb-chars">
          <CharPick
            characters={characters}
            chosen={chosen}
            onChange={(ids) => {
              setChosen(ids);
              void put({ global: false, characters: ids });
            }}
          />
        </div>
      ) : null}
      <div className="lb-ask-acts">
        {picking ? (
          <>
            <button type="button" className="btn primary sm" disabled={chosen.length === 0 || saving > 0 || error !== ""} onClick={() => onDone(t("lore.ask.setSome", { n: chosen.length }))}>
              {t("lore.ask.done")}
            </button>
            <button type="button" className="btn sm" disabled={saving > 0} onClick={() => setPicking(false)}>
              {t("lore.ask.back")}
            </button>
          </>
        ) : (
          <>
            <button type="button" className="btn primary sm" disabled={saving > 0} onClick={() => void put({ global: true }).then((ok) => ok && onDone(t("lore.ask.setAll")))}>
              {t("lore.where.all")}
            </button>
            <button type="button" className="btn sm solid" disabled={saving > 0} onClick={() => setPicking(true)}>
              <Icon name="users" small />
              {t("lore.ask.some")}
            </button>
            <button type="button" className="btn sm" disabled={saving > 0} onClick={() => onDone()}>
              {t("lore.ask.later")}
            </button>
          </>
        )}
        {saving > 0 && (
          <span className="help" role="status">
            {t("lore.saving")}
          </span>
        )}
      </div>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
