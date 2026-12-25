// Marks the sentence being said in its message. The browser paints the mark over the text
// (CSS Custom Highlights), so no element is added and nothing moves. A browser without it shows none.

import { reading, subscribeReading } from "./player";

const NAME = "vo-now";
const can = "highlights" in CSS && typeof Highlight === "function";
let seen: { article: Element; observer: MutationObserver } | null = null;

/** The marks and spaces the page draws differently from the text. */
const skipped = (c: string) => c === "*" || c === "`" || /\s/.test(c);
const packed = (s: string) => [...s].filter((c) => !skipped(c)).join("");

function find(prose: Element, text: string, at: { start: number; end: number }): Range | null {
  let all = "";
  const places: [Text, number][] = [];
  const walk = document.createTreeWalker(prose, NodeFilter.SHOW_TEXT);
  for (let n = walk.nextNode() as Text | null; n; n = walk.nextNode() as Text | null) {
    for (let i = 0; i < n.data.length; i++) {
      if (skipped(n.data[i])) continue;
      all += n.data[i];
      places.push([n, i]);
    }
  }
  const what = packed(text.slice(at.start, at.end));
  if (!what) return null;
  const guess = packed(text.slice(0, at.start)).length;
  const from = all.startsWith(what, guess) ? guess : all.indexOf(what);
  if (from < 0) return null;
  const [a, ai] = places[from];
  const [b, bi] = places[from + what.length - 1];
  const range = new Range();
  range.setStart(a, ai);
  range.setEnd(b, bi + 1);
  return range;
}

function paint() {
  const { id, at, text } = reading();
  const article = typeof id === "number" && at ? document.querySelector(`[data-msg="${id}"]`) : null;
  if (seen && seen.article !== article) {
    seen.observer.disconnect();
    seen = null;
  }
  const prose = article?.querySelector(".prose");
  const range = prose && at ? find(prose, text, at) : null;
  if (range) CSS.highlights.set(NAME, new Highlight(range));
  else CSS.highlights.delete(NAME);
  if (article && !seen) {
    // The text is drawn anew while it is written: the mark follows.
    const observer = new MutationObserver(paint);
    observer.observe(article, { childList: true, characterData: true, subtree: true });
    seen = { article, observer };
  }
}

if (can) subscribeReading(paint);
