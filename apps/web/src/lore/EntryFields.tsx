// One entry of a lorebook: its row in the list and, opened, its fields.

import { useId, useState, type ReactNode } from "react";
import { tokens } from "../builder/draft";
import { t } from "../i18n";
import { Icon } from "../ui";
import type { LoreEntry } from "./api";

export const entryName = (e: LoreEntry) => e.title.trim() || e.keys[0] || t("lore.entry.untitled");

/** Words as chips: Enter, a comma or leaving the field adds, the cross or Backspace removes. */
export function KeyChips({ label, help, words, onChange, spot }: { label: string; help: string; words: string[]; onChange: (words: string[]) => void; spot?: string }) {
  const [text, setText] = useState("");
  const id = useId();
  const add = (raw: string) => {
    const next = [...words];
    for (const w of raw.split(/[,\n]/)) {
      const word = w.trim();
      if (word && !next.includes(word)) next.push(word);
    }
    if (next.length !== words.length) onChange(next);
    setText("");
  };
  return (
    <div className="field" data-spot={spot}>
      <label className="field-label" htmlFor={id}>
        {label}
      </label>
      <span className="help" id={`${id}-help`}>
        {help}
      </span>
      <div className="tag-edit">
        {words.map((w) => (
          <span className="tag-chip on lb-chip" key={w}>
            <span>{w}</span>
            <button type="button" className="tag-x" aria-label={t("lore.entry.keys.remove", { name: w })} data-log-label="Stichwort entfernen" onClick={() => onChange(words.filter((x) => x !== w))}>
              <Icon name="close" small />
            </button>
          </span>
        ))}
        <input
          id={id}
          className="tag-input"
          value={text}
          maxLength={400}
          aria-describedby={`${id}-help`}
          placeholder={words.length ? t("lore.entry.keys.more") : t("lore.entry.keys.example")}
          enterKeyHint="done"
          autoComplete="off"
          // The comma is read from the text: phone keyboards do not name the key.
          onChange={(e) => (e.target.value.includes(",") ? add(e.target.value) : setText(e.target.value))}
          onPaste={(e) => {
            const pasted = e.clipboardData.getData("text");
            if (!/[,\n]/.test(pasted)) return;
            e.preventDefault();
            add(`${text}${pasted}`);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.nativeEvent.isComposing) {
              e.preventDefault();
              add(text);
            } else if (e.key === "Backspace" && text === "" && words.length > 0) {
              onChange(words.slice(0, -1));
            }
          }}
          onBlur={() => text.trim() && add(text)}
        />
      </div>
    </div>
  );
}

export function SwitchRow({ title, text, checked, onChange }: { title: ReactNode; text: ReactNode; checked: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="switch-row">
      <span className="sw-text">
        <b>{title}</b>
        <span>{text}</span>
      </span>
      <input type="checkbox" role="switch" className="switch" checked={checked} onChange={(e) => onChange(e.target.checked)} />
    </label>
  );
}

/** A whole number; what is typed counts once it is within the limits. */
export function NumberField({ label, help, value, min, max, onChange }: { label: string; help: string; value: number; min: number; max: number; onChange: (n: number) => void }) {
  const [text, setText] = useState<string | null>(null);
  return (
    <label className="field">
      <span className="field-label">{label}</span>
      <span className="help">{help}</span>
      <input
        className="input lb-num"
        type="number"
        inputMode="numeric"
        min={min}
        max={max}
        value={text ?? value}
        onChange={(e) => {
          setText(e.target.value);
          const n = Number(e.target.value);
          if (e.target.value !== "" && Number.isInteger(n) && n >= min && n <= max) onChange(n);
        }}
        onBlur={() => setText(null)}
      />
    </label>
  );
}

/** What an entry's row says under its title. */
function summary(e: LoreEntry): string {
  if (e.constant) return t("lore.entry.always");
  return e.keys.length ? e.keys.join(", ") : t("lore.entry.noKeys");
}

type RowProps = { entry: LoreEntry; open: boolean; onOpen: (open: boolean) => void; onChange: (patch: Partial<LoreEntry>) => void; onDelete: () => void };

export function EntryRow({ entry: e, open, onOpen, onChange, onDelete }: RowProps) {
  const id = useId();
  const size = tokens(e.content);
  return (
    <li className={`lb-entry${open ? " open" : ""}${e.enabled ? "" : " off"}`} data-entry={e.id}>
      <div className="lb-row">
        <button type="button" className="lb-toggle" aria-expanded={open} aria-controls={`${id}-fields`} data-log-label="Eintrag aufklappen" onClick={() => onOpen(!open)}>
          <Icon name="chevron" small />
          <span className="lb-text">
            <b>{entryName(e)}</b>
            <small>{summary(e)}</small>
          </span>
        </button>
        <input type="checkbox" role="switch" className="switch" checked={e.enabled} aria-label={t("lore.entry.on", { name: entryName(e) })} data-log-label="Eintrag benutzen" onChange={(x) => onChange({ enabled: x.target.checked })} />
      </div>
      {open && (
        <div className="lb-fields" id={`${id}-fields`}>
          <label className="field">
            <span className="field-label">{t("lore.entry.title")}</span>
            <input className="input" value={e.title} maxLength={200} placeholder={t("lore.entry.title.example")} data-entry-title onChange={(x) => onChange({ title: x.target.value })} />
          </label>
          <KeyChips label={t("lore.entry.keys")} help={t("lore.entry.keys.help")} words={e.keys} onChange={(keys) => onChange({ keys })} />
          <label className="field">
            <span className="field-label">{t("lore.entry.content")}</span>
            <textarea className="textarea lb-content" rows={5} value={e.content} placeholder={t("lore.entry.content.example")} onChange={(x) => onChange({ content: x.target.value })} />
            {size > 0 && <span className="help lb-size num">{t("lore.entry.tokens", { n: size })}</span>}
          </label>
          {!e.constant && e.keys.length === 0 && e.content.trim() !== "" && (
            <p className="lb-note" role="status">
              <Icon name="alert" small />
              {t("lore.entry.never")}
            </p>
          )}
          <SwitchRow title={t("lore.entry.constant")} text={t("lore.entry.constant.text")} checked={e.constant} onChange={(constant) => onChange({ constant })} />
          <details className="lb-more">
            <summary>
              <Icon name="chevron" small />
              {t("lore.entry.more")}
            </summary>
            <div className="lb-more-body">
              <KeyChips label={t("lore.entry.secondary")} help={t("lore.entry.secondary.help")} words={e.secondary} onChange={(secondary) => onChange({ secondary })} />
              <SwitchRow title={t("lore.entry.whole")} text={t("lore.entry.whole.text")} checked={e.whole_word} onChange={(whole_word) => onChange({ whole_word })} />
              <SwitchRow title={t("lore.entry.case")} text={t("lore.entry.case.text")} checked={e.case_sensitive} onChange={(case_sensitive) => onChange({ case_sensitive })} />
              <div className="pe-fields">
                <NumberField label={t("lore.entry.priority")} help={t("lore.entry.priority.help")} value={e.priority} min={-10000} max={10000} onChange={(priority) => onChange({ priority })} />
                <NumberField label={t("lore.entry.order")} help={t("lore.entry.order.help")} value={e.order} min={-10000} max={10000} onChange={(order) => onChange({ order })} />
              </div>
            </div>
          </details>
          <div className="btn-row">
            <button type="button" className="btn sm ghost" onClick={onDelete}>
              <Icon name="trash" small />
              {t("lore.entry.delete")}
            </button>
          </div>
        </div>
      )}
    </li>
  );
}

/** An entry to read only (the example, the book in a card). */
export function EntryView({ title, words, content, constant = false }: { title: string; words: string[]; content: string; constant?: boolean }) {
  return (
    <div className="lb-view">
      <b>{title}</b>
      <span className="lb-words">
        {constant && <span className="tag">{t("lore.entry.always")}</span>}
        {words.map((w) => (
          <span className="tag" key={w}>
            {w}
          </span>
        ))}
      </span>
      <p>{content}</p>
    </div>
  );
}


