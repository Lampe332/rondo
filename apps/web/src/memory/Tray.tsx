// What opens above the message field: the suggestions for your next message, and "Merken" (a
// message, or the part of it you selected, becomes a fact). Only one of them is open at a time.

import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { t } from "../i18n";
import { Icon } from "../ui";
import { openMemory } from "./open";
import { Refusal } from "./Refusal";
import { addFact, fault, type Fault, type Suggest } from "./store";
import "./memory.css";

const touch = () => window.matchMedia("(pointer: coarse)").matches;

/** The strip itself. Escape closes it, unless a menu, a window or an edited message needs the key. */
function Tray({ label, onClose, children }: { label: string; onClose: () => void; children: ReactNode }) {
  const root = useRef<HTMLElement>(null);
  const close = useRef(onClose);
  useEffect(() => {
    close.current = onClose;
  });
  useEffect(() => {
    // Capture: this strip was opened last, so it closes before the panel beside the chat does.
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || e.isComposing) return;
      const from = e.target as Element | null;
      if (!root.current?.contains(from)) {
        if (from?.closest?.(".msg-edit, .cv-panel, .find-bar") || document.querySelector('[role="menu"], [role="listbox"], [aria-modal="true"], dialog[open]')) return;
      }
      e.preventDefault();
      close.current();
    };
    document.addEventListener("keydown", onKey, true);
    return () => document.removeEventListener("keydown", onKey, true);
  }, []);
  return (
    <section className="mm-tray" aria-label={label} ref={root}>
      {children}
    </section>
  );
}

export function SuggestButton({ open, disabled, onToggle }: { open: boolean; disabled: boolean; onToggle: () => void }) {
  return (
    <button type="button" className="icon-btn mm-ask" onClick={onToggle} disabled={disabled} aria-expanded={open} aria-label={t("memory.suggest")} title={t("memory.suggest.title")}>
      <Icon name="idea" small />
    </button>
  );
}

/** Three cards; a tap puts the text into the message field, it is never sent from here. */
export function SuggestTray({ s, onPick, onClose }: { s: Suggest; onPick: (text: string) => void; onClose: () => void }) {
  const rollText = t(s.items.length > 0 ? "memory.suggest.again" : "memory.suggest.go");
  return (
    <Tray label={t("memory.suggest")} onClose={onClose}>
      <div className="mm-tray-head">
        <input
          className="input"
          value={s.hint}
          maxLength={200}
          enterKeyHint="go"
          aria-label={t("memory.suggest.hint")}
          placeholder={t("memory.suggest.hint.eg")}
          onChange={(e) => s.setHint(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
            e.preventDefault(); // the field sits in the message form: Enter must not send
            s.roll();
          }}
        />
        {s.running ? (
          <button type="button" className="btn sm solid" onClick={s.stop}>
            <Icon name="stop" small />
            {t("memory.stop")}
          </button>
        ) : (
          <button type="button" className="btn sm solid" onClick={s.roll} aria-label={rollText} title={rollText}>
            <Icon name="refresh" small />
            <span className="mm-roll-text">{rollText}</span>
          </button>
        )}
        <button type="button" className="icon-btn" onClick={onClose} aria-label={t("memory.suggest.close")} title={t("chat.closeEsc")}>
          <Icon name="close" small />
        </button>
      </div>
      {s.error && <Refusal key={s.error.code} fault={s.error} />}
      <span className="sr" role="status">
        {s.running ? t("memory.suggest.running") : s.items.length > 0 ? t("memory.suggest.ready", { n: s.items.length }) : ""}
      </span>
      {s.running ? (
        <div className="mm-cards" aria-hidden="true">
          {[0, 1, 2].map((i) => (
            <span className="mm-card mm-card-ph" key={i}>
              <span className="bar-ph" />
              <span className="bar-ph short" />
            </span>
          ))}
        </div>
      ) : (
        s.items.length > 0 && (
          <div className="mm-cards">
            {s.items.map((text, i) => (
              <button type="button" className="mm-card" key={`${i}:${text}`} onClick={() => onPick(text)}>
                {text}
              </button>
            ))}
          </div>
        )
      )}
    </Tray>
  );
}

// ---------- "Merken" ----------

/** The part of the message under `button` that is selected right now. */
export function selectedIn(button: Element): string {
  const sel = window.getSelection();
  const msg = button.closest("article");
  if (!sel || sel.isCollapsed || !msg || sel.rangeCount === 0) return "";
  const range = sel.getRangeAt(0);
  const inside = msg.contains(range.startContainer) && msg.contains(range.endContainer);
  return inside ? sel.toString().replace(/\s+/g, " ").trim() : "";
}

const SHORT = 160;

/** The start of a message as a short text to trim: whole sentences as far as they fit. */
export function shorten(content: string): string {
  const plain = content.replace(/\*+/g, "").replace(/\s+/g, " ").trim();
  if (plain.length <= SHORT) return plain;
  const head = plain.slice(0, SHORT);
  const end = Math.max(...[". ", "! ", "? ", "… ", ".“ ", "!“ ", "?“ ", '." ', '!" ', '?" '].map((s) => (head.lastIndexOf(s) < 0 ? -1 : head.lastIndexOf(s) + s.trimEnd().length)));
  return end > 30 ? head.slice(0, end) : head.slice(0, Math.max(head.lastIndexOf(" "), 1));
}

export type Remember = {
  /** The text being trimmed, null = closed. */
  text: string | null;
  saved: boolean;
  open: (text: string) => void;
  change: (text: string) => void;
  markSaved: () => void;
  close: () => void;
};

export function useRemember(chatId: number | undefined): Remember {
  const [state, setState] = useState<{ text: string | null; saved: boolean }>({ text: null, saved: false });
  const { text, saved } = state;
  const close = useCallback(() => setState({ text: null, saved: false }), []);
  const open = useCallback((text: string) => setState({ text, saved: false }), []);
  useEffect(close, [chatId, close]);
  useEffect(() => {
    if (!saved) return;
    const timer = window.setTimeout(close, 6000);
    return () => window.clearTimeout(timer);
  }, [saved, close]);
  return {
    text,
    saved,
    open,
    close,
    change: (text) => setState({ text, saved: false }),
    markSaved: () => setState({ text: null, saved: true }),
  };
}

export function RememberTray({ r, chatId, name, onClose }: { r: Remember; chatId: number; name: string | null; onClose: () => void }) {
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<Fault | null>(null);
  const area = useRef<HTMLTextAreaElement>(null);
  const editing = r.text !== null;
  useEffect(() => {
    const el = area.current;
    if (!editing || !el || touch()) return;
    el.focus();
    el.setSelectionRange(el.value.length, el.value.length);
  }, [editing]);
  const save = () => {
    const text = (r.text ?? "").trim();
    if (!text || saving) return;
    setSaving(true);
    setError(null);
    addFact(chatId, text)
      .then(r.markSaved, (e) => setError(fault(e)))
      .finally(() => setSaving(false));
  };
  if (r.saved)
    return (
      <Tray label={t("memory.remember")} onClose={onClose}>
        <p className="mm-saved" role="status">
          <Icon name="check" small />
          <span>{name === null ? t("memory.remember.saved.group") : t("memory.remember.saved", { name })}</span>
          <button
            type="button"
            className="btn sm ghost"
            onClick={() => {
              onClose();
              openMemory(chatId);
            }}
          >
            {t("memory.open")}
          </button>
        </p>
      </Tray>
    );
  return (
    <Tray label={t("memory.remember")} onClose={onClose}>
      <label className="mm-remember">
        <span>{name === null ? t("memory.remember.ask.group") : t("memory.remember.ask", { name })}</span>
        <textarea
          ref={area}
          className="textarea mm-grow"
          rows={2}
          value={r.text ?? ""}
          onChange={(e) => r.change(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
            e.preventDefault();
            save();
          }}
        />
      </label>
      {error && <Refusal key={error.code} fault={error} />}
      <div className="btn-row mm-end">
        <button type="button" className="btn sm ghost" onClick={onClose}>
          {t("memory.cancel")}
        </button>
        <button type="button" className="btn sm primary" disabled={saving || !r.text?.trim()} onClick={save}>
          {t("memory.remember.save")}
        </button>
      </div>
    </Tray>
  );
}
