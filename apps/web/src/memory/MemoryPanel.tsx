// "Gedächtnis" beside the chat: the summary of what no longer fits into the context, the facts the
// character always knows, and the stage note that steers the next replies. It sits in the same place
// as "Aussehen" and uses its classes.

import { useCallback, useEffect, useRef, useState } from "react";
import { when } from "../api";
import { t } from "../i18n";
import { Icon } from "../ui";
import { Refusal } from "./Refusal";
import { addFact, changeFact, deleteFact, fault, putMemory, stopSummary, writeSummary, type Fact, type Fault, type Memory, type MemoryState } from "./store";
import "./memory.css";

type Props = {
  chatId: number;
  /** Whose memory it is; null in a group, whose figures share it. */
  name: string | null;
  state: MemoryState;
  /** A reply is being written: the model cannot take a summary now. */
  replying: boolean;
};

export function MemoryPanel({ chatId, name, state, replying }: Props) {
  const { mem, failed, set, reload } = state;
  return (
    <div className="cv-tab mm-panel">
        {mem ? (
          <>
            <Summary chatId={chatId} name={name} mem={mem} set={set} reload={reload} replying={replying} />
            <Facts chatId={chatId} name={name} facts={mem.facts} reload={reload} />
            <Note chatId={chatId} name={name} note={mem.note} set={set} />
          </>
        ) : failed ? (
          <div className="mm-refusal">
            <p className="bad" role="alert">
              {failed.text}
            </p>
            <button type="button" className="btn sm solid" onClick={reload}>
              {t("memory.retry")}
            </button>
          </div>
        ) : (
          <div className="mm-loading" role="status" aria-label={t("memory.loading")}>
            <span className="bar-ph" />
            <span className="bar-ph" />
            <span className="bar-ph short" />
          </div>
        )}
    </div>
  );
}

// ---------- summary ----------

function Summary({ chatId, name, mem, set, reload, replying }: { chatId: number; name: string | null; mem: Memory; set: (m: Memory) => void; reload: () => void; replying: boolean }) {
  const [draft, setDraft] = useState<string | null>(null); // non-null = being edited; the socket never touches it
  const [asking, setAsking] = useState(false); // "write anew" would drop a text changed by hand
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Fault | null>(null);
  const has = mem.summary.trim() !== "";

  const attempt = (work: Promise<unknown>, then?: () => void) => {
    setPending(true);
    setError(null);
    work
      .then(then, (e) => setError(fault(e)))
      .finally(() => setPending(false));
  };
  const write = (full: boolean) => {
    setAsking(false);
    attempt(writeSummary(chatId, full), reload);
  };
  const save = () => {
    if (draft === null) return;
    attempt(
      putMemory(chatId, { summary: draft.trim() }).then((m) => {
        set(m);
        setDraft(null);
      }),
    );
  };
  const setAuto = (auto: boolean) => {
    set({ ...mem, auto });
    setError(null);
    putMemory(chatId, { auto }).then(set, (e) => {
      set({ ...mem, auto: !auto });
      setError(fault(e));
    });
  };
  const locked = pending || replying;

  return (
    <section className="cv-sec" aria-labelledby="mm-summary">
      <h3 id="mm-summary">{t("memory.summary")}</h3>
      <p className="help">{mem.dropped_turns > 0 ? (name === null ? t("memory.summary.dropped.group", { n: mem.dropped_turns }) : t("memory.summary.dropped", { n: mem.dropped_turns, name })) : name === null ? t("memory.summary.help.group") : t("memory.summary.help", { name })}</p>
      {draft !== null ? (
        <>
          <textarea
            className="textarea mm-grow mm-summary-edit"
            aria-label={t("memory.summary")}
            value={draft}
            autoFocus
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing) return;
              if (e.key === "Escape") {
                e.preventDefault(); // Escape leaves the text first, the panel after that
                if (draft.trim() === mem.summary.trim()) setDraft(null);
              } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
                e.preventDefault();
                save();
              }
            }}
          />
          <div className="btn-row">
            <button type="button" className="btn sm primary" disabled={pending} onClick={save}>
              {t("memory.save")}
            </button>
            <button type="button" className="btn sm ghost" onClick={() => setDraft(null)}>
              {t("memory.cancel")}
            </button>
          </div>
        </>
      ) : (
        <>
          {has ? <p className="mm-summary">{mem.summary}</p> : !mem.writing && <p className="mm-empty">{t("memory.summary.empty")}</p>}
          {has && !mem.writing && mem.updated_at !== null && (
            <p className="help">{mem.edited ? t("memory.summary.edited", { when: when(mem.updated_at) }) : t("memory.summary.written", { when: when(mem.updated_at) })}</p>
          )}
          {mem.writing ? (
            <div className="mm-writing">
              <span className="dot wait" aria-hidden="true" />
              <span role="status">{t("memory.summary.writing")}</span>
              <button type="button" className="btn sm solid" disabled={pending} onClick={() => attempt(stopSummary(chatId), reload)}>
                <Icon name="stop" small />
                {t("memory.stop")}
              </button>
            </div>
          ) : asking ? (
            <div className="mm-confirm" role="group" aria-label={t("memory.summary.anew")}>
              <p>{t("memory.summary.confirm")}</p>
              <div className="btn-row">
                <button type="button" className="btn sm primary" autoFocus onClick={() => write(true)}>
                  {t("memory.summary.anew")}
                </button>
                <button type="button" className="btn sm ghost" onClick={() => setAsking(false)}>
                  {t("memory.cancel")}
                </button>
              </div>
            </div>
          ) : has ? (
            <div className="btn-row">
              <button type="button" className="btn sm solid" onClick={() => setDraft(mem.summary)}>
                {t("memory.edit")}
              </button>
              <button type="button" className="btn sm ghost" disabled={locked} onClick={() => write(false)} title={t("memory.summary.extend.title")}>
                {t("memory.summary.extend")}
              </button>
              <button type="button" className="btn sm ghost" disabled={locked} onClick={() => (mem.edited ? setAsking(true) : write(true))}>
                {t("memory.summary.anew")}
              </button>
            </div>
          ) : (
            <div className="btn-row">
              <button type="button" className="btn sm solid" disabled={locked} onClick={() => write(false)}>
                {t("memory.summary.write")}
              </button>
              <button type="button" className="btn sm ghost" onClick={() => setDraft("")}>
                {t("memory.summary.own")}
              </button>
            </div>
          )}
        </>
      )}
      {error && <Refusal key={error.code} fault={error} />}
      <label className="switch-row">
        <span className="sw-text">
          <b>{t("memory.auto")}</b>
          <span className="help">{t("memory.auto.help")}</span>
        </span>
        <input type="checkbox" className="switch" role="switch" checked={mem.auto} onChange={(e) => setAuto(e.target.checked)} />
      </label>
    </section>
  );
}

// ---------- facts ----------

function Facts({ chatId, name, facts, reload }: { chatId: number; name: string | null; facts: Fact[]; reload: () => void }) {
  const [text, setText] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<Fault | null>(null);
  const [gone, setGone] = useState<Fact | null>(null); // deleted last, can come back
  const field = useRef<HTMLInputElement>(null);

  const run = async (work: Promise<unknown>): Promise<boolean> => {
    setError(null);
    try {
      await work;
      reload();
      return true;
    } catch (e) {
      setError(fault(e));
      return false;
    }
  };
  const add = async () => {
    const fact = text.trim();
    if (!fact || saving) return;
    setSaving(true);
    if (await run(addFact(chatId, fact))) setText("");
    setSaving(false);
    field.current?.focus();
  };
  const remove = async (f: Fact) => {
    if (!(await run(deleteFact(f.id)))) return;
    setGone(f);
    field.current?.focus({ preventScroll: true });
  };
  const back = async () => {
    if (gone && (await run(addFact(chatId, gone.text)))) {
      setGone(null);
      field.current?.focus({ preventScroll: true });
    }
  };

  return (
    <section className="cv-sec" aria-labelledby="mm-facts">
      <h3 id="mm-facts">{t("memory.facts")}</h3>
      <p className="help">{name === null ? t("memory.facts.help.group") : t("memory.facts.help", { name })}</p>
      {facts.length > 0 && (
        <ul className="mm-factlist">
          {facts.map((f) => (
            <FactRow key={f.id} f={f} onChange={(next) => run(changeFact(f.id, next))} onDelete={() => void remove(f)} />
          ))}
        </ul>
      )}
      {gone && (
        <p className="mm-gone" role="status">
          <span>{t("memory.facts.gone")}</span>
          <button type="button" className="link" onClick={() => void back()}>
            {t("memory.facts.undo")}
          </button>
        </p>
      )}
      <form
        className="mm-add"
        onSubmit={(e) => {
          e.preventDefault();
          void add();
        }}
      >
        <input ref={field} className="input" value={text} aria-label={t("memory.facts.new")} placeholder={t("memory.facts.eg")} onChange={(e) => setText(e.target.value)} />
        <button type="submit" className="btn solid" disabled={saving || !text.trim()}>
          {t("memory.facts.add")}
        </button>
      </form>
      {error && <Refusal key={error.code} fault={error} />}
    </section>
  );
}

function FactRow({ f, onChange, onDelete }: { f: Fact; onChange: (text: string) => Promise<boolean>; onDelete: () => void }) {
  const [draft, setDraft] = useState<string | null>(null);
  // Done with the text, the focus goes back to the button that opened it.
  const pencil = useRef<HTMLButtonElement>(null);
  const editing = draft !== null;
  const wasEditing = useRef(false);
  useEffect(() => {
    if (wasEditing.current && !editing) pencil.current?.focus({ preventScroll: true });
    wasEditing.current = editing;
  }, [editing]);
  const save = async () => {
    const next = draft?.trim() ?? "";
    if (!next || next === f.text || (await onChange(next))) setDraft(null);
  };
  if (draft !== null)
    return (
      <li className="mm-fact mm-fact-edit">
        <textarea
          className="textarea mm-grow"
          rows={2}
          value={draft}
          autoFocus
          aria-label={t("memory.facts.change")}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === "Escape") {
              e.preventDefault();
              setDraft(null);
            } else if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void save();
            }
          }}
        />
        <div className="btn-row">
          <button type="button" className="btn sm primary" disabled={!draft.trim()} onClick={() => void save()}>
            {t("memory.save")}
          </button>
          <button type="button" className="btn sm ghost" onClick={() => setDraft(null)}>
            {t("memory.cancel")}
          </button>
        </div>
      </li>
    );
  return (
    <li className="mm-fact">
      <span className="mm-fact-text">{f.text}</span>
      <button ref={pencil} type="button" className="icon-btn" onClick={() => setDraft(f.text)} aria-label={t("memory.facts.changeThis", { text: f.text })} title={t("memory.edit")}>
        <Icon name="pencil" small />
      </button>
      <button type="button" className="icon-btn" onClick={onDelete} aria-label={t("memory.facts.deleteThis", { text: f.text })} title={t("memory.facts.delete")}>
        <Icon name="trash" small />
      </button>
    </li>
  );
}

// ---------- stage note ----------

const PAUSE = 800;

function Note({ chatId, name, note, set }: { chatId: number; name: string | null; note: string; set: (m: Memory) => void }) {
  const [draft, setDraft] = useState<string | null>(null); // non-null = differs from what is stored, or is being typed
  const [status, setStatus] = useState<"" | "saving" | "saved">("");
  const [error, setError] = useState<Fault | null>(null);
  const waiting = useRef<string | null>(null); // typed but not sent yet
  const timer = useRef(0);
  const area = useRef<HTMLTextAreaElement>(null);
  const value = draft ?? note;

  const flush = useCallback(() => {
    window.clearTimeout(timer.current);
    const text = waiting.current;
    if (text === null) return;
    waiting.current = null;
    setStatus("saving");
    putMemory(chatId, { note: text }).then(
      (m) => {
        set(m);
        setError(null);
        if (waiting.current !== null) return; // typed on meanwhile
        setStatus("saved");
        setDraft((d) => (d === text ? null : d));
      },
      (e) => {
        setStatus("");
        setError(fault(e));
      },
    );
  }, [chatId, set]);
  useEffect(() => flush, [flush]); // closing the panel saves what was typed last

  const type = (text: string) => {
    setDraft(text);
    setStatus("");
    waiting.current = text;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, PAUSE);
  };
  const examples = [t("memory.note.eg1"), name === null ? t("memory.note.eg2.group") : t("memory.note.eg2", { name })];

  return (
    <section className="cv-sec" aria-labelledby="mm-note">
      <h3 id="mm-note">{t("memory.note")}</h3>
      <p className="help" id="mm-note-help">
        {name === null ? t("memory.note.help.group") : t("memory.note.help", { name })}
      </p>
      <textarea
        ref={area}
        className="textarea mm-grow mm-note"
        rows={3}
        value={value}
        aria-labelledby="mm-note"
        aria-describedby="mm-note-help"
        placeholder={t("memory.note.ph")}
        onChange={(e) => type(e.target.value)}
        onBlur={flush}
      />
      <div className="mm-examples">
        <span className="help">{t("memory.note.examples")}</span>
        {examples.map((eg) => (
          <button
            type="button"
            className="mm-example"
            key={eg}
            disabled={value.includes(eg)}
            onClick={() => {
              type(value.trim() ? `${value.trimEnd()}\n${eg}` : eg);
              area.current?.focus({ preventScroll: true });
            }}
          >
            {eg}
          </button>
        ))}
      </div>
      <p className="help mm-status" role="status">
        {status === "saved" ? t("memory.saved") : status === "saving" ? t("memory.saving") : ""}
      </p>
      {error && <Refusal key={error.code} fault={error} />}
    </section>
  );
}

// ---------- the hint in the chat's bar ----------

/** In the chat's bar, and only when old messages did drop out of the context. */
export function DroppedHint({ mem, onOpen }: { mem: Memory | null; onOpen: () => void }) {
  if (!mem || mem.dropped_turns <= 0) return null;
  const kept = mem.summary.trim() !== "";
  return (
    <>
      <button type="button" className="mm-dropped" onClick={onOpen} aria-label={t(kept ? "memory.dropped.kept" : "memory.dropped.lost")} title={t(kept ? "memory.dropped.kept.title" : "memory.dropped.lost.title", { n: mem.dropped_turns })}>
        <span className="mm-dropped-long">{t(kept ? "memory.dropped.kept" : "memory.dropped.lost")}</span>
        <span className="mm-dropped-short" aria-hidden="true">
          {t("memory.dropped.short")}
        </span>
      </button>
      {" · "}
    </>
  );
}
