// "Show me the memory of this chat": Ctrl+K, the start page and the hint in the chat's bar ask for
// it, the chat view opens its panel once that chat is on screen (as jump.ts does for messages).

let pending: number | null = null;
const EVENT = "rp-memory-open";

/** Opens the chat, if it is not on screen yet, and its memory panel. */
export function openMemory(chatId: number) {
  pending = chatId;
  if (location.hash !== `#/chat/${chatId}`) location.hash = `#/chat/${chatId}`;
  window.dispatchEvent(new Event(EVENT));
}

/** Whether the panel of this chat was asked for; true only once per request. */
export function takeMemoryRequest(chatId: number): boolean {
  if (pending !== chatId) return false;
  pending = null;
  return true;
}

export function onMemoryRequest(fn: () => void): () => void {
  window.addEventListener(EVENT, fn);
  return () => window.removeEventListener(EVENT, fn);
}
