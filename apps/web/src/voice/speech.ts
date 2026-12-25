// What is said aloud of a message: its sentences in order, each either speech ("say") or narration
// ("tell"), with its place in the text. Works on a text that is still being written too: then only
// sentences that are complete come back, and a later call with more text gives the same ones again.

export type Kind = "say" | "tell";
/** `start`/`end`: place in the text passed in. `text`: what is spoken, without any marks. */
export type Sentence = { start: number; end: number; kind: Kind; text: string };

/** The same pairs of quotation marks Prose sets as speech. */
const QUOTED = /"[^"\n]+"|„[^“”"\n]+[“”"]|“[^”"\n]+[”"]|«[^»\n]+»|»[^«\n]+«/g;
const QUOTE_OPEN = /["„“«»][^"“”«»\n]*$/;
const ANY_QUOTE = /["„“”«»]/;
const STARRED = /\*+[^*\n]+\*+/g;
const STAR_OPEN = /\*[^*\n]+$/;
/** A message without quotation marks that opens with a starred action: the stars are the narration, the rest is said. */
const STAR_STYLE = /^\s*\*(?!\*)(?:[^*\s]+\s+){2,}[^*\s]/;

/** Dots that do not end a sentence (German, English, Spanish, Russian). */
const SHORT = new Set(
  "bzw ca dr evtl ggf hr fr inkl nr prof sog st str tel usw vgl zb mr mrs ms jr sr vs etc sra dra ud uds pág núm им ул стр руб тыс млн".split(" "),
);

/** Chromium drops an utterance after about 15 seconds: longer sentences are said in parts. */
export const maxChars = (rate: number) => Math.max(90, Math.min(220, Math.round(180 * rate)));

/** The text as it is spoken: no Markdown, no stars, no dots of an ellipsis, no emoji. */
export function clean(s: string): string {
  return s
    .replace(/!\[[^\]]*\]\([^)]*\)/g, " ")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/https?:\/\/\S+/g, " ")
    .replace(/<[^>\n]{1,40}>/g, " ")
    .replace(/^\s*(?:#{1,6}|>|[-+*])\s+/, "")
    .replace(/[*`~#|\\"„“”«»]/g, "")
    .replace(/_+/g, " ")
    .replace(/[\p{Extended_Pictographic}\u{FE0F}\u{200D}]/gu, "")
    .replace(/\s*(?:…|\.{2,})+\s*(?=[\p{L}\p{N}])/gu, ", ")
    .replace(/…|\.{2,}/g, "")
    .replace(/\s+/g, " ")
    .replace(/^[\s,;:.!?)\]–—-]+/, "")
    .trim();
}

const spoken = (s: string) => /[\p{L}\p{N}]/u.test(s);

type Run = { start: number; end: number; kind: Kind; closed: boolean };

/** A line cut into speech and narration. `closed`: nothing can be added to the run any more. */
function runs(line: string, stars: boolean, lineDone: boolean): Run[] {
  const out: Run[] = [];
  const inner: Kind = stars ? "tell" : "say";
  const outer: Kind = stars ? "say" : "tell";
  let at = 0;
  for (const m of line.matchAll(stars ? STARRED : QUOTED)) {
    if (m.index > at) out.push({ start: at, end: m.index, kind: outer, closed: true });
    out.push({ start: m.index, end: m.index + m[0].length, kind: inner, closed: true });
    at = m.index + m[0].length;
  }
  const open = (stars ? STAR_OPEN : QUOTE_OPEN).exec(line.slice(at));
  if (open) {
    if (open.index > 0) out.push({ start: at, end: at + open.index, kind: outer, closed: true });
    out.push({ start: at + open.index, end: line.length, kind: inner, closed: lineDone });
  } else if (at < line.length) {
    out.push({ start: at, end: line.length, kind: outer, closed: lineDone });
  }
  return out;
}

/** Where the sentence that starts at `from` ends, or -1 while that cannot be told yet. */
function sentenceEnd(s: string, from: number, closed: boolean): number {
  const ends = /[.!?…]+[*"”“»«)\]'’]*(?=\s|$)/g;
  ends.lastIndex = from;
  for (let m = ends.exec(s); m; m = ends.exec(s)) {
    const end = m.index + m[0].length;
    const next = /\S/.exec(s.slice(end));
    if (!next) return closed || (/[!?]/.test(m[0]) && end < s.length) ? end : -1;
    if (/[!?]/.test(m[0])) return end;
    if (/^\p{Ll}/u.test(next[0])) continue;
    const word = /[\p{L}\p{N}]+$/u.exec(s.slice(from, m.index))?.[0].toLowerCase() ?? "";
    if (/^\.(?!\.)/.test(m[0]) && (/^(\p{L}|\d{1,2})$/u.test(word) || SHORT.has(word))) continue;
    return end;
  }
  return closed ? s.length : -1;
}

/** A place to breathe within the first `max` characters: after a comma, else between two words. */
function breath(s: string, from: number, max: number): number {
  const part = s.slice(from, from + max);
  const comma = Math.max(...[", ", "; ", ": ", " – ", " — "].map((c) => part.lastIndexOf(c) + c.length - 1));
  if (comma > max * 0.3) return from + comma;
  const space = part.lastIndexOf(" ");
  return from + (space > 0 ? space : max);
}

/** The sentences of `text` from `from` on. While `done` is false the text is still being written. */
export function sentences(text: string, { done, from = 0, max = maxChars(1) }: { done: boolean; from?: number; max?: number }): Sentence[] {
  const out: Sentence[] = [];
  const stars = !ANY_QUOTE.test(text) && STAR_STYLE.test(text);
  let base = from > 0 ? text.lastIndexOf("\n", from - 1) + 1 : 0;
  while (base < text.length) {
    const nl = text.indexOf("\n", base);
    const line = text.slice(base, nl < 0 ? text.length : nl);
    for (const run of runs(line, stars, done || nl >= 0)) {
      const s = line.slice(run.start, run.end);
      let at = 0;
      while (at < s.length) {
        let end = sentenceEnd(s, at, run.closed);
        if ((end < 0 ? s.length : end) - at > max) end = breath(s, at, max);
        if (end < 0) break;
        const said = clean(s.slice(at, end));
        const start = base + run.start + at;
        if (start >= from && spoken(said)) out.push({ start, end: base + run.start + end, kind: run.kind, text: said });
        at = end;
      }
    }
    if (nl < 0) break;
    base = nl + 1;
  }
  return out;
}

/** Where reading goes on when a finished text is written further: behind it, or at the start of a
 *  last sentence that was left open. */
export function resumeAt(text: string): number {
  if (/[.!?…][*"”“»«)\]'’]*\s*$/.test(text)) return text.length;
  return sentences(text, { done: true }).at(-1)?.start ?? 0;
}
