// The statistics page (`#/stats`): how much was played, with whom, when, and how fast each model writes.

import { useState, type ReactNode } from "react";
import { when, type CharInfo, type Library } from "../api";
import { t } from "../i18n";
import { num, numberFormat } from "../i18n/format";
import { Icon, Portrait } from "../ui";
import { Plot, useSize, type Point } from "./charts";
import { buckets, dateOf, longDate, median, monthOf, RANGES, shortDate, shortMonth, storedRange, storeRange, unitFor, useUsage, type Bucket, type Range, type Unit, type Usage } from "./data";
import "./stats.css";

/** A usual page of a novel. */
const WORDS_PER_PAGE = 250;
/** Characters and models listed before "show all". */
const FEW = 8;

const speedOf = (v: number) => numberFormat({ minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(v);
const hour = (h: number) => `${h}:00`;

export function Stats({ library }: { library: Library | null }) {
  const [range, setRange] = useState<Range>(storedRange);
  const { usage, shown, error, busy, retry } = useUsage(range, library?.stats.messages ?? 0);
  const choose = (r: Range) => {
    setRange(r);
    storeRange(r);
  };
  const never = !!usage && usage.totals.messages === 0 && (shown === 0 || library?.stats.messages === 0);
  const first = usage && usage.totals.messages > 0 ? usage.days[0] : undefined;

  return (
    <div className="view">
      <div className="page st-page">
        <div className="title-row">
          <h1>{t("stats.title")}</h1>
          {first && !error && <span className="sub">{t("stats.since", { date: shortDate(dateOf(first.day)) })}</span>}
          {!never && (
            <div className="actions">
              <div className="seg" role="group" aria-label={t("stats.range")}>
                {RANGES.map((r) => (
                  <button key={r} type="button" aria-pressed={range === r} onClick={() => choose(r)}>
                    {r === 0 ? t("stats.range.all") : t("stats.range.days", { n: r })}
                  </button>
                ))}
              </div>
            </div>
          )}
        </div>
        {error ? (
          <div className="empty" role="alert">
            <p>{t("stats.error")}</p>
            <p className="muted">{error}</p>
            <button type="button" className="btn" onClick={retry}>
              {t("stats.retry")}
            </button>
          </div>
        ) : !usage ? (
          <p className="empty-line" aria-busy="true">
            {t("stats.loading")}
          </p>
        ) : never ? (
          <Never hasCharacters={!!library?.characters.length} />
        ) : (
          <div className="st-body" data-busy={busy || undefined} aria-busy={busy}>
            {usage.totals.messages === 0 ? (
              <div className="empty">
                <p>{t("stats.quiet")}</p>
                <p className="muted">{t("stats.quiet.text")}</p>
                <button type="button" className="btn" onClick={() => choose(0)}>
                  {t("stats.quiet.all")}
                </button>
              </div>
            ) : (
              <Figures usage={usage} library={library} />
            )}
          </div>
        )}
      </div>
    </div>
  );
}

function Never({ hasCharacters }: { hasCharacters: boolean }) {
  return (
    <div className="empty st-never">
      <p>{t("stats.never")}</p>
      <p className="muted">{t("stats.never.text")}</p>
      <ul className="st-coming">
        <li>
          <Icon name="chart" />
          {t("stats.never.days")}
        </li>
        <li>
          <Icon name="users" />
          {t("stats.never.characters")}
        </li>
        <li>
          <Icon name="bolt" />
          {t("stats.never.speed")}
        </li>
      </ul>
      <div className="st-go">
        <a className="btn primary" href={hasCharacters ? "#/chars" : "#/import"}>
          {t(hasCharacters ? "stats.never.pick" : "stats.never.import")}
        </a>
        {!hasCharacters && (
          <a className="btn" href="#/chars/new">
            {t("stats.never.build")}
          </a>
        )}
      </div>
    </div>
  );
}

function Figures({ usage, library }: { usage: Usage; library: Library | null }) {
  const { totals } = usage;
  const pages = Math.round(totals.words / WORDS_PER_PAGE);
  return (
    <>
      <dl className="st-totals">
        <Total name={t("stats.messages")} value={totals.messages} note={t("stats.messages.note", { yours: totals.yours, replies: totals.replies })} />
        <Total name={t("stats.words")} value={totals.words} note={pages > 1 ? t("stats.words.note", { n: pages }) : undefined} />
        <Total name={t("stats.daysActive")} value={totals.days_active} note={t("stats.daysActive.note", { n: usage.days.length })} />
        <Total name={t("stats.streak")} value={totals.streak} note={totals.streak ? t("stats.streak.note", { n: totals.streak }) : t("stats.streak.none")} />
        <Total name={t("stats.chats")} value={totals.chats} note={t("stats.chats.note", { n: totals.characters })} />
      </dl>
      <Course usage={usage} />
      <div className="st-two">
        <Characters usage={usage} library={library} />
        <div className="st-stack">
          <Hours hours={usage.hours} />
          {usage.longest && (
            <Panel title={t("stats.longest")}>
              <a className="st-longest" href={`#/chat/${usage.longest.chat_id}`}>
                <b>{usage.longest.title}</b>
                <span className="num">{t("stats.n.messages", { n: usage.longest.messages })}</span>
                <Icon name="chevron" />
              </a>
            </Panel>
          )}
        </div>
      </div>
      <Speed usage={usage} />
    </>
  );
}

function Total({ name, value, note }: { name: string; value: number; note?: string }) {
  return (
    <div>
      <dt>{name}</dt>
      <dd>
        <b>{num(value)}</b>
        {note && <span className="num">{note}</span>}
      </dd>
    </div>
  );
}

function Panel({ title, note, side, children }: { title: string; note?: string; side?: ReactNode; children: ReactNode }) {
  return (
    <section className="st-panel">
      <header>
        <div>
          <h2>{title}</h2>
          {note && <p>{note}</p>}
        </div>
        {side}
      </header>
      {children}
    </section>
  );
}

const bucketLabel = (b: Bucket, unit: Unit) => (unit === "day" ? longDate(b.from) : unit === "week" ? t("stats.weekOf", { date: shortDate(b.from) }) : monthOf(b.from));
const bucketTick = (b: Bucket, unit: Unit) => (unit === "month" ? shortMonth(b.from) : shortDate(b.from));
const unitName = (unit: Unit) => t(unit === "day" ? "stats.per.day" : unit === "week" ? "stats.per.week" : "stats.per.month");

function Course({ usage }: { usage: Usage }) {
  const [what, setWhat] = useState<"messages" | "words">("messages");
  const [ref, width] = useSize<HTMLDivElement>();
  const unit = unitFor(usage.days.length, width);
  const points: Point[] = buckets(usage.days, unit).map((b) => {
    const value = b.days.reduce((sum, d) => sum + d[what], 0);
    return { label: bucketLabel(b, unit), tick: bucketTick(b, unit), value, text: t(what === "messages" ? "stats.n.messages" : "stats.n.words", { n: value }) };
  });
  const name = t(what === "messages" ? "stats.messages" : "stats.words");
  return (
    <Panel
      title={t("stats.course")}
      note={t("stats.course.note", { what: name, per: unitName(unit) })}
      side={
        <div className="seg st-seg" role="group" aria-label={t("stats.course.what")}>
          {(["messages", "words"] as const).map((w) => (
            <button key={w} type="button" aria-pressed={what === w} onClick={() => setWhat(w)}>
              {t(w === "messages" ? "stats.messages" : "stats.words")}
            </button>
          ))}
        </div>
      }
    >
      <div ref={ref}>
        <Plot kind="columns" points={points} width={width} height={240} name={`${name} ${unitName(unit)}`} heads={[t("stats.head.time"), name]} from="end" />
      </div>
    </Panel>
  );
}

function Hours({ hours }: { hours: number[] }) {
  const [ref, width, height] = useSize<HTMLDivElement>();
  const peak = hours.indexOf(Math.max(...hours));
  const points: Point[] = hours.map((value, h) => ({ label: t("stats.hours.span", { from: hour(h), to: hour(h + 1) }), tick: hour(h), value, text: t("stats.n.messages", { n: value }) }));
  return (
    <Panel title={t("stats.hours")} note={t("stats.hours.peak", { from: hour(peak), to: hour(peak + 1) })}>
      <div className="st-fill" ref={ref}>
        <Plot kind="columns" points={points} width={width} height={height} name={t("stats.hours")} heads={[t("stats.head.time"), t("stats.messages")]} from="start" steps={[2, 3, 4, 6, 12]} />
      </div>
    </Panel>
  );
}

/** A character that the library does not hold (yet) shows its initial. */
const face = (library: Library | null, id: number, name: string): Pick<CharInfo, "id" | "name" | "has_avatar" | "avatar_rev" | "avatar_pos"> =>
  library?.characters.find((c) => c.id === id) ?? { id, name, has_avatar: false, avatar_rev: 0, avatar_pos: [50, 50] };

function Characters({ usage, library }: { usage: Usage; library: Library | null }) {
  const [all, setAll] = useState(false);
  const list = usage.characters;
  const most = list[0]?.messages ?? 1;
  return (
    <Panel title={t("stats.characters")} note={t("stats.characters.note")}>
      <ol className="st-rank">
        {(all ? list : list.slice(0, FEW)).map((c) => (
          <li key={c.id}>
            <a href={`#/char/${c.id}/chats`}>
              <Portrait who={face(library, c.id, c.name)} className="st-face" />
              <span className="st-who">
                <b>{c.name}</b>
                <span>{t("stats.lastAt", { when: when(c.last_at) })}</span>
              </span>
              <span className="st-amount num">
                <b>{num(c.messages)}</b>
                <span>{t("stats.n.words", { n: c.words })}</span>
              </span>
              <span className="st-track" aria-hidden="true">
                <i style={{ width: `${(c.messages / most) * 100}%` }} />
              </span>
            </a>
          </li>
        ))}
      </ol>
      {list.length > FEW && (
        <button type="button" className="btn sm st-more" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? t("stats.less") : t("stats.all", { n: list.length })}
        </button>
      )}
    </Panel>
  );
}

function Speed({ usage }: { usage: Usage }) {
  const [ref, width, height] = useSize<HTMLDivElement>();
  if (usage.speed.length === 0)
    return (
      <Panel title={t("stats.speed")}>
        <p className="st-none">{t("stats.speed.none")}</p>
      </Panel>
    );
  const best = Math.max(...usage.models.map((m) => m.tok_s_median ?? 0), 1);
  const unit = unitFor(usage.days.length, width);
  const speeds = new Map(usage.speed.map((s) => [s.day, s.tok_s_median]));
  const points: Point[] = buckets(usage.days, unit).map((b) => {
    const measured = b.days.flatMap((d) => speeds.get(d.day) ?? []);
    const value = measured.length ? median(measured) : null;
    return { label: bucketLabel(b, unit), tick: bucketTick(b, unit), value, text: value === null ? "" : t("stats.tokS", { v: speedOf(value) }) };
  });
  return (
    <div className="st-two">
      <Panel title={t("stats.speed")} note={t("stats.speed.note")}>
        <ul className="st-rank st-models">
          {usage.models.map((m) => (
            <li key={m.name ?? ""}>
              <span className="st-who">
                <b>{m.name ?? t("stats.model.unknown")}</b>
                <span className="num">
                  {t("stats.n.replies", { n: m.replies })}
                  {m.cache_pct !== null && `, ${t("stats.cached", { pct: num(Math.round(m.cache_pct)) })}`}
                </span>
              </span>
              <span className="st-amount num">
                <b>{m.tok_s_median === null ? t("stats.unmeasured") : speedOf(m.tok_s_median)}</b>
                {m.tok_s_median !== null && <span>{t("stats.tokS.unit")}</span>}
              </span>
              <span className="st-track" aria-hidden="true">
                <i style={{ width: `${((m.tok_s_median ?? 0) / best) * 100}%` }} />
              </span>
            </li>
          ))}
        </ul>
        <p className="st-foot">{t("stats.cached.help")}</p>
      </Panel>
      <Panel title={t("stats.speedCourse")} note={t("stats.speedCourse.note", { per: unitName(unit) })}>
        <div className="st-fill" ref={ref}>
          <Plot kind="line" points={points} width={width} height={height} name={t("stats.speedCourse")} heads={[t("stats.head.time"), t("stats.tokS.unit")]} from="end" />
        </div>
      </Panel>
    </div>
  );
}
