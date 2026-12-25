// The one panel beside a chat: which tab it shows, whether it is open, and who may ask for a tab.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { onMemoryRequest, takeMemoryRequest } from "../memory/open";
import { onVoicePanelRequest } from "../voice/store";

export const PANEL_TABS = ["memory", "lore", "look", "voice"] as const;
export type PanelTab = (typeof PANEL_TABS)[number];

const KEY = "rp-chat-panel";
const isTab = (v: unknown): v is PanelTab => PANEL_TABS.includes(v as PanelTab);

/** The tab that was open last, on this device. */
function lastTab(): PanelTab {
  try {
    const v = localStorage.getItem(KEY);
    return isTab(v) ? v : "memory";
  } catch {
    return "memory"; // storage blocked
  }
}

export type ChatPanel = {
  /** The tab on screen, null = closed. */
  tab: PanelTab | null;
  /** Opens this tab, or switches to it. */
  show: (tab: PanelTab) => void;
  /** Opens the tab used last, or closes the panel. */
  toggle: () => void;
  close: () => void;
};

export function useChatPanel(chatId: number | undefined): ChatPanel {
  const [tab, setTab] = useState<PanelTab | null>(null);
  const show = useCallback((next: PanelTab) => {
    try {
      localStorage.setItem(KEY, next);
    } catch {
      /* storage blocked: the tab is not remembered */
    }
    setTab(next);
  }, []);
  const close = useCallback(() => setTab(null), []);
  const toggle = useCallback(() => setTab((now) => (now === null ? lastTab() : null)), []);

  // Another chat starts with the panel closed, unless it was opened for its memory.
  const last = useRef(chatId);
  useEffect(() => {
    if (last.current !== chatId) setTab(null);
    last.current = chatId;
    if (chatId === undefined) return;
    const take = () => takeMemoryRequest(chatId) && show("memory");
    take();
    const offMemory = onMemoryRequest(take);
    const offVoice = onVoicePanelRequest(() => show("voice"));
    return () => {
      offMemory();
      offVoice();
    };
  }, [chatId, show]);

  return useMemo(() => ({ tab, show, toggle, close }), [tab, show, toggle, close]);
}
