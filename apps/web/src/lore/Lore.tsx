// The page "Lorebooks": the list beside the editor of one book, import by button and by dropping a
// file, and the book inside a character's card to look at and copy.

import { useRef, useState, type DragEvent } from "react";
import { api, errorText, postJson, type CharInfo } from "../api";
import { t } from "../i18n";
import { logEvent } from "../log";
import { useSpot } from "../spot";
import { Icon } from "../ui";
import { draftOf, emptyBook, emptyEntry, useLore, type Book, type BookDraft, type BookRow, type LoreSel } from "./api";
import { BookEditor, type LoreToast } from "./BookEditor";
import { EntryView, entryName } from "./EntryFields";
import "./lore.css";

type Props = {
  /** null while the library has not arrived. */
  characters: CharInfo[] | null;
  sel: LoreSel | null;
  onToast: (toast: LoreToast | null) => void;
};

/** Unsaved changes per book: a look at another page does not lose them. */
let kept: Record<string, BookDraft> = {};
/** The sheet a new book starts from; the same one until it is saved, so "unchanged" can be told. */
let blank = emptyBook();

const hasFiles = (e: DragEvent) => e.dataTransfer.types.includes("Files");

/** Books just imported that apply nowhere yet: each asks where it applies until it is answered. */
let asking: readonly number[] = [];

function where(b: BookRow): string {
  if (b.global) return t("lore.for.all");
  return b.characters.length ? t("lore.for.chars", { n: b.characters.length }) : t("lore.for.none");
}

export function Lore({ characters, sel, onToast }: Props) {
  const { data, error, reload } = useLore<{ books: BookRow[] }>("/lorebooks");
  const books = data?.books ?? null;
  const [drafts, setDrafts] = useState(kept);
  const [probe, setProbe] = useState("");
  const [working, setWorking] = useState(false);
  const [asks, setAsks] = useState(asking);
  const [over, setOver] = useState(false);
  const file = useRef<HTMLInputElement>(null);
  useSpot(`${String(sel)}:${books !== null}`);

  // On a wide window the list never stands alone: the first book is open beside it.
  const shown: LoreSel | null = sel ?? books?.[0]?.id ?? null;
  const cardOf = typeof shown === "string" && shown.startsWith("card:") ? Number(shown.slice(5)) : null;
  const bookId = typeof shown === "number" ? shown : null;
  const open = useLore<Book>(bookId === null ? null : `/lorebooks/${bookId}`);

  const setAsking = (ids: readonly number[]) => {
    asking = ids;
    setAsks(ids);
  };
  const answered = (id: number | null) => setAsking(asking.filter((x) => x !== id));

  const setDraft = (key: string, d: BookDraft | null) => {
    const { [key]: _old, ...rest } = kept;
    kept = d ? { ...rest, [key]: d } : rest;
    setDrafts(kept);
  };

  const importFiles = async (files: File[]) => {
    if (!files.length || working) return;
    logEvent("info", "import", "Lorebooks importieren", { data: { files: files.length } });
    setWorking(true);
    let last: Book | null = null;
    let failed = "";
    for (const f of files) {
      try {
        last = await api<Book>("/lorebooks/import", { method: "POST", body: f, headers: { "Content-Type": "application/json" } });
        if (last.id !== null && !last.global && !last.characters.length) setAsking([...asking, last.id]);
      } catch (e) {
        failed = t("lore.importFailed", { file: f.name, error: errorText(e) });
      }
    }
    setWorking(false);
    if (last) {
      await reload();
      location.hash = `#/lore/${last.id}`;
    }
    if (failed || last) onToast({ text: failed || t("lore.imported", { name: last!.name, n: last!.entries.length }) });
  };

  /** The example becomes a real book, with a sentence that triggers it. */
  const takeExample = async () => {
    setWorking(true);
    try {
      const entry = { ...emptyEntry(), title: t("lore.example.title"), keys: [t("lore.example.key1"), t("lore.example.key2")], content: t("lore.example.content") };
      const made = await postJson<Book>("/lorebooks", { name: t("lore.example.book"), entries: [entry] });
      await postJson<Book>(`/lorebooks/${made.id}`, { global: true }, "PUT");
      setProbe(t("lore.example.probe"));
      await reload();
      location.hash = `#/lore/${made.id}`;
    } catch (e) {
      onToast({ text: t("lore.saveFailed", { error: errorText(e) }) });
    } finally {
      setWorking(false);
    }
  };

  const importButton = (className: string, short: boolean) => (
    <button type="button" className={className} disabled={working} title={t("lore.import.title")} aria-label={t("lore.import")} data-spot={short ? "lore-import" : undefined} data-spot-focus={short || undefined} onClick={() => file.current?.click()}>
      <Icon name="upload" small />
      <span className={short ? "hide-sm" : undefined}>{working ? t("lore.import.busy") : t("lore.import")}</span>
    </button>
  );

  const empty = books?.length === 0 && sel === null;
  const key = String(shown);
  const saved = shown === "new" ? blank : open.data ? draftOf(open.data) : null;

  return (
    <div
      className="chat-main lb"
      onDragOver={(e) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = "copy";
        setOver(true);
      }}
      onDragLeave={(e) => !e.currentTarget.contains(e.relatedTarget as Node | null) && setOver(false)}
      onDrop={(e) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        setOver(false);
        void importFiles([...e.dataTransfer.files]);
      }}
    >
      <header className="char-head settings-head persona-head">
        <div className="chat-head">
          {sel !== null && (
            <a className="icon-btn back" href="#/lore" aria-label={t("lore.back")}>
              <Icon name="back" />
            </a>
          )}
          <div className="t">
            <h1>{t("lore.title")}</h1>
            <span>{t("lore.text")}</span>
          </div>
          <input
            ref={file}
            type="file"
            accept=".json,application/json"
            multiple
            className="sr"
            tabIndex={-1}
            aria-label={t("lore.import")}
            onChange={(e) => {
              const files = [...(e.target.files ?? [])];
              e.target.value = "";
              void importFiles(files);
            }}
          />
          {importButton("btn sm", true)}
          <a className="btn sm has-dot" href="#/lore/new" aria-label={t("lore.new")} aria-current={sel === "new" ? "page" : undefined}>
            <Icon name="plus" small />
            <span className="hide-sm">{t("lore.new")}</span>
            {"new" in drafts && <i className="unsaved" title={t("lore.unsaved")} />}
          </a>
        </div>
      </header>
      <div className="view">
        {books === null && error ? (
          <div className="page">
            <div className="empty">
              <p>{t("lore.loadFailed", { error })}</p>
              <button type="button" className="btn" onClick={() => void reload()}>
                <Icon name="refresh" small />
                {t("lore.retry")}
              </button>
            </div>
          </div>
        ) : empty ? (
          <div className="page lb-start">
            <section className="lb-intro">
              <h2>{t("lore.empty.title")}</h2>
              <p>{t("lore.empty.text")}</p>
              <div className="btn-row">
                <button type="button" className="btn primary" disabled={working} onClick={() => void takeExample()}>
                  {t("lore.empty.take")}
                </button>
                <a className="btn" href="#/lore/new">
                  {t("lore.empty.own")}
                </a>
                {importButton("btn ghost", false)}
              </div>
              <CardPick characters={characters} chosen={null} />
            </section>
            <figure className="lb-sample">
              <figcaption>{t("lore.empty.example")}</figcaption>
              <EntryView title={t("lore.example.title")} words={[t("lore.example.key1"), t("lore.example.key2")]} content={t("lore.example.content")} />
            </figure>
          </div>
        ) : (
          <div className={`page personas${sel === null ? " at-list" : " at-editor"}`}>
            <div className="pl">
              <nav className="lb-list" aria-label={t("lore.list")}>
                {books === null ? (
                  <div className="pl-row" aria-busy="true">
                    <span className="bar-ph" />
                  </div>
                ) : (
                  books.map((b) => (
                    <a key={b.id} className="pl-row" href={`#/lore/${b.id}`} aria-current={b.id === shown ? "page" : undefined} data-log-label="Lorebook öffnen">
                      <span className="pl-text">
                        <b>{b.name}</b>
                        <small>
                          {t("lore.entries", { n: b.entries })} · {where(b)}
                        </small>
                      </span>
                      {String(b.id) in drafts && <i className="pl-dirty" title={t("lore.unsaved")} />}
                    </a>
                  ))
                )}
              </nav>
              <CardPick characters={characters} chosen={cardOf} />
            </div>
            <div className="pe-pane">
              {cardOf !== null ? (
                <CardBook key={key} character={characters?.find((c) => c.id === cardOf) ?? null} id={cardOf} onToast={onToast} />
              ) : shown === null ? null : saved ? (
                <BookEditor
                  key={key}
                  book={shown === "new" ? null : open.data}
                  saved={saved}
                  draft={drafts[key]}
                  onDraft={(d) => {
                    if (!d && shown === "new") blank = emptyBook();
                    setDraft(key, d);
                  }}
                  characters={characters ?? []}
                  probe={probe}
                  onProbe={setProbe}
                  ask={bookId !== null && asks.includes(bookId)}
                  onWhere={(b) => {
                    open.set(b);
                    void reload();
                  }}
                  onAnswered={() => answered(bookId)}
                  onSaved={(b) => {
                    setDraft(key, null);
                    if (b.global || b.characters.length) answered(b.id);
                    void reload();
                    if (shown === "new") {
                      blank = emptyBook();
                      location.replace(`#/lore/${b.id}`);
                    } else open.set(b);
                  }}
                  onDeleted={() => {
                    setDraft(key, null);
                    location.hash = "#/lore";
                    void reload();
                  }}
                  onToast={onToast}
                />
              ) : (
                <div className="pe" aria-busy={!open.error}>
                  {open.error ? (
                    <>
                      <p className="empty-line">{books?.some((b) => b.id === bookId) ? t("lore.loadFailed", { error: open.error }) : t("lore.gone")}</p>
                      <div className="btn-row">
                        <button type="button" className="btn sm" onClick={() => void open.reload()}>
                          {t("lore.retry")}
                        </button>
                      </div>
                    </>
                  ) : (
                    <>
                      <span className="bar-ph short" />
                      <span className="bar-ph" />
                      <span className="bar-ph" />
                    </>
                  )}
                </div>
              )}
            </div>
          </div>
        )}
      </div>
      {over && (
        <div className="lb-drop" aria-hidden="true">
          <Icon name="upload" />
          <b>{t("lore.drop")}</b>
        </div>
      )}
    </div>
  );
}

/** Cards can bring a book of their own: pick a character to look at it. */
function CardPick({ characters, chosen }: { characters: CharInfo[] | null; chosen: number | null }) {
  if (!characters?.length) return null;
  return (
    <label className="field lb-cardpick">
      <span className="field-label">{t("lore.card.pick")}</span>
      <select className="input" value={chosen ?? ""} onChange={(e) => e.target.value && (location.hash = `#/lore/card/${e.target.value}`)}>
        <option value="" disabled>
          {t("lore.card.choose")}
        </option>
        {characters.map((c) => (
          <option key={c.id} value={c.id}>
            {c.name}
          </option>
        ))}
      </select>
    </label>
  );
}

/** The book inside a card, to read; a copy of it can be edited. */
function CardBook({ character, id, onToast }: { character: CharInfo | null; id: number; onToast: Props["onToast"] }) {
  const { data, error, reload } = useLore<Book>(`/characters/${id}/lorebook`);
  const [busy, setBusy] = useState(false);
  const name = character?.name ?? "";
  const copy = async () => {
    logEvent("info", "settings", "Lorebook der Karte kopieren", { character_id: id });
    setBusy(true);
    try {
      const made = await api<Book>(`/characters/${id}/lorebook/copy`, { method: "POST" });
      onToast({ text: t("lore.card.copied") });
      location.hash = `#/lore/${made.id}`;
    } catch (e) {
      onToast({ text: t("lore.card.copyFailed", { error: errorText(e) }) });
      setBusy(false);
    }
  };
  if (!data)
    return (
      <div className="pe" aria-busy={!error}>
        {error ? (
          <>
            <p className="empty-line">{t("lore.loadFailed", { error })}</p>
            <div className="btn-row">
              <button type="button" className="btn sm" onClick={() => void reload()}>
                {t("lore.retry")}
              </button>
            </div>
          </>
        ) : (
          <>
            <span className="bar-ph short" />
            <span className="bar-ph" />
          </>
        )}
      </div>
    );
  if (!data.entries.length)
    return (
      <div className="pe">
        <p className="empty-line">{t("lore.card.empty", { name })}</p>
      </div>
    );
  return (
    <div className="pe">
      <div className="pe-title">
        <h2>{t("lore.card.title", { name })}</h2>
        <button type="button" className="btn sm solid" disabled={busy} onClick={() => void copy()}>
          <Icon name="copy" small />
          {t("lore.card.copy")}
        </button>
      </div>
      <p className="muted lb-lead">{t("lore.card.text")}</p>
      <ul className="lb-entries">
        {data.entries.map((e, i) => (
          <li className={`lb-entry${e.enabled ? "" : " off"}`} key={e.id || i}>
            <EntryView title={entryName(e)} words={[...e.keys, ...e.secondary]} content={e.content} constant={e.constant} />
          </li>
        ))}
      </ul>
    </div>
  );
}
