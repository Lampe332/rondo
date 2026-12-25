// "Text testen": which entries of a book a sentence brings into the chat. The server decides, with the
// saved book; the words that did it are marked in the text.

import { useEffect, useId, useState, type ReactNode } from "react";
import { errorText, postJson } from "../api";
import { t } from "../i18n";
import { Icon } from "../ui";
import { hitPlaces, type Book, type Hit, type LoreEntry } from "./api";
import { entryName } from "./EntryFields";

type Props = {
  book: Book | null;
  entries: LoreEntry[];
  /** There are changes the server does not know: they have to be saved before a test means anything. */
  dirty: boolean;
  saving: boolean;
  onSave: () => void;
  text: string;
  onText: (text: string) => void;
};

/** What the last test said, and for which text. */
type Answer = { text: string; hits: Hit[] };

function marked(text: string, places: [number, number][]): ReactNode[] {
  const out: ReactNode[] = [];
  let at = 0;
  for (const [from, to] of places) {
    out.push(text.slice(at, from), <mark key={from}>{text.slice(from, to)}</mark>);
    at = to;
  }
  out.push(text.slice(at));
  return out;
}

export function TryText({ book, entries, dirty, saving, onSave, text, onText }: Props) {
  const id = useId();
  const [answer, setAnswer] = useState<Answer | null>(null);
  const [error, setError] = useState("");
  const bookId = book?.id ?? null;
  const saved = book?.updated_at;

  // Asked a moment after the last key, and again after the book was saved.
  useEffect(() => {
    if (bookId === null || dirty || !text.trim()) return;
    let over = false;
    const timer = window.setTimeout(() => {
      postJson<{ hits: Hit[] }>(`/lorebooks/${bookId}/test`, { text })
        .then((r) => {
          if (over) return;
          setAnswer({ text, hits: r.hits });
          setError("");
        })
        .catch((e) => !over && setError(t("lore.test.failed", { error: errorText(e) })));
    }, 300);
    return () => {
      over = true;
      window.clearTimeout(timer);
    };
  }, [bookId, saved, dirty, text]);

  const asked = text.trim() !== "";
  const places = answer ? hitPlaces(answer.text, answer.hits, entries) : [];
  const why = (h: Hit) => {
    const e = entries.find((x) => x.id === h.id);
    if (e?.constant || !h.by.trim()) return t("lore.by.always");
    return hitPlaces(answer!.text, [h], entries).length ? t("lore.by", { word: h.by }) : t("lore.by.chain", { word: h.by });
  };

  return (
    <section className="pe-sec lb-try" aria-label={t("lore.sec.test")}>
      <header className="pe-sec-head">
        <h3>{t("lore.sec.test")}</h3>
        <p>{t("lore.sec.test.text")}</p>
      </header>
      <textarea id={id} className="textarea" rows={2} value={text} maxLength={20000} aria-label={t("lore.test.label")} placeholder={t("lore.test.example")} onChange={(e) => onText(e.target.value)} />
      {asked &&
        (dirty ? (
          <div className="lb-try-save">
            <button type="button" className="btn sm solid" disabled={saving} onClick={onSave}>
              {saving ? t("lore.saving") : t("lore.test.save")}
            </button>
            <span className="help">{t("lore.test.save.text")}</span>
          </div>
        ) : error ? (
          <p className="bad" role="alert">
            {error}
          </p>
        ) : !answer ? (
          <p className="help" role="status">
            {t("lore.test.busy")}
          </p>
        ) : (
          <div className="lb-result" aria-busy={answer.text !== text}>
            <p className="field-label" role="status">
              {answer.hits.length ? t("lore.test.hits", { n: answer.hits.length }) : t("lore.test.none")}
            </p>
            {places.length > 0 && <p className="lb-marked">{marked(answer.text, places)}</p>}
            {answer.hits.length > 0 && (
              <ul className="lb-hits">
                {answer.hits.map((h) => {
                  const e = entries.find((x) => x.id === h.id);
                  return (
                    <li key={h.id}>
                      <Icon name="check" small />
                      <b>{h.title || (e ? entryName(e) : t("lore.entry.untitled"))}</b>
                      <span>{why(h)}</span>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
        ))}
    </section>
  );
}
