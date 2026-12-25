// The panel of a chat: "Gedächtnis", "Weltwissen", "Aussehen" and "Vorlesen" as tabs of one place.
// Beside the chat on wide screens, over it on narrow ones, a sheet from below on a phone (chat.css).
// What a tab shows is its own component; this one owns the frame, the tabs, Escape and the focus.

import { useEffect, useLayoutEffect, useRef, type KeyboardEvent as ReactKeyboardEvent, type ReactNode } from "react";
import { t } from "../i18n";
import { Icon } from "../ui";
import { PANEL_TABS, type PanelTab } from "./panel";

const label = (tab: PanelTab) =>
  tab === "memory" ? t("chat.panel.tab.memory") : tab === "lore" ? t("chat.panel.tab.lore") : tab === "look" ? t("chat.panel.tab.look") : t("chat.panel.tab.voice");

type Props = { tab: PanelTab; onTab: (tab: PanelTab) => void; onClose: () => void; children: ReactNode };

export function SidePanel({ tab, onTab, onClose, children }: Props) {
  const root = useRef<HTMLElement>(null);
  const tabs = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);

  // The focus goes to the open tab, and back to the button when the panel closes under it.
  useLayoutEffect(() => {
    const el = root.current;
    const back = document.activeElement as HTMLElement | null;
    tabs.current?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus({ preventScroll: true });
    return () => {
      if (el?.contains(document.activeElement) && back && back !== document.body && back.isConnected) back.focus({ preventScroll: true });
    };
  }, []);

  // Fields inside use Escape first (they prevent the default), as do menus and strips above it.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || e.isComposing) return;
      e.preventDefault();
      onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);

  // Every tab starts at its top, and its label stays in view where the row scrolls.
  useLayoutEffect(() => {
    if (body.current) body.current.scrollTop = 0;
    const row = tabs.current;
    const on = row?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (row && on) row.scrollLeft = on.offsetLeft - (row.clientWidth - on.offsetWidth) / 2;
  }, [tab]);

  const onKey = (e: ReactKeyboardEvent) => {
    const at = PANEL_TABS.indexOf(tab);
    const n = PANEL_TABS.length;
    const to = e.key === "ArrowRight" ? (at + 1) % n : e.key === "ArrowLeft" ? (at + n - 1) % n : e.key === "Home" ? 0 : e.key === "End" ? n - 1 : -1;
    if (to < 0) return;
    e.preventDefault();
    onTab(PANEL_TABS[to]);
    tabs.current?.querySelectorAll<HTMLElement>('[role="tab"]')[to]?.focus({ preventScroll: true });
  };

  return (
    <aside className="cv-panel" role="dialog" aria-label={t("chat.panel.title")} ref={root}>
      <header className="cv-panel-head">
        <div className="cv-tabs" role="tablist" aria-label={t("chat.panel.title")} ref={tabs} onKeyDown={onKey}>
          {PANEL_TABS.map((k) => (
            <button key={k} type="button" role="tab" id={`cv-tab-${k}`} aria-selected={k === tab} aria-controls="cv-panel-body" tabIndex={k === tab ? 0 : -1} onClick={() => onTab(k)}>
              {label(k)}
            </button>
          ))}
        </div>
        <button type="button" className="icon-btn" onClick={onClose} aria-label={t("chat.panel.close")} title={t("chat.closeEsc")}>
          <Icon name="close" small />
        </button>
      </header>
      <div className="cv-panel-body" role="tabpanel" id="cv-panel-body" aria-labelledby={`cv-tab-${tab}`} ref={body}>
        {children}
      </div>
    </aside>
  );
}
