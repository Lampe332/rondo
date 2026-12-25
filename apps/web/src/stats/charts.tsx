// The charts of the statistics page: columns or a line over equal steps, drawn in real pixels so
// that lines stay sharp at every width. The figure under the pointer or the arrow keys is named in a
// tooltip; screen readers get the same figures as a table.

import { useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { t } from "../i18n";
import { num } from "../i18n/format";

/** The size of the box around a chart; the height counts where the box fills its panel. */
export function useSize<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [width, setWidth] = useState(0);
  const [height, setHeight] = useState(0);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const read = () => {
      setWidth(Math.floor(el.clientWidth));
      setHeight(Math.floor(el.clientHeight));
    };
    read();
    const ro = new ResizeObserver(read);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, width, height] as const;
}

export type Point = {
  /** Heads the tooltip and the row of the table. */
  label: string;
  /** Under the axis, where there is room. */
  tick: string;
  /** null: nothing measured. */
  value: number | null;
  /** The value in words, "12 Nachrichten". */
  text: string;
};

type PlotProps = {
  kind: "columns" | "line";
  points: Point[];
  width: number;
  height: number;
  /** What the chart shows, for screen readers. */
  name: string;
  /** Heads of the table's two columns. */
  heads: [string, string];
  /** Labelled steps are counted from the newest point, or from the first one. */
  from: "end" | "start";
  /** How many points may lie between two labels. */
  steps?: number[];
};

const TOP = 10;
const BOTTOM = 26;
const STEPS = [1, 2, 3, 4, 5, 6, 7, 10, 14, 21, 28, 42, 56];

/** Round axis values from 0 to at least `max`. */
function axis(max: number): number[] {
  const rough = Math.max(max, 1) / 3;
  const power = 10 ** Math.floor(Math.log10(rough));
  const step = Math.max(1, ([1, 2, 2.5, 5, 10].find((s) => s * power >= rough) ?? 10) * power);
  const whole = Number.isInteger(step) ? step : Math.ceil(step);
  return Array.from({ length: Math.ceil(Math.max(max, 1) / whole) + 1 }, (_, i) => i * whole);
}

export function Plot({ kind, points, width, height, name, heads, from, steps = STEPS }: PlotProps) {
  const [at, setAt] = useState<number | null>(null);
  const measured = points.flatMap((p, i) => (p.value === null ? [] : [i]));
  const ticks = axis(Math.max(0, ...points.map((p) => p.value ?? 0)));
  const top = ticks[ticks.length - 1];
  const left = 12 + Math.max(...ticks.map((v) => num(v).length)) * 7;
  const right = kind === "line" ? 8 : 0;
  const slot = Math.max(0, width - left - right) / Math.max(1, points.length);
  const x = (i: number) => left + slot * (i + 0.5);
  const y = (v: number) => TOP + (height - TOP - BOTTOM) * (1 - v / top);
  const base = y(0);

  const room = Math.max(...points.map((p) => p.tick.length), 1) * 6.6 + 18;
  const every = steps.find((s) => s * slot >= room) ?? Math.ceil(room / Math.max(slot, 0.1));
  const labelled = points.map((_, i) => i).filter((i) => (from === "end" ? points.length - 1 - i : i) % every === 0);

  const nearest = (i: number) => measured.reduce((best, m) => (Math.abs(m - i) < Math.abs(best - i) ? m : best), measured[0]);
  // The points may have changed since the pointer came.
  const on = at !== null && at < points.length && points[at].value !== null ? at : null;

  const point = (e: PointerEvent<HTMLDivElement>) => {
    const px = e.clientX - e.currentTarget.getBoundingClientRect().left;
    const i = Math.min(points.length - 1, Math.max(0, Math.floor((px - left) / slot)));
    if (measured.length) setAt(nearest(i));
  };
  const key = (e: KeyboardEvent) => {
    const now = on === null ? measured.length - 1 : measured.indexOf(on);
    const to = { ArrowLeft: now - 1, ArrowRight: now + 1, Home: 0, End: measured.length - 1 }[e.key];
    if (e.key === "Escape") setAt(null);
    if (to === undefined || !measured.length) return;
    e.preventDefault();
    setAt(measured[Math.min(measured.length - 1, Math.max(0, to))]);
  };

  const bar = Math.max(1, Math.min(24, slot - 2));
  const column = (i: number, v: number) => {
    // A small value next to a large one still shows.
    const h = Math.max(v > 0 ? 2 : 0, base - y(v));
    const r = Math.min(4, bar / 2, h);
    const l = x(i) - bar / 2;
    return `M${l} ${base}V${base - h + r}q0 ${-r} ${r} ${-r}h${bar - 2 * r}q${r} 0 ${r} ${r}V${base}Z`;
  };
  const line = measured.map((i, n) => `${n ? "L" : "M"}${x(i)} ${y(points[i].value ?? 0)}`).join("");
  const dots = measured.length === 1 || slot >= 22 ? measured : measured.slice(-1);

  return (
    <div
      className="st-plot"
      role="group"
      tabIndex={0}
      aria-label={t("stats.chart.aria", { name })}
      style={{ height }}
      onPointerMove={point}
      onPointerDown={point}
      onPointerLeave={(e) => e.pointerType !== "touch" && setAt(null)}
      onFocus={(e) => e.currentTarget.matches(":focus-visible") && on === null && setAt(measured.at(-1) ?? null)}
      onBlur={() => setAt(null)}
      onKeyDown={key}
    >
      {width > 0 && (
        <svg width={width} height={height} aria-hidden="true">
          {ticks.map((v) => (
            <g key={v}>
              <line className={v === 0 ? "st-base" : "st-grid"} x1={left} x2={width} y1={Math.round(y(v)) + 0.5} y2={Math.round(y(v)) + 0.5} />
              <text x={left - 8} y={y(v) + 4} textAnchor="end">
                {num(v)}
              </text>
            </g>
          ))}
          {labelled.map((i) => {
            const half = (points[i].tick.length * 6.6) / 2;
            const end = x(i) + half > width;
            return (
              <text key={i} x={end ? width : Math.max(x(i), half)} y={height - 6} textAnchor={end ? "end" : "middle"}>
                {points[i].tick}
              </text>
            );
          })}
          {kind === "columns" ? (
            points.map((p, i) => p.value !== null && <path key={i} className={`st-column ${on !== null && on !== i ? "st-back" : ""}`} d={column(i, p.value)} />)
          ) : (
            <>
              {measured.length > 1 && <path className="st-area" d={`${line}L${x(measured[measured.length - 1])} ${base}L${x(measured[0])} ${base}Z`} />}
              {on !== null && <line className="st-cross" x1={x(on)} x2={x(on)} y1={TOP} y2={base} />}
              <path className="st-line" d={line} />
              {(on === null ? dots : [...dots.filter((i) => i !== on), on]).map((i) => (
                <circle key={i} className="st-dot" cx={x(i)} cy={y(points[i].value ?? 0)} r={i === on ? 6 : 5} />
              ))}
            </>
          )}
        </svg>
      )}
      <div className="st-tip-place" role="status">
        {on !== null && (
          <div className="st-tip" data-side={x(on) < width * 0.3 ? "start" : x(on) > width * 0.7 ? "end" : "middle"} style={{ left: x(on), bottom: Math.min(height - y(points[on].value ?? 0) + 12, height - 40) }}>
            <b className="num">{points[on].text}</b>
            <span>{points[on].label}</span>
          </div>
        )}
      </div>
      <div className="sr">
        <table>
          <caption>{name}</caption>
          <thead>
            <tr>
              <th scope="col">{heads[0]}</th>
              <th scope="col">{heads[1]}</th>
            </tr>
          </thead>
          <tbody>
            {measured.map((i) => (
              <tr key={i}>
                <th scope="row">{points[i].label}</th>
                <td>{points[i].text}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
