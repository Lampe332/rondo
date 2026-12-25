// The editor of one lorebook: its name, the entries, a field that tries a text out, and where it applies.

import { useEffect, useRef, useState } from "react";
import { api, download, errorText, postJson, type CharInfo } from "../api";
import { confirmDelete } from "../general/confirm";
import { t } from "../i18n";
import { logEvent } from "../log";
import { Icon } from "../ui";
import { tellLoreChanged, emptyEntry, isBlank, type Book, type BookDraft, type LoreEntry } from "./api";
import { AskWhere } from "./AskWhere";
import { CharPick } from "./CharPick";
import { EntryRow, NumberField, SwitchRow, entryName } from "./EntryFields";
import { TryText } from "./TryText";

export type LoreToast = { text: string; undo?: () => void };

type Props = {
  /** null: a new book, not on the server yet. */
  book: Book | null;
  saved: BookDraft;
  /** Unsaved changes; undefined when there are none. */
  draft: BookDraft | undefined;
  onDraft: (d: BookDraft | null) => void;
  characters: CharInfo[];
  probe: string;
  onProbe: (text: string) => void;
  onSaved: (book: Book) => void;
  onDeleted: () => void;
  onToast: (toast: LoreToast | null) => void;
  /** Just imported and active nowhere: the book asks at its top where it applies. */
  ask: boolean;
  /** That question's answer is on the server. */
  onWhere: (book: Book) => void;
  onAnswered: () => void;
};

/** So many entries are drawn at once; the search and "more" reach the rest. */
const PAGE = 60;
/** From here on a book has a search field over its entries. */
const LONG = 6;
const holds = (e: LoreEntry, q: string) => [e.title, e.content, ...e.keys, ...e.secondary].some((s) => s.toLocaleLowerCase().includes(q));

export function BookEditor({ book, saved, draft, onDraft, characters, probe, onProbe, onSaved, onDeleted, onToast, ask, onWhere, onAnswered }: Props) {
  const v = draft ?? saved;
  const dirty = draft !== undefined;
  const latest = useRef(v); // for the undo in a toast, which outlives a render
  latest.current = v;
  const [open, setOpen] = useState<string | null>(v.entries.length === 1 ? v.entries[0].id : null);
  const [added, setAdded] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [shown, setShown] = useState(PAGE);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const list = useRef<HTMLUListElement>(null);

  const change = (patch: Partial<BookDraft>) => {
    const next = { ...latest.current, ...patch };
    latest.current = next;
    onDraft(JSON.stringify(next) === JSON.stringify(saved) ? null : next);
  };
  const setEntry = (id: string, patch: Partial<LoreEntry>) => change({ entries: latest.current.entries.map((e) => (e.id === id ? { ...e, ...patch } : e)) });

  const add = () => {
    const e = emptyEntry();
    setFilter("");
    setOpen(e.id);
    setAdded(e.id);
    change({ entries: [e, ...v.entries] });
  };
  // A new entry is ready to type into.
  useEffect(() => {
    if (added === null) return;
    const row = list.current?.querySelector<HTMLElement>(`[data-entry="${added}"]`);
    row?.scrollIntoView({ block: "nearest" });
    row?.querySelector<HTMLInputElement>("[data-entry-title]")?.focus({ preventScroll: true });
    setAdded(null);
  }, [added]);

  const removeEntry = (e: LoreEntry) => {
    const at = v.entries.findIndex((x) => x.id === e.id);
    change({ entries: v.entries.filter((x) => x.id !== e.id) });
    setOpen(null);
    if (isBlank(e)) return;
    onToast({
      text: t("lore.deleted", { name: entryName(e) }),
      undo: () => {
        onToast(null);
        const now = latest.current.entries;
        if (!now.some((x) => x.id === e.id)) change({ entries: [...now.slice(0, at), e, ...now.slice(at)] });
      },
    });
  };

  // Saving takes its bar away: the focus goes to the book's name instead of getting lost.
  const heading = useRef<HTMLHeadingElement>(null);
  const wasDirty = useRef(false);
  useEffect(() => {
    if (wasDirty.current && !dirty && document.activeElement === document.body) heading.current?.focus({ preventScroll: true });
    wasDirty.current = dirty;
  }, [dirty]);

  const save = async () => {
    const entries = v.entries.filter((e) => !isBlank(e)).map((e) => ({ ...e, title: e.title.trim() }));
    const body: BookDraft = { ...v, name: v.name.trim() || t("lore.unnamed"), description: v.description.trim(), entries };
    logEvent("info", "settings", "Lorebook speichern", { data: { book_id: book?.id ?? null, entries: entries.length } });
    setBusy(true);
    setError("");
    try {
      // A new book is made with everything it holds; where it applies is set right after.
      const id = book?.id ?? (await postJson<Book>("/lorebooks", { name: body.name, description: body.description, entries })).id;
      onSaved(await postJson<Book>(`/lorebooks/${id}`, body, "PUT"));
    } catch (e) {
      setError(t("lore.saveFailed", { error: errorText(e) }));
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    if (!book?.id || !(await confirmDelete(book.name))) return;
    const id = book.id;
    logEvent("info", "settings", "Lorebook löschen", { data: { book_id: id } });
    try {
      await api(`/lorebooks/${id}`, { method: "DELETE" });
      onToast({
        text: t("lore.deleted", { name: book.name }),
        undo: () => {
          onToast(null);
          api(`/lorebooks/${id}/restore`, { method: "POST" })
            .then(() => {
              tellLoreChanged();
              location.hash = `#/lore/${id}`;
            })
            .catch((e) => onToast({ text: t("lore.restoreFailed", { error: errorText(e) }) }));
        },
      });
      onDeleted();
    } catch (e) {
      onToast({ text: t("lore.deleteFailed", { error: errorText(e) }) });
    }
  };

  const exportBook = async () => {
    if (!book) return;
    try {
      await download(`/lorebooks/${book.id}/export`, {}, `${book.name.replace(/[\\/:*?"<>|]/g, "_").trim() || "lorebook"}.json`);
    } catch (e) {
      onToast({ text: t("lore.exportFailed", { error: errorText(e) }) });
    }
  };

  const q = filter.trim().toLocaleLowerCase();
  // The open entry stays while its text stops matching: nobody loses the field they type in.
  const matching = q ? v.entries.filter((e) => e.id === open || holds(e, q)) : v.entries;
  const rest = matching.length - shown;

  return (
    <form
      className="pe lb-book"
      onSubmit={(e) => {
        e.preventDefault();
        if (dirty && !busy) void save();
      }}
    >
      <div className="pe-title">
        <h2 ref={heading} tabIndex={-1}>{v.name.trim() || t("lore.unnamed")}</h2>
        {book && (
          <button type="button" className="btn sm" disabled={dirty} title={dirty ? t("lore.export.first") : t("lore.export.title")} onClick={() => void exportBook()}>
            <Icon name="download" small />
            {t("lore.export")}
          </button>
        )}
      </div>
      {ask && book && (
        <AskWhere
          book={book}
          characters={characters}
          onSaved={(b) => {
            // Unsaved changes stay, with the answer in them.
            if (dirty) onDraft({ ...latest.current, global: b.global, characters: b.characters });
            onWhere(b);
          }}
          onDone={(text) => {
            if (text) onToast({ text });
            onAnswered();
          }}
        />
      )}
      <div className="pe-fields">
        <label className="field">
          <span className="field-label">{t("lore.name")}</span>
          <input className="input" value={v.name} maxLength={120} placeholder={t("lore.name.example")} onChange={(e) => change({ name: e.target.value })} />
        </label>
        <label className="field">
          <span className="field-label">{t("lore.description")}</span>
          <input className="input" value={v.description} maxLength={2000} placeholder={t("lore.description.example")} onChange={(e) => change({ description: e.target.value })} />
        </label>
      </div>

      <section className="pe-sec" aria-label={t("lore.sec.entries")}>
        <header className="pe-sec-head lb-head">
          <div>
            <h3>{t("lore.sec.entries")}</h3>
            <p>{t("lore.sec.entries.text")}</p>
          </div>
          <button type="button" className="btn sm solid" onClick={add}>
            <Icon name="plus" small />
            {t("lore.entry.add")}
          </button>
        </header>
        {v.entries.length >= LONG && (
          <div className="lb-filter">
            <Icon name="search" small />
            <input
              className="input"
              type="search"
              value={filter}
              placeholder={t("lore.filter")}
              aria-label={t("lore.filter")}
              onChange={(e) => {
                setFilter(e.target.value);
                setShown(PAGE);
              }}
              onKeyDown={(e) => e.key === "Enter" && e.preventDefault()}
            />
            <span className="help num" role="status">
              {t("lore.entries", { n: q ? v.entries.filter((e) => holds(e, q)).length : v.entries.length })}
            </span>
          </div>
        )}
        {v.entries.length === 0 ? (
          <p className="empty-line">{t("lore.entry.none")}</p>
        ) : matching.length === 0 ? (
          <div className="lb-nothing">
            <p className="empty-line">{t("lore.filter.none", { q: filter.trim() })}</p>
            <button type="button" className="btn sm" onClick={() => setFilter("")}>
              {t("lore.filter.clear")}
            </button>
          </div>
        ) : (
          <ul className="lb-entries" ref={list}>
            {matching.slice(0, shown).map((e) => (
              <EntryRow key={e.id} entry={e} open={open === e.id} onOpen={(on) => setOpen(on ? e.id : null)} onChange={(p) => setEntry(e.id, p)} onDelete={() => removeEntry(e)} />
            ))}
          </ul>
        )}
        {rest > 0 && (
          <button type="button" className="btn sm lb-rest" onClick={() => setShown((n) => n + PAGE)}>
            {t("lore.more", { n: Math.min(rest, PAGE) })}
          </button>
        )}
      </section>

      <TryText book={book} entries={v.entries} dirty={dirty || !book} saving={busy} onSave={() => void save()} text={probe} onText={onProbe} />

      <Where v={v} characters={characters} change={change} />

      <details className="pe-sec lb-more lb-fine">
        <summary>
          <Icon name="chevron" small />
          <h3>{t("lore.sec.fine")}</h3>
        </summary>
        <div className="lb-more-body">
          <div className="pe-fields">
            <NumberField label={t("lore.fine.depth")} help={t("lore.fine.depth.help")} value={v.scan_depth} min={1} max={50} onChange={(scan_depth) => change({ scan_depth })} />
            <NumberField label={t("lore.fine.budget")} help={t("lore.fine.budget.help")} value={v.budget} min={50} max={16000} onChange={(budget) => change({ budget })} />
          </div>
          <SwitchRow title={t("lore.fine.recursive")} text={t("lore.fine.recursive.text")} checked={v.recursive} onChange={(recursive) => change({ recursive })} />
        </div>
      </details>

      {book && (
        <section className="pe-danger">
          <div>
            <span className="field-label">{t("lore.delete")}</span>
            <span className="help">{t("lore.delete.text")}</span>
          </div>
          <button type="button" className="btn sm danger" onClick={() => void remove()}>
            <Icon name="trash" small />
            {t("lore.delete")}
          </button>
        </section>
      )}

      {(dirty || busy || error) && (
        <div className="savebar pe-save dirty">
          <span className={error ? "bad" : undefined} role="status">
            {error || (busy ? t("lore.saving") : t("lore.dirty"))}
          </span>
          <button
            type="button"
            className="btn ghost"
            disabled={busy}
            onClick={() => {
              setError("");
              onDraft(null);
              if (!book) location.hash = "#/lore";
            }}
          >
            {t("lore.discard")}
          </button>
          <button type="submit" className="btn primary" disabled={busy || !dirty}>
            {t("lore.save")}
          </button>
        </div>
      )}
    </form>
  );
}

/** Where the book applies: everywhere, or with the characters picked here. */
function Where({ v, characters, change }: { v: BookDraft; characters: CharInfo[]; change: (patch: Partial<BookDraft>) => void }) {
  return (
    <section className="pe-sec" aria-label={t("lore.sec.where")}>
      <header className="pe-sec-head">
        <h3>{t("lore.sec.where")}</h3>
        <p>{t("lore.sec.where.text")}</p>
      </header>
      <div className="choices" role="radiogroup" aria-label={t("lore.sec.where")}>
        {[true, false].map((all) => (
          <label className="choice" key={String(all)}>
            <input type="radio" name="lb-where" checked={v.global === all} onChange={() => change({ global: all })} />
            <span className="choice-mark" aria-hidden="true" />
            <span className="choice-text">
              <b>{all ? t("lore.where.all") : t("lore.where.some")}</b>
              <span>{all ? t("lore.where.all.text") : t("lore.where.some.text")}</span>
            </span>
          </label>
        ))}
      </div>
      {!v.global && (
        <div className="lb-chars">
          <CharPick characters={characters} chosen={v.characters} onChange={(ids) => change({ characters: ids })} />
          {characters.length > 0 && v.characters.length === 0 && (
            <p className="lb-note" role="status">
              <Icon name="alert" small />
              {t("lore.where.nowhere")}
            </p>
          )}
        </div>
      )}
    </section>
  );
}
