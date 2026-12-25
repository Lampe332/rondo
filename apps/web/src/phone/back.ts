// The back key of a phone or tablet closes what lies over the page (a menu, a window, the chat's
// panel, the search in a chat) instead of leaving the page under it. Every open layer gets a step
// in the browser's history without an address of its own: `phStep` counts them. Taking a step back
// closes the topmost layer; closing a layer by its own button takes its step out again.
// "Mehr" (More.tsx) and the quick actions (Palette.tsx) keep steps of their own and are left out,
// and so is the tour, which only its own buttons end.

/** The layers from the top down. Within one kind the last in the page lies on top. */
const LAYERS = [
  '[role="menu"]',
  "dialog[open]:not(.ph-sheet, .tu)",
  '[data-form="phone"] .cc.open',
  ".cv-panel",
  ".find-bar",
];
/** A menu item that opens a window replaces one layer by another: that is no change. */
const SETTLE_MS = 60;
/** How long a layer may take to close before it counts as one that stays. */
const STAYS_MS = 400;

const layers = () => LAYERS.flatMap((s) => [...document.querySelectorAll<HTMLElement>(s)].reverse());
const steps = () => Number(history.state?.phStep ?? 0);
const touchForm = () => document.documentElement.dataset.form !== "desktop";

let timer = 0;
/** Our own history.go() is under way: the popstate it causes closes nothing. */
let leaving = false;

function sync() {
  timer = 0;
  if (leaving || !touchForm()) return;
  // Their step lies on top of ours; when it goes, popstate comes by here.
  if (history.state?.phSheet || history.state?.cmdStep) return;
  const open = layers().length;
  const have = steps();
  if (open > have) {
    for (let n = have + 1; n <= open; n++) history.pushState({ ...history.state, phStep: n }, "");
  } else if (open < have) {
    leaving = true;
    history.go(open - have);
  }
}

function later(ms = SETTLE_MS) {
  if (timer) clearTimeout(timer);
  timer = window.setTimeout(sync, ms);
}

function close(layer: HTMLElement) {
  if (layer instanceof HTMLDialogElement) {
    // Like the Escape key: the window may refuse (something is being saved) or slide out by itself.
    if (layer.dispatchEvent(new Event("cancel", { cancelable: true })) && layer.open) layer.close();
    return;
  }
  const inside = layer.contains(document.activeElement) ? document.activeElement! : layer;
  const from = layer.matches(".find-bar") ? (layer.querySelector("input") ?? layer) : layer.matches('[role="menu"]') ? inside : document;
  from.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
}

function onPop() {
  if (leaving) {
    leaving = false;
    later();
    return;
  }
  if (!touchForm()) return;
  const open = layers();
  if (open.length > steps() && !history.state?.phSheet && !history.state?.cmdStep) close(open[0]!);
  // A layer that stayed gets its step back; a step whose layer is long gone is skipped.
  later(open.length > steps() ? STAYS_MS : SETTLE_MS);
}

window.addEventListener("popstate", onPop);
new MutationObserver(() => {
  if (!timer) later();
}).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ["open", "class"] });
