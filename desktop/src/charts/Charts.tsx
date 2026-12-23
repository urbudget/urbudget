import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { compactMoney, compactMoneyBy, heatLevels, linear, monthTick, niceTicks, spanTicks, squarify } from "./scale";
import { activeFormat, monthName } from "../format";
import { list, ltr, monthNames, rtlRun, t, tc, weekdayNames } from "../i18n";
import { textWidth } from "../ui/columns";
import { useChanged } from "../ui/page";
import { ConcealedChart, useMasked } from "../ui/privacy";

// Hand-written SVG charts. Marks follow the data-viz method: bars at most 24px wide
// with a 4px rounded data end, 2px surface gaps between stacked segments and slices, 2px lines,
// end dots of r=4 with a 2px surface ring, hairline solid grid, text in text colours,
// and a hover/focus tooltip on every mark. Colours are CSS custom properties.

export type PointSelection = { selected: string | null; onSelect: (key: string | null) => void };

/** Keep previews local. Native vertical panning cancels the pointer, a horizontal
 * drag commits just its last key. A click is also available to assistive tech. */
function useScrub(keys: string[], selection: PointSelection | undefined, hit: (x: number) => number, preview: (index: number | null) => void) {
  const drag = useRef<{ x: number; y: number; cancelled: boolean } | null>(null);
  const index = (e: React.PointerEvent<SVGSVGElement>) => Math.max(0, Math.min(keys.length - 1, hit(e.clientX - e.currentTarget.getBoundingClientRect().left)));
  if (!selection) return {};
  return {
    style: { touchAction: "pan-y" },
    onPointerDown(e: React.PointerEvent<SVGSVGElement>) {
      if (e.button !== 0) return;
      drag.current = { x: e.clientX, y: e.clientY, cancelled: false };
      e.currentTarget.setPointerCapture?.(e.pointerId);
      preview(index(e));
    },
    onPointerMoveCapture(e: React.PointerEvent<SVGSVGElement>) {
      const d = drag.current;
      if (!d) return;
      if (Math.abs(d.y - e.clientY) > Math.max(8, Math.abs(d.x - e.clientX))) d.cancelled = true;
      preview(d.cancelled ? null : index(e));
    },
    onPointerCancel() { drag.current = null; preview(null); },
    onPointerUp(e: React.PointerEvent<SVGSVGElement>) {
      if (drag.current && !drag.current.cancelled && keys.length) selection.onSelect(keys[index(e)]);
      drag.current = null;
      preview(null);
    },
  };
}

/** Whether the pin was already on a point before this render: moving it then glides, where a
 * first pin simply appears. It stays true while the pin stays, so a render mid-glide keeps it. */
function useGlide(pinned: number) {
  const last = useRef(-1);
  const glide = pinned >= 0 && last.current >= 0;
  useEffect(() => {
    last.current = pinned;
  });
  return glide;
}

export type Series = { key: string; label: string; color: string; values: number[] };
type Format = (cents: number) => string;
/** An x-axis label for a key (a month by default), or null to leave that position blank. */
type Tick = (key: string, i: number) => string | null;
const PAD = { top: 26, right: 16, bottom: 26, left: 52 };
const BAR = 24,
  GAP = 2,
  RADIUS = 4;
const monthTitle = (m: string) => monthName(m);

function useWidth(fallback = 720) {
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(fallback);
  const [height, setHeight] = useState(0);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => {
      setWidth(el.clientWidth || fallback);
      setHeight(el.clientHeight);
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [fallback]);
  return [ref, width, height] as const;
}

/** A bar with a rounded data end and a square base. `up`: the data end is at the top. */
function barPath(x: number, y: number, w: number, h: number, up: boolean, rounded: boolean) {
  if (h <= 0) return "";
  const r = rounded ? Math.min(RADIUS, w / 2, h) : 0;
  return up
    ? `M${x},${y + h}V${y + r}Q${x},${y} ${x + r},${y}H${x + w - r}Q${x + w},${y} ${x + w},${y + r}V${y + h}Z`
    : `M${x},${y}V${y + h - r}Q${x},${y + h} ${x + r},${y + h}H${x + w - r}Q${x + w},${y + h} ${x + w},${y + h - r}V${y}Z`;
}

export type TooltipRow = { label: string; value: string; color?: string; line?: boolean };
function Tooltip({ x, y, width, title, rows }: { x: number; y: number; width: number; title: string; rows: TooltipRow[] }) {
  const flip = x > width - 200;
  return (
    <div className="chart-tooltip" role="status" style={{ left: flip ? undefined : x + 12, right: flip ? width - x + 12 : undefined, top: Math.max(0, y) }}>
      <div className="chart-tooltip-title">{title}</div>
      {rows.map((r) => (
        <div key={r.label} className="chart-tooltip-row">
          {r.color && <i className={r.line ? "key-line" : "key-box"} style={{ background: r.color }} />}
          {r.value && <strong>{r.value}</strong>}
          <span>{r.label}</span>
        </div>
      ))}
    </div>
  );
}

/** Legend keys mirror the marks: boxes for bars, short lines for lines (dashed for dashed lines). */
export function Legend({ items }: { items: { key?: string; label: string; color: string; line?: boolean; dashed?: boolean; visible?: boolean; toggle?: () => void }[] }) {
  return (
    <ul className="chart-legend">
      {items.map((i) => {
        const content = <>
          <i
            className={i.line ? `key-line${i.dashed ? " dashed" : ""}` : "key-box"}
            style={i.dashed ? { color: i.color } : { background: i.color }}
          />
          {i.label}
        </>;
        return <li key={i.key ?? i.label}>
          {i.toggle ? <button type="button" aria-pressed={i.visible} onClick={i.toggle}>{content}</button> : content}
        </li>;
      })}
    </ul>
  );
}

/** X labels that never crowd: each needs ~44px from the last one drawn. */
function xLabels(keys: string[], x: (i: number) => number, tick?: Tick) {
  const out: { key: string; x: number; text: string }[] = [];
  let last = -Infinity;
  keys.forEach((k, i) => {
    const text = tick ? tick(k, i) : monthTick(k, out[out.length - 1]?.key);
    if (text === null || x(i) - last < 44) return;
    out.push({ key: k, x: x(i), text });
    last = x(i);
  });
  return out;
}

function Axes({
  ticks,
  y,
  width,
  keys,
  x,
  tick,
  axisFormat = compactMoney,
  money = axisFormat === compactMoney,
}: {
  ticks: number[];
  y: (v: number) => number;
  width: number;
  keys: string[];
  x: (i: number) => number;
  tick?: Tick;
  axisFormat?: (v: number) => string;
  /** The axis counts money, so the currency is named over it. */
  money?: boolean;
}) {
  return (
    <g className="chart-axes" aria-hidden>
      {money && activeFormat().number.symbol !== "none" && (
        <text x={PAD.left - 8} y={10} textAnchor="end">{activeFormat().currency}</text>
      )}
      {ticks.map((t) => (
        <g key={t}>
          <line x1={PAD.left} x2={width - PAD.right} y1={y(t)} y2={y(t)} className={t === 0 ? "baseline" : "grid"} />
          <text x={PAD.left - 8} y={y(t)} dy="0.32em" textAnchor="end">
            {axisFormat(t)}
          </text>
        </g>
      ))}
      {xLabels(keys, x, tick).map((l) => (
        <text key={l.key} x={l.x} y={y(ticks[0]) + 18} textAnchor="middle">
          {l.text}
        </text>
      ))}
    </g>
  );
}

/**
 * Columns by month (or any keys): one series, stacked series (positives stack up, negatives
 * down) or `grouped` series side by side, with an optional overlay line (same units, same axis)
 * and an optional average rule.
 */
/**
 * While amounts are hidden (privacy.ts) a chart of them is kept off the page whole, its room kept:
 * columns and lines against an axis would still give the figures away, labels masked or not.
 */
export function ColumnChart(props: Parameters<typeof ColumnChartView>[0]) {
  return useMasked() ? <ConcealedChart height={props.height ?? 240} /> : <ColumnChartView {...props} />;
}

function ColumnChartView({
  months,
  series,
  line,
  average,
  grouped = false,
  height: least = 240,
  fill = false,
  label,
  format,
  tick,
  title = monthTitle,
  footer,
  total = true,
  selection,
}: {
  selection?: PointSelection;
  months: string[];
  series: Series[];
  line?: { label: string; color: string; values: (number | null)[]; dashed?: boolean };
  average?: { label: string; value: number };
  grouped?: boolean;
  height?: number;
  /** Grow to the room its panel gives it (at least `height`), beside a taller panel. */
  fill?: boolean;
  label: string;
  format: Format;
  tick?: Tick;
  title?: (key: string) => string;
  footer?: ReactNode;
  /** False leaves the Total row out of the tooltip, where the series never share a month. */
  total?: boolean;
}) {
  const [ref, width, room] = useWidth();
  const height = fill ? Math.max(least, room) : least;
  const [pointed, setHover] = useState<number | null>(null);
  // The pinned month stays marked; the pointer previews another without replacing it.
  const pinned = months.indexOf(selection?.selected ?? "");
  const glide = useGlide(pinned);
  const hover = pointed !== null && pointed < months.length ? pointed : null;
  const plot = { w: Math.max(10, width - PAD.left - PAD.right), h: height - PAD.top - PAD.bottom };
  const ups = months.map((_, i) =>
    grouped ? Math.max(0, ...series.map((s) => s.values[i] ?? 0)) : series.reduce((n, s) => n + Math.max(0, s.values[i] ?? 0), 0),
  );
  const downs = months.map((_, i) =>
    grouped ? Math.min(0, ...series.map((s) => s.values[i] ?? 0)) : series.reduce((n, s) => n + Math.min(0, s.values[i] ?? 0), 0),
  );
  const lineValues = (line?.values ?? []).filter((v): v is number => v !== null);
  const ticks = niceTicks(Math.min(0, ...downs, ...lineValues), Math.max(0, ...ups, ...lineValues, average?.value ?? 0));
  const y = linear([ticks[0], ticks[ticks.length - 1]], [PAD.top + plot.h, PAD.top]);
  const band = plot.w / Math.max(1, months.length);
  const x = (i: number) => PAD.left + band * (i + 0.5);
  const scrub = useScrub(months, selection, (px) => Math.floor((px - PAD.left) / band), setHover);
  const barWidth = Math.min(BAR, Math.max(2, band * 0.62));
  const n = Math.max(1, series.length);
  const groupWidth = Math.min(band * 0.8, n * BAR + (n - 1) * GAP);
  const each = Math.max(2, (groupWidth - (n - 1) * GAP) / n);
  const columns = months.map((m, i) => {
    if (grouped) {
      const parts = series.flatMap((s, k) => {
        const v = s.values[i] ?? 0;
        if (!v) return [];
        const left = x(i) - groupWidth / 2 + k * (each + GAP);
        const size = Math.abs(y(v) - y(0));
        const path = v > 0 ? barPath(left, y(v), each, size, true, true) : barPath(left, y(0), each, size, false, true);
        return [{ key: s.key, color: s.color, path }];
      });
      return { month: m, parts };
    }
    let top = y(0),
      bottom = y(0);
    const stacked = series.filter((s) => (s.values[i] ?? 0) !== 0);
    const lastUp = [...stacked].reverse().find((s) => s.values[i] > 0);
    const lastDown = [...stacked].reverse().find((s) => s.values[i] < 0);
    const parts = stacked.map((s) => {
      const v = s.values[i];
      const size = Math.abs(y(v) - y(0));
      if (v > 0) {
        const yTop = top - size;
        const path = barPath(x(i) - barWidth / 2, yTop, barWidth, size - (top !== y(0) ? GAP : 0), true, s === lastUp);
        top = yTop;
        return { key: s.key, color: s.color, path };
      }
      const path = barPath(x(i) - barWidth / 2, bottom + (bottom !== y(0) ? GAP : 0), barWidth, size - (bottom !== y(0) ? GAP : 0), false, s === lastDown);
      bottom += size;
      return { key: s.key, color: s.color, path };
    });
    return { month: m, parts };
  });
  const linePath =
    line &&
    line.values
      .map((v, i) => (v === null ? null : `${x(i)},${y(v)}`))
      .reduce((d, p, i, all) => (p === null ? d : `${d}${i === 0 || all[i - 1] === null ? "M" : "L"}${p}`), "");
  const lastLine = line ? line.values.reduce<number>((last, v, i) => (v === null ? last : i), -1) : -1;
  const rows = (i: number): TooltipRow[] => [
    ...series.filter((s) => s.values[i]).map((s) => ({ label: s.label, value: format(s.values[i]), color: s.color })),
    ...(total && series.length > 1 && !grouped ? [{ label: t("Total"), value: format(series.reduce((n, s) => n + (s.values[i] ?? 0), 0)) }] : []),
    ...(line && line.values[i] !== null ? [{ label: line.label, value: format(line.values[i]!), color: line.color, line: true }] : []),
  ];
  return (
    <div className={`chart${fill ? " fill" : ""}`} ref={ref} style={fill ? { minHeight: least } : undefined}>
      <svg {...scrub} width={width} height={height} role={selection ? "group" : "img"} aria-label={label}>
        <Axes ticks={ticks} y={y} width={width} keys={months} x={x} tick={tick} />
        {pinned >= 0 && (
          <g className={`chart-pin${glide ? " glide" : ""}`} style={{ transform: `translateX(${x(pinned) - band / 2}px)` }}>
            <rect className="chart-pin-band" x={0} y={PAD.top} width={band} height={plot.h} />
            <rect className="chart-pin-mark" x={Math.max(0, band / 2 - 8)} y={PAD.top + plot.h - 2} width={Math.min(16, band)} height={2} rx={1} />
          </g>
        )}
        {hover !== null && hover !== pinned && (
          <rect className="chart-hover" x={x(hover) - band / 2} y={PAD.top} width={band} height={plot.h} />
        )}
        {columns.map((c) => c.parts.map((p) => <path key={`${c.month}-${p.key}`} d={p.path} fill={p.color} />))}
        {average && (
          <g className="chart-average">
            <line x1={PAD.left} x2={width - PAD.right} y1={y(average.value)} y2={y(average.value)} />
            {/* Its figure over the plot, beside a key for the line: on the line it would cover the columns. */}
            <line x1={width - PAD.right - 14} x2={width - PAD.right} y1={6.5} y2={6.5} />
            <text x={width - PAD.right - 20} y={10} textAnchor="end">
              {rtlRun(`${average.label} ${format(average.value)}`)}
            </text>
          </g>
        )}
        {linePath && (
          <g>
            <path strokeDasharray={line?.dashed ? "6 4" : undefined} d={linePath} fill="none" stroke={line!.color} strokeWidth={2} strokeLinejoin="round" strokeLinecap="round" />
            {lastLine >= 0 && (
              <circle cx={x(lastLine)} cy={y(line!.values[lastLine]!)} r={4} fill={line!.color} className="chart-dot" />
            )}
          </g>
        )}
        {months.map((m, i) => (
          <rect
            key={m}
            role={selection ? "button" : undefined}
            aria-pressed={selection ? pinned === i : undefined}
            onClick={(e) => { if (e.detail === 0) selection?.onSelect(m); }}
            onKeyDown={(e) => {
              if (!selection) return;
              if (e.key === "Enter" || e.key === " ") selection.onSelect(m);
              else if (e.key === "Escape") {
                // Escape lets go of the pin first; with nothing pinned it reaches the dialog or page.
                if (pinned < 0) return;
                selection.onSelect(null);
                e.stopPropagation();
              } else if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
                const next = Math.max(0, Math.min(months.length - 1, i + (e.key === "ArrowRight" ? 1 : -1)));
                e.currentTarget.ownerSVGElement?.querySelectorAll<SVGRectElement>(".chart-hit")[next]?.focus();
                selection.onSelect(months[next]);
              } else return;
              e.preventDefault();
            }}
            className="chart-hit"
            x={x(i) - band / 2}
            y={PAD.top}
            width={band}
            height={plot.h}
            tabIndex={0}
            aria-label={t("{label}: {value}", { label: title(m), value: list(rows(i).map((r) => `${r.label} ${r.value}`)) })}
            onPointerEnter={() => setHover(i)}
            onPointerLeave={() => setHover(null)}
            onFocus={() => setHover(i)}
            onBlur={() => setHover(null)}
          />
        ))}
      </svg>
      {hover !== null && <Tooltip x={x(hover)} y={PAD.top} width={width} title={title(months[hover])} rows={rows(hover)} />}
      {footer}
    </div>
  );
}

/**
 * A small picture of how something went, for a card: columns (side by side for two series) or
 * lines, drawn like the full charts' marks with no axes, labels or tooltips. The figures it
 * stands for are in the card's text, so it is hidden from screen readers.
 */
export function Spark({
  series,
  kind,
  height = 56,
  selected = -1,
}: {
  selected?: number;
  series: { color: string; values: number[] }[];
  kind: "columns" | "lines";
  height?: number;
}) {
  const [ref, width] = useWidth(240);
  // As ColumnChart and LinesChart: while amounts are hidden the card's chart is concealed (its
  // figures are masked, and columns or a line would still give them away), its room kept, and it
  // says so as the phones' cards do.
  const masked = useMasked();
  if (masked) return <ConcealedChart height={height} />;
  const count = Math.max(0, ...series.map((s) => s.values.length));
  const all = series.flatMap((s) => s.values);
  // Columns stand on zero; a line is fitted to its values, so a small change still shows.
  const low = kind === "columns" ? Math.min(0, ...all) : Math.min(...all),
    high = kind === "columns" ? Math.max(0, ...all) : Math.max(...all);
  const y = linear([low, high === low ? low + 1 : high], [height - 5, 5]);
  const band = width / Math.max(1, count);
  const each = Math.max(2, Math.min(14, (band * 0.7 - (series.length - 1) * GAP) / Math.max(1, series.length)));
  const group = series.length * each + (series.length - 1) * GAP;
  const x = (i: number) => (kind === "columns" ? band * (i + 0.5) : count < 2 ? width / 2 : 5 + ((width - 10) * i) / (count - 1));
  return (
    <div className="chart spark" ref={ref} aria-hidden>
      <svg width={width} height={height}>
        {selected >= 0 && selected < count && (
          <line x1={x(selected)} x2={x(selected)} y1={0} y2={height} stroke="currentColor" opacity={0.45} />
        )}
        {count > 0 &&
          series.map((s, k) =>
            kind === "columns" ? (
              s.values.map((v, i) => {
                const size = Math.abs(y(v) - y(0));
                const left = x(i) - group / 2 + k * (each + GAP);
                return <path key={`${k}-${i}`} opacity={selected >= 0 && i !== selected ? 0.55 : 1} fill={s.color} d={v > 0 ? barPath(left, y(v), each, size, true, true) : barPath(left, y(0), each, size, false, true)} />;
              })
            ) : (
              <g key={k}>
                <path
                  d={s.values.map((v, i) => `${i ? "L" : "M"}${x(i)},${y(v)}`).join("")}
                  fill="none"
                  stroke={s.color}
                  strokeWidth={2}
                  strokeLinejoin="round"
                  strokeLinecap="round"
                />
                {selected >= 0 && selected < s.values.length && <circle cx={x(selected)} cy={y(s.values[selected])} r={4} fill={s.color} className="chart-dot" />}
                {s.values.length > 0 && <circle cx={x(s.values.length - 1)} cy={y(s.values[s.values.length - 1])} r={3} fill={s.color} className="chart-dot" />}
              </g>
            ),
          )}
      </svg>
    </div>
  );
}

export type LineSeries = {
  key: string;
  label: string;
  color: string;
  values: (number | null)[];
  dashed?: boolean;
  /** The colour of the line where it runs under zero, when that differs (a loss beside a gain). */
  below?: string;
};

/**
 * Lines over months (or days): 2px lines on one axis that includes zero, a crosshair tooltip
 * listing every series, and end labels when there are few enough lines to label directly.
 * Focus the chart and use ←/→ to step through the points.
 */
/** As ColumnChart: concealed while amounts are hidden, unless `amounts` is false (a rate, days). */
export function LinesChart(props: Parameters<typeof LinesChartView>[0] & { amounts?: boolean }) {
  const { amounts = !props.axisFormat || props.axisFormat === compactMoney, ...rest } = props;
  const masked = useMasked();
  return masked && amounts ? <ConcealedChart height={props.height ?? 240} /> : <LinesChartView {...rest} />;
}

function LinesChartView({
  keys,
  series,
  label,
  format,
  axisFormat = compactMoney,
  height = 240,
  tick,
  title = monthTitle,
  wash = series.length === 1,
  zero = true,
  least = 1,
  ends: labelEnds = true,
  more,
  selection,
}: {
  selection?: PointSelection;
  keys: string[];
  series: LineSeries[];
  label: string;
  format: (v: number) => string;
  axisFormat?: (v: number) => string;
  height?: number;
  tick?: Tick;
  title?: (key: string) => string;
  /** A 10% fill under a single line; "fade" fills under every solid line, fading away from it. */
  wash?: boolean | "fade";
  /** False fits the axis to the values (see `spanTicks`) instead of starting it at zero. */
  zero?: boolean;
  /** The least the axis reaches above zero, in the values' own unit: a cent for money, 0.01 for a rate. */
  least?: number;
  /** False leaves the lines' ends unlabelled, where the figure is already beside the chart. */
  ends?: boolean;
  /** More rows for a point's tooltip, under the series' own. */
  more?: (i: number) => TooltipRow[];
}) {
  const [ref, width] = useWidth();
  const [pointed, setHover] = useState<number | null>(null);
  // The point under the pointer, unless the chart has since been given fewer points than that
  // (another period chosen, or new figures, while it was pointed at).
  // As ColumnChart's: the pin stays marked while the pointer previews another point.
  const pinned = keys.indexOf(selection?.selected ?? "");
  const glide = useGlide(pinned);
  const hover = pointed !== null && pointed >= 0 && pointed < keys.length ? pointed : null;
  const uid = useId().replace(/[^a-zA-Z0-9]/g, "");
  const plot = { w: Math.max(10, width - PAD.left - PAD.right), h: height - PAD.top - PAD.bottom };
  const known = series.flatMap((s) => s.values.filter((v): v is number => v !== null));
  const ticks = zero || !known.length ? niceTicks(Math.min(0, ...known), Math.max(least, ...known)) : spanTicks(Math.min(...known), Math.max(...known));
  const y = linear([ticks[0], ticks[ticks.length - 1]], [PAD.top + plot.h, PAD.top]);
  // Where the washes stand: on zero, or on the axis's nearest edge when zero is off it.
  const base = y(Math.min(Math.max(0, ticks[0]), ticks[ticks.length - 1]));
  const colourAt = (s: LineSeries, v: number) => (s.below && v < 0 ? s.below : s.color);
  // Labels a step apart need the decimals to differ by: 1.8M and 1.82M, not 1.8M twice.
  const fitted = !zero && axisFormat === compactMoney && ticks.length > 1;
  const step = plot.w / Math.max(1, keys.length - 1);
  const x = (i: number) => PAD.left + (keys.length === 1 ? plot.w / 2 : step * i);
  const lastOf = (s: LineSeries) => s.values.reduce<number>((n, v, i) => (v === null ? n : i), -1);
  // End labels for up to four lines, nudged apart so they never overlap.
  const ends = series
    .map((s) => ({ s, i: lastOf(s) }))
    .filter((e) => e.i >= 0)
    .map((e) => ({ ...e, y: y(e.s.values[e.i]!) - 10 }))
    .sort((a, b) => a.y - b.y);
  for (let k = 1; k < ends.length; k++) ends[k].y = Math.max(ends[k].y, ends[k - 1].y + 14);
  const rows = (i: number): TooltipRow[] =>
    series
      .filter((s) => s.values[i] !== null && s.values[i] !== undefined)
      .map((s): TooltipRow => ({ label: s.label, value: format(s.values[i]!), color: colourAt(s, s.values[i]!), line: true }))
      .concat(more?.(i) ?? []);
  const scrub = useScrub(keys, selection, (px) => Math.round((px - PAD.left) / Math.max(1, step)), setHover);
  const keyStep = (e: KeyboardEvent) => {
    if (selection && e.key === "Escape") {
      // As the columns': let go of the pin first, and only then reach the dialog or page.
      if (pinned < 0) return;
      selection.onSelect(null);
      e.stopPropagation();
      e.preventDefault();
      return;
    }
    if (selection && (e.key === "Enter" || e.key === " ")) {
      selection.onSelect(keys[pointed ?? pinned] ?? null);
      e.preventDefault();
      return;
    }
    const last = keys.length - 1;
    const moves: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1 };
    if (e.key in moves) {
      const next = Math.min(last, Math.max(0, (hover ?? (pinned >= 0 ? pinned : last)) + moves[e.key]));
      setHover(next);
      if (pinned >= 0) selection?.onSelect(keys[next]);
    }
    else if (e.key === "Home") setHover(0);
    else if (e.key === "End") setHover(last);
    else return;
    e.preventDefault();
  };
  return (
    <div className="chart" ref={ref}>
      <svg
        width={width}
        height={height}
        role="img"
        aria-label={label}
        tabIndex={0}
        className="chart-focus"
        {...scrub}
        onKeyDown={keyStep}
        onFocus={() => setHover((h) => h ?? (pinned >= 0 ? pinned : keys.length - 1))}
        onBlur={() => setHover(null)}
        onPointerMove={(e) => {
          const bounds = e.currentTarget.getBoundingClientRect();
          const i = Math.round((e.clientX - bounds.left - PAD.left) / Math.max(step, 1));
          setHover(Math.min(keys.length - 1, Math.max(0, i)));
        }}
        onPointerLeave={() => setHover(null)}
      >
        <Axes
          ticks={ticks}
          y={y}
          width={width}
          keys={keys}
          x={x}
          tick={tick}
          axisFormat={fitted ? compactMoneyBy(ticks[1] - ticks[0]) : axisFormat}
          money={axisFormat === compactMoney}
        />
        <defs>
          {/* The plot above the washes' base and under it, for a line that changes colour there. */}
          <clipPath id={`${uid}-over`}>
            <rect x={0} y={0} width={width} height={Math.max(0, base)} />
          </clipPath>
          <clipPath id={`${uid}-under`}>
            <rect x={0} y={base} width={width} height={Math.max(0, height - base)} />
          </clipPath>
          {wash === "fade" &&
            series.map((s, n) => (
              <g key={s.key}>
                <linearGradient id={`${uid}-${n}-over`} gradientUnits="userSpaceOnUse" x1={0} x2={0} y1={PAD.top} y2={base}>
                  <stop offset={0} style={{ stopColor: s.color, stopOpacity: 0.26 }} />
                  <stop offset={1} style={{ stopColor: s.color, stopOpacity: 0.02 }} />
                </linearGradient>
                <linearGradient id={`${uid}-${n}-under`} gradientUnits="userSpaceOnUse" x1={0} x2={0} y1={base} y2={PAD.top + plot.h}>
                  <stop offset={0} style={{ stopColor: s.below ?? s.color, stopOpacity: 0.02 }} />
                  <stop offset={1} style={{ stopColor: s.below ?? s.color, stopOpacity: 0.26 }} />
                </linearGradient>
              </g>
            ))}
        </defs>
        {series.map((s, n) => {
          const segments: { i: number; v: number }[][] = [];
          s.values.forEach((v, i) => {
            if (v === null) return;
            if (i === 0 || s.values[i - 1] === null) segments.push([]);
            segments[segments.length - 1].push({ i, v });
          });
          return segments.map((seg, k) => {
            const d = seg.map((p, j) => `${j ? "L" : "M"}${x(p.i)},${y(p.v)}`).join("");
            const area = `${d}L${x(seg[seg.length - 1].i)},${base}L${x(seg[0].i)},${base}Z`;
            const line = (stroke: string, clip?: string) => (
              <path
                d={d}
                fill="none"
                stroke={stroke}
                strokeWidth={2}
                strokeLinejoin="round"
                strokeLinecap="round"
                strokeDasharray={s.dashed ? "6 4" : undefined}
                clipPath={clip && `url(#${uid}-${clip})`}
              />
            );
            return (
              <g key={`${s.key}-${k}`}>
                {wash === true && <path d={area} fill={s.color} opacity={0.1} />}
                {wash === "fade" && !s.dashed && (
                  <>
                    <path d={area} fill={`url(#${uid}-${n}-over)`} clipPath={`url(#${uid}-over)`} />
                    <path d={area} fill={`url(#${uid}-${n}-under)`} clipPath={`url(#${uid}-under)`} />
                  </>
                )}
                {s.below ? (
                  <>
                    {line(s.color, "over")}
                    {line(s.below, "under")}
                  </>
                ) : (
                  line(s.color)
                )}
              </g>
            );
          });
        })}
        {pinned >= 0 && (
          <g className={`chart-pin${glide ? " glide" : ""}`}>
            <line className="chart-pin-line" x1={0} x2={0} y1={PAD.top} y2={PAD.top + plot.h} style={{ transform: `translateX(${x(pinned)}px)` }} />
            {series.map((s) =>
              s.values[pinned] === null || s.values[pinned] === undefined ? null : (
                <circle key={s.key} cx={0} cy={0} r={4.5} fill={colourAt(s, s.values[pinned]!)} className="chart-dot"
                  style={{ transform: `translate(${x(pinned)}px, ${y(s.values[pinned]!)}px)` }} />
              ),
            )}
          </g>
        )}
        {hover !== null && hover !== pinned && <line className="chart-crosshair" x1={x(hover)} x2={x(hover)} y1={PAD.top} y2={PAD.top + plot.h} />}
        {hover !== null && hover !== pinned &&
          series.map((s) =>
            s.values[hover] === null || s.values[hover] === undefined ? null : (
              <circle key={s.key} cx={x(hover)} cy={y(s.values[hover]!)} r={4} fill={colourAt(s, s.values[hover]!)} className="chart-dot" />
            ),
          )}
        {ends.map((e) => (
          <g key={e.s.key}>
            <circle cx={x(e.i)} cy={y(e.s.values[e.i]!)} r={4} fill={colourAt(e.s, e.s.values[e.i]!)} className="chart-dot" />
            {labelEnds && series.length <= 4 && (
              <text className="chart-end-label" x={x(e.i) - 8} y={e.y} textAnchor="end">
                {format(e.s.values[e.i]!)}
              </text>
            )}
          </g>
        ))}
      </svg>
      {hover !== null && rows(hover).length > 0 && (
        <Tooltip x={x(hover)} y={PAD.top} width={width} title={title(keys[hover])} rows={rows(hover)} />
      )}
    </div>
  );
}

/** One series over months: a 2px line over a 10% wash, crosshair tooltip, end label. */
export function LineChart({
  months,
  values,
  color,
  label,
  seriesLabel,
  format,
  axisFormat = (v) => String(v),
  height = 220,
  selection,
}: {
  selection?: PointSelection;
  months: string[];
  values: (number | null)[];
  color: string;
  label: string;
  seriesLabel: string;
  format: (v: number) => string;
  axisFormat?: (v: number) => string;
  height?: number;
}) {
  return (
    <LinesChart
      selection={selection}
      keys={months}
      series={[{ key: "line", label: seriesLabel, color, values }]}
      label={label}
      format={format}
      axisFormat={axisFormat}
      height={height}
    />
  );
}

/** A slice of a ring; `tint` mixes its colour toward white or black (a category is a tint of its group's colour). */
export type Slice = { key: string; label: string; value: number; color: string; tint?: number };

/** A colour mixed toward white (`tint` above 0) or black (below), solid either way. */
export const tinted = (color: string, tint = 0) =>
  tint ? `color-mix(in srgb, ${color} ${Math.round((1 - Math.abs(tint)) * 100)}%, ${tint > 0 ? "white" : "black"})` : color;

/** A slice where it's drawn: from `a0` to `a1` radians clockwise from the top. */
type Arc = { s: Slice; a0: number; a1: number };

/** The slices round the ring, each after the one before, in proportion to their values. */
function arcsOf(shown: Slice[]): Arc[] {
  const total = shown.reduce((n, s) => n + s.value, 0);
  let at = 0;
  return shown.map((s) => {
    const a0 = at;
    at += (s.value / total) * Math.PI * 2;
    return { s, a0, a1: at };
  });
}

/**
 * The ring `t` of the way (0 to 1) from `from` to `to`: a slice in both moves and resizes, a new
 * one opens from nothing in its place, and one that has gone closes where it was. The slices keep
 * one order, so none crosses another.
 */
export function arcsBetween(from: Arc[], to: Arc[], t: number): Arc[] {
  if (t >= 1 || from === to) return to;
  const keys = to.map((a) => a.s.key);
  from.forEach((a, i) => {
    if (keys.includes(a.s.key)) return;
    const before = from.slice(0, i).reverse().find((b) => keys.includes(b.s.key))?.s.key;
    keys.splice(before === undefined ? 0 : keys.indexOf(before) + 1, 0, a.s.key);
  });
  const was = new Map(from.map((a) => [a.s.key, a]));
  const now = new Map(to.map((a) => [a.s.key, a]));
  let atWas = 0,
    atNow = 0;
  return keys.map((key) => {
    const a = was.get(key),
      b = now.get(key);
    const [s0, e0] = a ? [a.a0, a.a1] : [atWas, atWas];
    const [s1, e1] = b ? [b.a0, b.a1] : [atNow, atNow];
    atWas = e0;
    atNow = e1;
    return { s: (b ?? a)!.s, a0: s0 + (s1 - s0) * t, a1: e0 + (e1 - e0) * t };
  });
}

/** Whether the window has asked for less motion, or can't animate at all. */
const still = () =>
  typeof requestAnimationFrame !== "function" || typeof matchMedia !== "function" || matchMedia("(prefers-reduced-motion: reduce)").matches;

/**
 * The ring's arcs for these slices. New figures move the slices there from where they are drawn,
 * over a moment; the first figures, and any under a window that asks for less motion, are drawn
 * as they are.
 */
function useMovingArcs(shown: Slice[]): Arc[] {
  const target = arcsOf(shown);
  // The slices by what they are, so a new array of the same figures moves nothing.
  const sign = target.map((a) => `${a.s.key}:${a.s.value}:${a.s.color}:${a.s.tint ?? 0}`).join("|");
  const move = useRef<{ sign: string; from: Arc[]; start: number } | null>(null);
  const drawn = useRef<Arc[]>(target);
  const [, frame] = useState(0);
  if (move.current?.sign !== sign) {
    const first = !move.current;
    move.current = { sign, from: drawn.current, start: first || still() ? -Infinity : performance.now() };
  }
  const p = Math.min(1, (performance.now() - move.current.start) / 450);
  // Fast out, slow in.
  drawn.current = p >= 1 ? target : arcsBetween(move.current.from, target, 1 - Math.pow(1 - p, 3));
  useEffect(() => {
    if (p >= 1) return;
    const next = requestAnimationFrame(() => frame((n) => n + 1));
    return () => cancelAnimationFrame(next);
  });
  return drawn.current;
}
/** The donut's total, in px, when it fits. */
const CENTER = 17;
/**
 * Parts of a whole as a ring, largest first, with a 2px surface gap between slices and the total
 * in the middle. Hover or focus a slice for its amount and share; `onSelect` makes slices buttons.
 */
export function Donut({
  slices,
  label,
  format,
  center,
  onSelect,
  size = 220,
  selected,
  linked,
  onPreview,
}: {
  /** The slice picked (a filter): pressed, and the others dimmed while nothing is pointed at. */
  selected?: string | null;
  /** The slice another chart beside it points at: drawn as hovered, not pressed. */
  linked?: string | null;
  onPreview?: (key: string | null) => void;
  slices: Slice[];
  label: string;
  format: Format;
  center: { value: string; label: string };
  onSelect?: (key: string) => void;
  size?: number;
}) {
  const [pointed, setPointed] = useState<string | null>(null);
  // Pointing previews another slice even while one is picked.
  const hover = pointed ?? linked ?? selected ?? null;
  const setHover = (key: string | null) => { setPointed(key); onPreview?.(key); };
  // The total fades in when it changes; the first one simply shows.
  const totalChanged = useChanged(center.value);
  const shown = slices.filter((s) => s.value > 0);
  const total = shown.reduce((n, s) => n + s.value, 0);
  const c = size / 2,
    outer = c - 2,
    inner = outer * 0.62;
  const point = (r: number, a: number) => `${c + r * Math.sin(a)},${c - r * Math.cos(a)}`;
  // New figures move the slices there from where they are, rather than redrawing the ring.
  const drawn = useMovingArcs(shown);
  // A slice that has gone is drawn while it closes, but isn't read out or picked.
  const current = new Set(shown.map((s) => s.key));
  const arcs = drawn.filter((a) => current.has(a.s.key) || a.a1 - a.a0 > 1e-4).map(({ s, a0, a1 }) => {
    const end = Math.min(a1, a0 + Math.PI * 2 - 1e-4);
    const large = end - a0 > Math.PI ? 1 : 0;
    const path = `M${point(outer, a0)}A${outer},${outer} 0 ${large} 1 ${point(outer, end)}L${point(inner, end)}A${inner},${inner} 0 ${large} 0 ${point(inner, a0)}Z`;
    const mid = (a0 + a1) / 2;
    return { s, path, gone: !current.has(s.key), tip: { x: c + ((outer + inner) / 2) * Math.sin(mid), y: c - ((outer + inner) / 2) * Math.cos(mid) } };
  });
  const share = (v: number) => `${((v / total) * 100).toFixed(1)}%`;
  // The total stays inside the hole: it breaks at its space ("1,861,797.94" over "SAR") and
  // shrinks until its longest part fits.
  const room = Math.floor(inner * 2 - 24);
  const widest = Math.max(...center.value.split(" ").map((part) => textWidth(part, CENTER, 700, true)));
  const valueSize = Math.max(11, Math.min(CENTER, Math.floor((CENTER * room) / Math.max(1, widest))));
  const hovered = arcs.find((a) => a.s.key === pointed && !a.gone);
  return (
    <div className="donut" style={{ width: size, height: size }}>
      <svg width={size} height={size} role="group" aria-label={label}>
        {arcs.map((a) => (
          <path
            key={a.s.key}
            d={a.path}
            // The slice under the pointer comes nearer its group's own colour, as a picked one does on the phones.
            fill={tinted(a.s.color, hover === a.s.key ? (a.s.tint ?? 0) / 2 : a.s.tint)}
            className={`donut-slice${arcs.length === 1 ? " whole" : ""}${hover !== null && hover !== a.s.key ? " dim" : ""}${onSelect && !a.gone ? " selectable" : ""}`}
            tabIndex={a.gone ? -1 : 0}
            role={a.gone ? undefined : onSelect ? "button" : "img"}
            aria-pressed={onSelect && !a.gone && selected !== undefined ? selected === a.s.key : undefined}
            aria-hidden={a.gone || undefined}
            aria-label={a.gone ? undefined : t("{label}: {amount}, {share}", { label: a.s.label, amount: format(a.s.value), share: share(a.s.value) })}
            onPointerEnter={() => setHover(a.s.key)}
            onPointerLeave={() => setHover(null)}
            onFocus={() => setHover(a.s.key)}
            onBlur={() => setHover(null)}
            onClick={() => !a.gone && onSelect?.(a.s.key)}
            onKeyDown={(e) => {
              if (onSelect && (e.key === "Enter" || e.key === " ")) {
                e.preventDefault();
                onSelect(a.s.key);
              }
            }}
          />
        ))}
        {!arcs.length && <circle cx={c} cy={c} r={(outer + inner) / 2} fill="none" className="donut-empty" strokeWidth={outer - inner} />}
      </svg>
      <div className="donut-center" aria-hidden>
        <strong key={center.value} className={totalChanged ? "fresh" : undefined} style={{ fontSize: valueSize, maxWidth: room }}>
          {center.value}
        </strong>
        <span style={{ maxWidth: room }}>{center.label}</span>
      </div>
      {hovered && (
        <Tooltip
          x={hovered.tip.x}
          y={hovered.tip.y - 20}
          width={size + 200}
          title={hovered.s.label}
          rows={[{ label: share(hovered.s.value), value: format(hovered.s.value), color: hovered.s.color }]}
        />
      )}
    </div>
  );
}

const WEEKDAY = (d: number) =>
  weekdayNames("short")?.[d] ?? new Date(2026, 1, 1 + d, 12).toLocaleDateString("en-GB", { weekday: "short" });
const addDays = (iso: string, n: number) => {
  const d = new Date(`${iso}T12:00:00`);
  d.setDate(d.getDate() + n);
  return d.toLocaleDateString("en-CA");
};

type DaysProps = {
  from: string;
  to: string;
  values: Record<string, number>;
  format: Format;
  formatDay: (iso: string) => string;
  weekStart: number;
  label: string;
  /** Clicking a day with spending. */
  onSelect?: (day: string) => void;
};

/** What was spent on each day: one month as a calendar page, a longer range as a grid of weeks. */
export function HeatCalendar(props: DaysProps) {
  return props.from.slice(0, 7) === props.to.slice(0, 7) ? <MonthDays {...props} /> : <WeeksGrid {...props} />;
}

/** The shades' key, in the colours the days are drawn in. */
function HeatLegend({ month = false }: { month?: boolean }) {
  return (
    <div className={`heat-legend${month ? " month" : ""}`} aria-hidden>
      <i className="heat-cell level-0" /> {t("No spending")}
      <span className="heat-scale">
        {t("Less")} {[1, 2, 3, 4, 5].map((l) => <i key={l} className={`heat-cell level-${l}`} />)} {tc("amount", "More")}
      </span>
    </div>
  );
}

/**
 * One month as a calendar page: every day with its date and, where there's room, what was spent,
 * shaded in the treemap's five steps so both read on it. Days past `to` haven't come yet.
 */
function MonthDays({ from, to, values, format, formatDay, weekStart, label, onSelect }: DaysProps) {
  const masked = useMasked();
  const month = from.slice(0, 7);
  const lead = (new Date(`${month}-01T12:00:00`).getDay() - weekStart + 7) % 7;
  const count = new Date(Number(month.slice(0, 4)), Number(month.slice(5, 7)), 0).getDate();
  const days = Array.from({ length: count }, (_, i) => `${month}-${String(i + 1).padStart(2, "0")}`);
  const spent = (d: string) => (d >= from && d <= to ? (values[d] ?? 0) : 0);
  const level = heatLevels(days.map(spent));
  return (
    <div className="spend-days">
      <div className="spend-days-head" aria-hidden>
        {Array.from({ length: 7 }, (_, i) => <span key={i}>{WEEKDAY((i + weekStart) % 7)}</span>)}
      </div>
      <ol aria-label={label}>
        {days.map((d, i) => {
          const value = spent(d);
          const text = t("{label}: {value}", { label: formatDay(d), value: value ? format(value) : t("nothing spent") });
          const face = (
            <>
              <span>{i + 1}</span>
              {value !== 0 && !masked && <strong className="num">{format(value)}</strong>}
            </>
          );
          return (
            <li key={d} style={i === 0 && lead ? { gridColumnStart: lead + 1 } : undefined}>
              {d < from || d > to ? (
                <div className="spend-day ahead">{face}</div>
              ) : onSelect && value !== 0 ? (
                <button className={`spend-day level-${level(value)}`} aria-label={text} title={text} onClick={() => onSelect(d)}>
                  {face}
                </button>
              ) : (
                <div className={`spend-day level-${level(value)}`} role="img" aria-label={text} title={text}>{face}</div>
              )}
            </li>
          );
        })}
      </ol>
      <HeatLegend month />
    </div>
  );
}

/**
 * Days as a grid of weeks (columns) by weekday (rows), shaded in five steps of one hue by how
 * much was spent; days with nothing spent stay empty. Hover a day for its date and amount. Every
 * day from `from` to `to` is drawn: the engine's calendar keeps them to about ten years.
 */
function WeeksGrid({ from, to, values, format, formatDay, weekStart, label, onSelect }: DaysProps) {
  const [ref, width] = useWidth();
  const [hover, setHover] = useState<{ day: string; x: number; y: number } | null>(null);
  const lead = (new Date(`${from}T12:00:00`).getDay() - weekStart + 7) % 7;
  const days: string[] = [];
  for (let d = from; d <= to; d = addDays(d, 1)) days.push(d);
  const weeks = Math.ceil((days.length + lead) / 7);
  // Arabic weekday names are full words, so their column is wider.
  const left = weekdayNames() ? 50 : 30,
    top = 18;
  const cell = Math.max(9, Math.min(18, Math.floor((width - left) / Math.max(1, weeks)) - 3));
  const pitch = cell + 3;
  const level = heatLevels(days.map((d) => values[d] ?? 0));
  const at = (i: number) => ({ x: left + Math.floor((i + lead) / 7) * pitch, y: top + ((i + lead) % 7) * pitch });
  const months = days.flatMap((d, i) => (d.endsWith("-01") || i === 0 ? [{ d, x: at(i).x }] : []));
  return (
    <div className="chart heat-calendar" ref={ref}>
      <div className="heat-scroll">
        <svg width={left + weeks * pitch} height={top + 7 * pitch} role="img" aria-label={label}>
          <g className="chart-axes" aria-hidden>
            {months.map((m, k) =>
              k && m.x - months[k - 1].x < 28 ? null : (
                <text key={m.d} x={m.x} y={11}>
                  {monthNames()?.[Number(m.d.slice(5, 7)) - 1] ??
                    new Date(`${m.d}T12:00:00`).toLocaleDateString("en-GB", { month: "short" })}
                </text>
              ),
            )}
            {[1, 3, 5].map((r) => (
              <text key={r} x={0} y={top + r * pitch + cell / 2} dy="0.32em">
                {WEEKDAY((r + weekStart) % 7)}
              </text>
            ))}
          </g>
          {days.map((d, i) => {
            const p = at(i);
            return (
              <rect
                key={d}
                x={p.x}
                y={p.y}
                width={cell}
                height={cell}
                rx={2}
                className={`heat-cell level-${level(values[d] ?? 0)}${hover?.day === d ? " active" : ""}${onSelect && (values[d] ?? 0) > 0 ? " selectable" : ""}`}
                onPointerEnter={() => setHover({ day: d, x: p.x + cell, y: p.y })}
                onPointerLeave={() => setHover(null)}
                onClick={() => onSelect && (values[d] ?? 0) > 0 && onSelect(d)}
              />
            );
          })}
        </svg>
      </div>
      {hover && (
        <Tooltip
          x={Math.min(hover.x, width)}
          y={hover.y - 8}
          width={width}
          title={formatDay(hover.day)}
          rows={[
            { label: (values[hover.day] ?? 0) > 0 ? t("spent") : t("nothing spent"), value: format(values[hover.day] ?? 0) },
            ...(onSelect && (values[hover.day] ?? 0) > 0 ? [{ label: t("Click to list the transactions"), value: "" }] : []),
          ]}
        />
      )}
      <HeatLegend />
    </div>
  );
}

/**
 * Tiles with areas in proportion to their values (largest top-left), shaded by magnitude in one
 * hue; labels show where a tile has room. Each tile is a button when `onSelect` is given.
 */
export function Treemap({
  items,
  format,
  label,
  onSelect,
  height = 300,
}: {
  /** `detail` and `more` are extra lines for the tooltip (and the accessible name). */
  items: { key: string; label: string; value: number; detail?: string; more?: string }[];
  format: Format;
  label: string;
  onSelect?: (key: string) => void;
  height?: number;
}) {
  const [ref, width] = useWidth();
  const [hover, setHover] = useState<{ key: string; x: number; y: number } | null>(null);
  const shown = items.filter((i) => i.value > 0).sort((a, b) => b.value - a.value);
  const level = heatLevels(shown.map((i) => i.value));
  const tiles = squarify(shown, { x: 0, y: 0, w: width, h: height });
  const tip = hover && tiles.find((t) => t.key === hover.key);
  // The tooltip follows the pointer (or sits on a focused tile) inside the map.
  const place = (key: string, x: number, y: number) => setHover({ key, x, y });
  return (
    <div className="treemap" ref={ref} style={{ height }}>
      <div role="list" aria-label={label}>
        {tiles.map((tile) => {
          const value = format(tile.value);
          // A small tile gives its padding to its figure, which shows whole on its line or not at all.
          const tight = tile.w < 100;
          const roomy = tile.h > 40 && tile.w - 2 - (tight ? 12 : 16) >= textWidth(value, 12.5, 400, true),
            labelled = tile.w > 44 && tile.h > 22;
          const text = list(
            [t("{label}: {value}", { label: tile.label, value: format(tile.value) }), tile.detail, tile.more].filter(
              (s): s is string => !!s,
            ),
          );
          return (
            <button
              key={tile.key}
              role="listitem"
              className={`tm-tile level-${level(tile.value)}${tight ? " tight" : ""}${hover?.key === tile.key ? " active" : ""}`}
              style={{ left: tile.x + 1, top: tile.y + 1, width: Math.max(0, tile.w - 2), height: Math.max(0, tile.h - 2) }}
              aria-label={text}
              tabIndex={onSelect ? 0 : -1}
              onClick={() => {
                setHover(null);
                onSelect?.(tile.key);
              }}
              onPointerMove={(e) => {
                const box = ref.current!.getBoundingClientRect();
                place(tile.key, e.clientX - box.left, e.clientY - box.top);
              }}
              onPointerLeave={() => setHover(null)}
              onFocus={() => place(tile.key, tile.x + tile.w / 2, tile.y + tile.h / 2)}
              onBlur={() => setHover(null)}
            >
              {labelled && <span className="tm-label">{tile.label}</span>}
              {roomy && <span className="tm-value">{value}</span>}
            </button>
          );
        })}
      </div>
      {tip && hover && (
        <Tooltip
          x={hover.x}
          y={Math.min(hover.y + 14, height - 70)}
          width={width}
          title={tip.label}
          rows={[
            { label: tip.detail ?? "", value: format(tip.value) },
            ...(tip.more ? [{ label: tip.more, value: "" }] : []),
            ...(onSelect ? [{ label: t("Click to list the transactions"), value: "" }] : []),
          ]}
        />
      )}
    </div>
  );
}

/** Changes either side of a centre line: rows with one bar each, left for less, right for more. */
export function DivergingList({
  rows,
  format,
  label,
  colors,
}: {
  rows: { key: string; label: string; value: number; detail?: string }[];
  format: Format;
  label: string;
  colors: { more: string; less: string };
}) {
  const max = Math.max(1, ...rows.map((r) => Math.abs(r.value)));
  // Hidden, a figure's sign goes with it, and so do the bars that would draw it on one side.
  const masked = useMasked();
  return (
    <ul className="diverging-list" aria-label={label}>
      {rows.map((r) => (
        <li key={r.key}>
          <span className="bar-list-label" title={r.label}>
            <span>{r.label}</span>
          </span>
          <span className="diverging-track" aria-hidden>
            <span className="half less">
              {!masked && r.value < 0 && <i style={{ width: `${(-r.value / max) * 100}%`, background: colors.less }} />}
            </span>
            <span className="half more">
              {!masked && r.value > 0 && <i style={{ width: `${(r.value / max) * 100}%`, background: colors.more }} />}
            </span>
          </span>
          <strong className="num">{masked ? format(r.value) : ltr(`${r.value > 0 ? "+" : ""}${format(r.value)}`)}</strong>
          <span className="num muted">{r.detail}</span>
        </li>
      ))}
    </ul>
  );
}

/** Ranked horizontal bars as rows; each row can be a button and can carry its own colour key. */
export function BarList({
  selected, linked, onPreview,
  rows,
  color,
  format,
  label,
  signed = false,
}: {
  /** The row picked (a filter): pressed. */
  selected?: string | null;
  /** The row another chart beside it points at: tinted, not pressed. */
  linked?: string | null;
  onPreview?: (key: string | null) => void;
  /** Negative rows draw left of a shared zero line (a short position); otherwise they draw no bar. */
  signed?: boolean;
  /** `tint` mixes a row's colour toward white or black, as a slice's. */
  rows: { key: string; label: string; value: number; detail?: string; sub?: string; color?: string; tint?: number; onSelect?: () => void; hint?: string }[];
  color: string;
  format: Format;
  label: string;
}) {
  const negative = signed ? Math.max(0, ...rows.map((r) => -r.value)) : 0;
  const max = Math.max(1, Math.max(0, ...rows.map((r) => r.value)) + negative);
  return (
    <ul className="bar-list" aria-label={label}>
      {rows.map((r) => {
        const content = (
          <>
            <span className="bar-list-label">
              {r.color && <i className="key-box" style={{ background: tinted(r.color, r.tint) }} />}
              <span>
                {r.label}
                {r.sub && <small className="muted">{r.sub}</small>}
              </span>
            </span>
            {signed ? (
              // Left to right in every language, as the charts are, so zero stays one line.
              <span className="bar-list-track signed" aria-hidden>
                {negative > 0 && <span className="report-zero-axis" style={{ left: (negative / max) * 100 + "%" }} />}
                <i className={r.value < 0 ? "below" : undefined} style={{ width: `${(Math.abs(r.value) / max) * 100}%`, marginLeft: `${((negative + Math.min(0, r.value)) / max) * 100}%`, background: r.value < 0 ? "var(--negative)" : tinted(r.color ?? color, r.tint) }} />
              </span>
            ) : (
              <span className="bar-list-track" aria-hidden>
                <i style={{ width: `${(Math.max(0, r.value) / max) * 100}%`, background: tinted(r.color ?? color, r.tint) }} />
              </span>
            )}
            <strong className="num">{format(r.value)}</strong>
            <span className="num muted">{r.detail}</span>
          </>
        );
        return (
          <li key={r.key}>
            {r.onSelect ? (
              <button onClick={r.onSelect} title={r.hint} aria-pressed={selected === undefined ? undefined : selected === r.key}
                data-linked={linked === r.key || undefined}
                onPointerEnter={() => onPreview?.(r.key)} onPointerLeave={() => onPreview?.(null)}
                onFocus={() => onPreview?.(r.key)} onBlur={() => onPreview?.(null)}>
                {content}
              </button>
            ) : (
              <div>{content}</div>
            )}
          </li>
        );
      })}
    </ul>
  );
}
