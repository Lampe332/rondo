// What GET /stats answers, and how days become the bars of a chart.

import { useEffect, useState } from "react";
import { api, errorText } from "../api";
import { dateFormat } from "../i18n/format";

export type UsageDay = { day: string; messages: number; words: number };
export type Usage = {
  totals: { messages: number; yours: number; replies: number; words: number; chats: number; characters: number; days_active: number; streak: number };
  /** Every day of the range, days without a message included. */
  days: UsageDay[];
  /** Most messages first. */
  characters: { id: number; name: string; messages: number; words: number; last_at: number }[];
  /** Most replies first; `name` null: written before the app noted the model. */
  models: { name: string | null; replies: number; tok_s_median: number | null; cache_pct: number | null }[];
  /** Messages per hour of the day, 0 to 23. */
  hours: number[];
  /** Only days with a measured reply. */
  speed: { day: string; tok_s_median: number }[];
  longest: { chat_id: number; title: string; messages: number } | null;
};

/** Days back from today; 0 is everything. */
export const RANGES = [7, 30, 90, 0] as const;
export type Range = (typeof RANGES)[number];

const KEY = "rp-stats-days";

export function storedRange(): Range {
  try {
    const kept = localStorage.getItem(KEY);
    return RANGES.find((r) => String(r) === kept) ?? 30;
  } catch {
    return 30;
  }
}

export function storeRange(range: Range) {
  try {
    localStorage.setItem(KEY, String(range));
  } catch {
    // Without storage the choice lasts as long as the page.
  }
}

type Loaded = { usage: Usage | null; range: Range | null; error: string };

/** The figures of a range. `version` changes when there may be new ones; the old figures stay until
 *  the new ones are there. */
export function useUsage(range: Range, version: number) {
  const [state, setState] = useState<Loaded>({ usage: null, range: null, error: "" });
  const [tries, setTries] = useState(0);
  useEffect(() => {
    let stale = false;
    api<Usage>(`/stats?days=${range}`).then(
      (usage) => !stale && setState({ usage, range, error: "" }),
      (e: unknown) => !stale && setState((s) => ({ ...s, error: errorText(e) })),
    );
    return () => {
      stale = true;
    };
  }, [range, version, tries]);
  const retry = () => {
    setState((s) => ({ ...s, error: "" }));
    setTries((n) => n + 1);
  };
  return { usage: state.usage, shown: state.range, error: state.error, busy: state.range !== range && !state.error, retry };
}

export const dateOf = (day: string) => {
  const [y, m, d] = day.split("-").map(Number);
  return new Date(y, m - 1, d);
};

export type Unit = "day" | "week" | "month";

/** One bar must stay wide enough to see and to hit: narrow charts and long ranges show weeks or months. */
export function unitFor(days: number, width: number): Unit {
  const room = Math.max(1, (width - 44) / 5);
  return days <= room ? "day" : days / 7 <= room ? "week" : "month";
}

export type Bucket = { key: string; from: Date; days: UsageDay[] };

const keyOf = (date: Date, unit: Unit) => {
  if (unit === "month") return `${date.getFullYear()}-${date.getMonth()}`;
  if (unit === "day") return date.toDateString();
  return new Date(date.getFullYear(), date.getMonth(), date.getDate() - ((date.getDay() + 6) % 7)).toDateString();
};

/** The days of a range in days, weeks (from Monday) or months, oldest first. */
export function buckets(days: UsageDay[], unit: Unit): Bucket[] {
  const out: Bucket[] = [];
  for (const d of days) {
    const from = dateOf(d.day);
    const key = keyOf(from, unit);
    const last = out.at(-1);
    if (last?.key === key) last.days.push(d);
    else out.push({ key, from, days: [d] });
  }
  return out;
}

const thisYear = (d: Date) => d.getFullYear() === new Date().getFullYear();

/** "3. Dez.", with the year if it is not this one. */
export const shortDate = (d: Date) => dateFormat(thisYear(d) ? { day: "numeric", month: "short" } : { day: "numeric", month: "short", year: "numeric" }).format(d);
export const longDate = (d: Date) => dateFormat({ weekday: "long", day: "numeric", month: "long", ...(thisYear(d) ? {} : { year: "numeric" }) }).format(d);
export const monthOf = (d: Date) => dateFormat({ month: "long", year: "numeric" }).format(d);
export const shortMonth = (d: Date) => dateFormat({ month: "short", year: "2-digit" }).format(d);

export const median = (values: number[]) => {
  const v = [...values].sort((a, b) => a - b);
  const mid = v.length >> 1;
  return v.length % 2 ? v[mid] : (v[mid - 1] + v[mid]) / 2;
};
