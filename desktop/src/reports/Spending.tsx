import { PointControls, usePoint } from "./Inspection";
import { useMemo, useRef, useState } from "react";
import { ArrowDown, ChevronLeft, Search } from "lucide-react";
import {
  BarList,
  ColumnChart,
  DivergingList,
  Donut,
  HeatCalendar,
  Legend,
  Treemap,
  type Series,
} from "../charts/Charts";
import { formatDate, money, monthName } from "../format";
import { Tabs, useFirstWeekday, useVirtualRows } from "../ui";
import { today } from "../types";
import { ltr, t, tn, weekdayNames } from "../i18n";
import { daysSoFar } from "./period";
import {
  OTHER,
  Panel,
  ReportTable,
  SERIES,
  Tiles,
  fmt,
  lastDay,
  firstDay,
  share,
  sum,
  useReportColumns,
  type Scope,
} from "./shared";

/** Totals by group, or by category within one group; `flat`, by category across every group. */
function totalsBy(categories: Record<string, number>, scope: Scope, group: string | null, flat = false) {
  const out = new Map<string, number>();
  for (const [id, v] of Object.entries(categories)) {
    const g = scope.groupOf.get(id);
    if (!g) continue;
    const key = flat ? id : group === null ? g : g === group ? id : null;
    if (key !== null) out.set(key, (out.get(key) ?? 0) + v);
  }
  return out;
}

/** Whether the Category view shows every category on one ring, in place of the groups: kept, as it is how someone likes to read it. */
const BY_KEY = "lb:reports:spendingBy";
/**
 * A category's tint of its group's colour on the ring of every category: 0 is the colour itself,
 * above it mixed toward white, below toward black (`tinted`). Down the group's order they alternate
 * lighter and darker, spread evenly over the group, so neighbours never look alike, every one is
 * drawn solid, and a category keeps its tint from one period to the next.
 */
export function categoryTint(place: number, count: number) {
  if (place <= 0 || count <= 1) return 0;
  const step = Math.ceil(place / 2);
  return place % 2 ? (LIGHTEST * step) / Math.floor(count / 2) : (-DARKEST * step) / Math.floor((count - 1) / 2);
}
/** How far the lightest and darkest of a group's categories go toward white and black. */
const LIGHTEST = 0.4,
  DARKEST = 0.3;

type CategoryRow = { key: string; label: string; value: number; color: string; tint?: number; sub?: string };

/** A group's categories in the budget's order, then any the report has that the budget doesn't list (such as spending with no category). */
function groupOrder(scope: Scope, group: string, reported: Iterable<string>) {
  return [
    ...new Set([
      ...scope.budget.categories.filter((c) => c.group === group && !c.paymentAccountId).map((c) => c.id),
      ...[...reported].filter((id) => scope.groupOf.get(id) === group),
    ]),
  ];
}

/**
 * Every category on one ring: the groups in the budget's order, each group's categories in theirs
 * and in tints of the group's colour, so the ring still reads by group and a category keeps its
 * place and its tint from one period to the next. The list beside it ranks the categories, each
 * with its group.
 */
export function flatCategories(categories: Record<string, number>, scope: Scope): { ring: CategoryRow[]; rows: CategoryRow[] } {
  const totals = totalsBy(categories, scope, null, true);
  const ring = scope.spendingGroups.flatMap((g) =>
    groupOrder(scope, g, totals.keys()).flatMap((id, place, order) => {
      const value = totals.get(id) ?? 0;
      return value ? [{ key: id, label: scope.nameOf.get(id) ?? id, value, color: scope.colorOf(g), tint: categoryTint(place, order.length), sub: g }] : [];
    }),
  );
  return { ring, rows: [...ring].sort((a, b) => b.value - a.value) };
}

/** A list this long or longer shows its first few rows, with the rest behind "Show all", as on the phones. */
const FOLD_AT = 9,
  FOLDED = 6;

/**
 * Where spending went: by group, by category within a group, or every category on one ring. The
 * page can hold the group that is open (`group` with `onGroup`), so what is over the report
 * follows it.
 */
export function ByCategory({
  scope,
  group: openGroup,
  onGroup,
}: {
  scope: Scope;
  group?: string | null;
  onGroup?: (group: string | null) => void;
}) {
  const { data, nameOf, spendingGroups, colorOf } = scope;
  const [preview, setPreview] = useState<string | null>(null);
  const [ownGroup, setOwnGroup] = useState<string | null>(null);
  const group = onGroup ? (openGroup ?? null) : ownGroup;
  const setGroup = onGroup ?? setOwnGroup;
  const [byCategory, setByCategory] = useState(() => {
    try {
      return localStorage.getItem(BY_KEY) === "category";
    } catch {
      return false;
    }
  });
  const chooseBy = (category: boolean) => {
    setByCategory(category);
    try {
      localStorage.setItem(BY_KEY, category ? "category" : "group");
    } catch {
      // Remembered for this visit only.
    }
  };
  // A group opened from the ring shows its own categories, as it always has.
  const flat = byCategory && !group;
  // The list shown whole, by which list it is: another list opens folded.
  const listKey = `${flat}:${group ?? ""}`;
  const [unfolded, setUnfolded] = useState<string | null>(null);
  const n = Math.max(1, data.months.length);
  // One month's average is over its days (those so far, this month); a longer period's, over its months.
  const single = data.months.length === 1;
  // Colours follow the entity: groups by budget order; categories by their order in the group.
  // Report-only buckets have names and groups, but never become budget envelopes.
  const order = group ? groupOrder(scope, group, Object.keys(data.categories)) : [];
  const catColor = (id: string) => {
    const i = order.indexOf(id);
    return i >= 0 && i < 7 ? SERIES(i) : OTHER;
  };
  const totals = totalsBy(data.categories, scope, group);
  const all = flat ? flatCategories(data.categories, scope) : null;
  const rows: CategoryRow[] =
    all?.rows ??
    (group ? [...totals.keys()] : spendingGroups)
      .map((key) => ({
        key,
        label: group ? (nameOf.get(key) ?? key) : key,
        value: totals.get(key) ?? 0,
        color: group ? catColor(key) : colorOf(key),
      }))
      .filter((r) => r.value !== 0)
      .sort((a, b) => b.value - a.value);
  const total = sum(rows.map((r) => r.value));
  const other = rows.filter((r) => r.color === OTHER && r.value > 0);
  // Every category has its own slice on the one ring; groups and a group's categories past the seventh share "Other".
  // The ring keeps the budget's order, so each slice stays in its place from one period to the next; the list ranks them.
  const ringOrder = group ? order : spendingGroups;
  const slices = all
    ? all.ring.filter((r) => r.value > 0)
    : [
        ...rows.filter((r) => r.color !== OTHER && r.value > 0).sort((a, b) => ringOrder.indexOf(a.key) - ringOrder.indexOf(b.key)),
        ...(other.length ? [{ key: "__other", label: t("Other"), value: sum(other.map((r) => r.value)), color: OTHER }] : []),
      ];
  const top = rows[0];
  // Categories, as against groups, are what the figures count and what a row opens.
  const categories = !!group || flat;
  const open = (key: string) => {
    if (key === "__other") return;
    if (categories) scope.show({ title: nameOf.get(key) ?? key, categoryId: key });
    else setGroup(key);
  };
  return (
    <>
      <Tiles
        items={[
          {
            label: group ? t("Spent in {group}", { group }) : t("Spending"),
            value: fmt(total),
            note: group
              ? t("{share} of all spending", { share: share(total, data.spending) })
              : single
                ? undefined
                : tn(n, "over {count} month", "over {count} months"),
          },
          single
            ? { label: t("Average a day"), value: fmt(Math.round(total / daysSoFar(data.months[0].month, today()))) }
            : { label: t("Monthly average"), value: fmt(Math.round(total / n)) },
          {
            label: categories ? t("Biggest category") : t("Biggest group"),
            value: top?.label ?? "—",
            note: top ? `${fmt(top.value)} · ${share(top.value, total)}` : undefined,
          },
          {
            label: categories ? t("Categories with spending") : t("Groups with spending"),
            value: rows.filter((r) => r.value > 0).length,
          },
        ]}
      />
      <Panel
        title={
          group ? (
            <>
              <button className="link-button" onClick={() => setGroup(null)}>
                <ChevronLeft size={15} /> {t("All groups")}
              </button>
              <span className="muted">/</span> {group}
            </>
          ) : flat ? (
            t("Spending by category")
          ) : (
            t("Spending by group")
          )
        }
        aside={
          !group && (
            <Tabs<"group" | "category">
              label={t("Spending by")}
              tabs={[
                { id: "group", label: t("Group") },
                { id: "category", label: t("Category") },
              ]}
              value={flat ? "category" : "group"}
              onChange={(id) => chooseBy(id === "category")}
            />
          )
        }
      >
        {rows.length ? (
          <div className="donut-layout">
            <Donut
              linked={preview} onPreview={setPreview} slices={slices}
              label={group ? t("Spending in {group} by category", { group }) : flat ? t("Spending by category") : t("Spending by group")}
              format={fmt}
              center={{ value: money(total), label: group ?? t("Spent") }}
              onSelect={open}
            />
            <div className="donut-list">
              <BarList linked={preview} onPreview={setPreview}
                rows={(rows.length < FOLD_AT || unfolded === listKey ? rows : rows.slice(0, FOLDED)).map((r) => ({
                  ...r,
                  detail: share(r.value, total),
                  onSelect: () => open(r.key),
                  hint: categories ? t("List these transactions") : t("Show categories in {group}", { group: r.key }),
                }))}
                color={SERIES(0)}
                format={fmt}
                label={group ? t("Spending in {group}", { group }) : flat ? t("Spending by category") : t("Spending by group")}
              />
              {rows.length >= FOLD_AT && (
                <button className="link-button" onClick={() => setUnfolded(unfolded === listKey ? null : listKey)}>
                  {unfolded === listKey ? t("Show fewer") : t("Show all {count}", { count: rows.length })}
                </button>
              )}
            </div>
          </div>
        ) : (
          <p className="empty-state compact">{t("No spending in these months.")}</p>
        )}
        <p className="help">
          {categories ? t("Select a category to see its transactions.") : t("Select a group to see its categories.")}{" "}
          {t("Refunds reduce spending, so a category can be negative. The ring shows only groups or categories with net spending; the total and list include refunds.")}
        </p>
      </Panel>
      {data.months.length >= 2 && <Changes scope={scope} group={group} flat={flat} />}
    </>
  );
}

/** The last month of the range against the average of the months before it. */
function Changes({ scope, group, flat }: { scope: Scope; group: string | null; flat: boolean }) {
  const all = scope.data.months;
  const months = all[all.length - 1].month === today().slice(0, 7) && all.length > 2 ? all.slice(0, -1) : all;
  const last = months[months.length - 1];
  const earlier = months.slice(0, -1);
  const now = totalsBy(last.categories, scope, group, flat);
  const average = new Map<string, number>();
  for (const m of earlier)
    for (const [k, v] of totalsBy(m.categories, scope, group, flat))
      average.set(k, (average.get(k) ?? 0) + v / earlier.length);
  const rows = [...new Set([...now.keys(), ...average.keys()])]
    .map((key) => ({
      key,
      label: group || flat ? (scope.nameOf.get(key) ?? key) : key,
      value: Math.round((now.get(key) ?? 0) - (average.get(key) ?? 0)),
      detail: t("avg {amount}", { amount: money(Math.round(average.get(key) ?? 0)) }),
    }))
    .filter((r) => r.value !== 0)
    .sort((a, b) => Math.abs(b.value) - Math.abs(a.value))
    .slice(0, 10);
  const partial = last.month === today().slice(0, 7);
  return (
    <Panel
      title={
        partial
          ? t("{month} so far against your average", { month: monthName(last.month) })
          : t("{month} against your average", { month: monthName(last.month) })
      }
      aside={
        <span className="muted">
          {tn(earlier.length, "the {count}-month average before it", "the {count}-month average before it")}
        </span>
      }
    >
      {rows.length ? (
        <>
          <DivergingList
            rows={rows}
            format={money}
            label={t("Change in spending in {month}", { month: monthName(last.month) })}
            colors={{ more: "var(--diverging-negative)", less: "var(--diverging-positive)" }}
          />
          <Legend
            items={[
              { label: t("Spent less than average"), color: "var(--diverging-positive)" },
              { label: t("Spent more than average"), color: "var(--diverging-negative)" },
            ]}
          />
        </>
      ) : (
        <p className="empty-state compact">{t("Spending matched the average.")}</p>
      )}
    </Panel>
  );
}

/**
 * The payees big enough to read as tiles (at least 1.5% of the set, 8 to 14 of them) and the
 * rest, which share one "others" tile. A single leftover payee keeps its own tile.
 */
export function foldPayees<T extends { amount: number }>(list: T[]) {
  const total = sum(list.map((p) => p.amount));
  let n = 0;
  while (n < list.length && n < 14 && (n < 8 || list[n].amount / total >= 0.015)) n++;
  return list.length - n <= 1 ? { shown: list, rest: [] as T[] } : { shown: list.slice(0, n), rest: list.slice(n) };
}

type PayeeSpending = { name: string; amount: number; count: number };
// The collapsed-border table's measured row height, matching .payee-table in reports.css.
const PAYEE_ROW = 36;

function PayeeTable({ payees, total, onOpen }: { payees: PayeeSpending[]; total: number; onOpen: (name: string) => void }) {
  const box = useRef<HTMLDivElement>(null);
  const rows = useVirtualRows(box, payees.length, PAYEE_ROW);
  const table = useReportColumns("payees", 4, 220);
  return (
    <div className="report-table scrolls payee-table" ref={box} tabIndex={0} role="region" aria-label={t("Payee spending rows")}>
      <table className="fixed" style={table.style} aria-label={t("Payee spending")} aria-rowcount={payees.length + 1}>
        {table.cols}
        <thead>
          <tr aria-rowindex={1}>
            <th>{t("Payee")}{table.grip("label", "Payee")}</th>
            <th className="num">{t("Spent")}{table.grip("value", "amount")}</th>
            <th className="num">{t("Share")}{table.grip("value", "amount")}</th>
            <th className="num">{t("Transactions")}{table.grip("value", "amount")}</th>
            <th className="num">{t("Average")}{table.grip("value", "amount")}</th>
            <th aria-hidden />
          </tr>
        </thead>
        <tbody>
          {rows.before > 0 && <tr aria-hidden className="spacer-row" style={{ height: rows.before }}><td colSpan={6} /></tr>}
          {payees.slice(rows.start, rows.end).map((p, i) => (
            <tr key={p.name} aria-rowindex={rows.start + i + 2}>
              <td>
                <button className="link-button cell-link" onClick={() => onOpen(p.name)} title={t("Show these transactions")}>
                  {p.name || t("No payee")}
                </button>
              </td>
              <td className="num">{money(p.amount)}</td>
              <td className="num">{share(p.amount, total)}</td>
              <td className="num">{p.count}</td>
              <td className="num">{money(Math.round(p.amount / Math.max(1, p.count)))}</td>
              <td aria-hidden />
            </tr>
          ))}
          {rows.after > 0 && <tr aria-hidden className="spacer-row" style={{ height: rows.after }}><td colSpan={6} /></tr>}
          {!payees.length && <tr><td colSpan={6} className="muted">{t("No payees match.")}</td></tr>}
        </tbody>
      </table>
    </div>
  );
}

export function ByPayee({ scope }: { scope: Scope }) {
  const { data } = scope;
  const [query, setQuery] = useState("");
  const allPayees = useRef<HTMLDivElement>(null);
  const all = useMemo(
    () =>
      Object.entries(data.payees ?? {})
        .map(([name, p]) => ({ name, ...p }))
        .sort((a, b) => b.amount - a.amount),
    [data.payees],
  );
  const total = sum(all.map((p) => p.amount));
  const count = data.transactionCount ?? sum(all.map((p) => p.count));
  const positive = useMemo(() => all.filter((p) => p.amount > 0), [all]);
  const positiveTotal = sum(positive.map((p) => p.amount));
  const refunds = -sum(all.filter((p) => p.amount < 0).map((p) => p.amount));
  const top = positive[0];
  // The map shows the payees big enough to read; everyone is in the table below it.
  const { shown: big, rest } = useMemo(() => foldPayees(positive), [positive]);
  const restTotal = sum(rest.map((p) => p.amount));
  const tiles = big.map((p) => ({
    key: p.name,
    label: p.name || t("No payee"),
    value: p.amount,
    detail: t("{share} of spending shown", { share: share(p.amount, positiveTotal) }),
    more: t("{transactions} · avg {amount}", {
      transactions: tn(p.count, "{count} transaction", "{count} transactions"),
      amount: money(Math.round(p.amount / Math.max(1, p.count))),
    }),
  }));
  const shown = useMemo(() => {
    const search = query.trim().toLowerCase();
    return search ? all.filter((p) => p.name.toLowerCase().includes(search)) : all;
  }, [all, query]);
  const open = (name: string) => scope.show({ title: name || t("No payee"), payee: name });
  return (
    <>
      <Tiles
        items={[
          { label: t("Spending"), value: fmt(total), note: tn(all.length, "at {count} payee", "at {count} payees") },
          {
            label: t("Top payee"),
            value: top ? top.name || t("No payee") : "—",
            note: top
              ? t("{amount} · {share} of spending shown", { amount: fmt(top.amount), share: share(top.amount, positiveTotal) })
              : undefined,
          },
          {
            label: t("Average per transaction"),
            value: count ? fmt(Math.round(total / count)) : "—",
            note: tn(count, "{count} transactions", "{count} transactions"),
          },
          {
            label: t("Top 5 payees"),
            value: share(sum(positive.slice(0, 5).map((p) => p.amount)), positiveTotal),
            note: t("of spending shown"),
          },
        ]}
      />
      <Panel
        title={rest.length ? tn(big.length, "Top {count} payees", "Top {count} payees") : t("Where your money goes")}
        aside={
          <span className="muted">
            {rest.length ? `${t("{share} of spending shown", { share: share(positiveTotal - restTotal, positiveTotal) })} · ` : ""}
            {t("Bigger tiles, more spent")}
          </span>
        }
      >
        {positive.length ? (
          <Treemap items={tiles} format={fmt} label={t("Spending by payee")} onSelect={open} height={320} />
        ) : (
          <p className="empty-state compact">{t("No payees with net spending in these months.")}</p>
        )}
        <div className="treemap-foot">
          <p className="help">
            {t("Select a payee to see its transactions. Tiles show payees with net spending; the total and table include refunds.")}
            {refunds > 0 && ` ${t("Net refunds of {amount} at other payees reduce the total.", { amount: fmt(refunds) })}`}
          </p>
          {rest.length > 0 && (
            <button
              className="link-button"
              onClick={() => allPayees.current?.scrollIntoView?.({ behavior: "smooth", block: "start" })}
            >
              {tn(rest.length, "{count} more payee", "{count} more payees")} · {fmt(restTotal)} <ArrowDown size={13} />
            </button>
          )}
        </div>
      </Panel>
      <div ref={allPayees} className="scroll-anchor">
        <Panel
          title={t("All payees")}
          aside={
            <label className="report-search">
              <Search size={14} aria-hidden />
              <input
                aria-label={t("Find a payee")}
                placeholder={t("Find a payee")}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
            </label>
          }
        >
          {/* A new search starts at its first match instead of retaining the previous scroll. */}
          <PayeeTable key={query} payees={shown} total={total} onOpen={open} />
        </Panel>
      </div>
    </>
  );
}

export function OverTime({ scope }: { scope: Scope }) {
  const { data, groupOf, spendingGroups, colorOf } = scope;
  const [mode, setMode] = useState<"groups" | "total">("groups");
  const months = data.months.map((m) => m.month);
  const point = usePoint(months);
  const [allPicked, setAllPicked] = useState(false);
  const series: Series[] = [];
  for (const g of spendingGroups) {
    const color = colorOf(g);
    const label = color === OTHER ? t("Other") : g;
    const values = data.months.map((m) =>
      sum(
        Object.entries(m.categories)
          .filter(([id]) => groupOf.get(id) === g)
          .map(([, n]) => n),
      ),
    );
    const existing = series.find((s) => s.label === label);
    if (existing) existing.values = existing.values.map((v, i) => v + values[i]);
    else series.push({ key: g, label, color, values });
  }
  const shown = series.filter((s) => s.values.some((v) => v !== 0));
  const totals = data.months.map((m) => m.spending);
  const picked = point.selected
    ? Object.entries(data.months[point.index].categories).filter(([, value]) => value !== 0).sort((a, b) => b[1] - a[1])
    : [];
  const hasRefund = picked.some(([, value]) => value < 0);
  const average = totals.length ? Math.round(sum(totals) / totals.length) : 0;
  const byAmount = [...data.months].sort((a, b) => b.spending - a.spending);
  // The lowest month is a finished one: the month in progress, or one still to come, would win
  // with whatever little it has so far.
  const thisMonth = today().slice(0, 7);
  const lowest = [...byAmount].reverse().find((m) => m.month < thisMonth) ?? byAmount[byAmount.length - 1];
  const half = Math.floor(totals.length / 2);
  const recent = half ? sum(totals.slice(-half)) / half : 0,
    before = half ? sum(totals.slice(0, half)) / half : 0;
  const table = useReportColumns("trends", (mode === "groups" ? shown.length : 0) + 1);
  return (
    <>
      <Tiles
        items={[
          { label: t("Monthly average"), value: fmt(average) },
          {
            label: t("Highest month"),
            value: byAmount[0] ? fmt(byAmount[0].spending) : "—",
            note: byAmount[0] && monthName(byAmount[0].month),
          },
          {
            label: t("Lowest month"),
            value: lowest ? fmt(lowest.spending) : "—",
            note: lowest ? monthName(lowest.month) : undefined,
          },
          {
            label: t("Trend"),
            value:
              half && before
                ? ltr(`${recent >= before ? "+" : ""}${(((recent - before) / before) * 100).toFixed(0)}%`)
                : "—",
            note: half
              ? tn(half, "last {count} months against the {count} before", "last {count} months against the {count} before")
              : t("needs two months or more"),
            tone: half && before ? (recent > before ? "negative" : "positive") : undefined,
          },
        ]}
      />
      <Panel
        title={t("Spending by month")}
        aside={
          <Tabs<"groups" | "total">
            label={t("Show")}
            value={mode}
            onChange={setMode}
            tabs={[
              { id: "groups", label: t("By group") },
              { id: "total", label: t("Total") },
            ]}
          />
        }
      >
        <PointControls point={point}>{point.selected && <>{t("Spending")} {money(totals[point.index])}</>}</PointControls>
        {/* The pinned month's categories, largest first, each opening its transactions that month. */}
        {picked.length > 0 && (
          <div className="point-breakdown" key={point.selected}>
            <BarList
              label={t("Spending by category")}
              signed={hasRefund}
              color={SERIES(0)}
              format={fmt}
              rows={(allPicked || picked.length < FOLD_AT ? picked : picked.slice(0, FOLDED)).map(([id, value]) => {
                const group = groupOf.get(id) ?? "";
                return {
                  key: id,
                  label: scope.nameOf.get(id) ?? id,
                  sub: group || undefined,
                  value,
                  color: colorOf(group),
                  detail: hasRefund ? undefined : share(value, totals[point.index]),
                  onSelect: () => scope.show({ title: scope.nameOf.get(id) ?? id, categoryId: id, from: firstDay(point.selected!), to: lastDay(point.selected!) }),
                };
              })}
            />
            {picked.length >= FOLD_AT && (
              <button className="link-button" onClick={() => setAllPicked(!allPicked)}>
                {allPicked ? t("Show fewer") : t("Show all {count}", { count: picked.length })}
              </button>
            )}
          </div>
        )}
        <ColumnChart selection={point}
          months={months}
          series={mode === "total" ? [{ key: "total", label: t("Spending"), color: SERIES(0), values: totals }] : shown}
          average={{ label: t("Average"), value: average }}
          label={mode === "groups" ? t("Spending by month, stacked by category group") : t("Spending by month")}
          format={fmt}
        />
        {mode === "groups" && <Legend items={shown.map((s) => ({ label: s.label, color: s.color }))} />}
        <ReportTable>
          <table className="fixed" style={table.style}>
            {table.cols}
            <thead>
              <tr>
                <th>{t("Month")}{table.grip("label", "Month")}</th>
                {mode === "groups" &&
                  shown.map((s) => (
                    <th key={s.key} className="num">
                      {s.label}
                      {table.grip("value", "amount")}
                    </th>
                  ))}
                <th className="num">{t("Total")}{table.grip("value", "amount")}</th>
                <th aria-hidden />
              </tr>
            </thead>
            <tbody>
              {data.months.map((m, i) => (
                <tr key={m.month} data-picked={point.selected === m.month}>
                  <td><button className="link-button" onClick={() => point.onSelect(m.month)}>{monthName(m.month, "short")}</button></td>
                  {mode === "groups" &&
                    shown.map((s) => (
                      <td key={s.key} className="num">
                        {money(s.values[i])}
                      </td>
                    ))}
                  <td className="num">
                    <strong>{money(m.spending)}</strong>
                  </td>
                  <td aria-hidden />
                </tr>
              ))}
            </tbody>
            <tfoot>
              <tr>
                <th>{t("Average")}</th>
                {mode === "groups" &&
                  shown.map((s) => (
                    <th key={s.key} className="num">
                      {money(Math.round(sum(s.values) / Math.max(1, months.length)))}
                    </th>
                  ))}
                <th className="num">{money(average)}</th>
                <th aria-hidden />
              </tr>
            </tfoot>
          </table>
        </ReportTable>
      </Panel>
    </>
  );
}

// Arabic weekday names have no short forms.
const weekdayName = (d: number, style: "short" | "long" = "long") =>
  weekdayNames()?.[d] ?? new Date(2026, 1, 1 + d, 12).toLocaleDateString("en-GB", { weekday: style });

export function SpendingCalendar({ scope }: { scope: Scope }) {
  const { data } = scope;
  const weekStart = useFirstWeekday();
  const from = firstDay(scope.from);
  const end = lastDay(scope.to);
  const to = end > today() ? today() : end;
  const values = data.days ?? {};
  const days: string[] = [];
  for (let d = new Date(`${from}T12:00:00`); days.length < 3700; d.setDate(d.getDate() + 1)) {
    const iso = d.toLocaleDateString("en-CA");
    if (iso > to) break;
    days.push(iso);
  }
  const spent = days.filter((d) => (values[d] ?? 0) > 0);
  const busiest = [...spent].sort((a, b) => values[b] - values[a]);
  const weekdays = Array.from({ length: 7 }, (_, i) => (i + weekStart) % 7);
  const byWeekday = weekdays.map((w) => {
    const these = days.filter((d) => new Date(`${d}T12:00:00`).getDay() === w);
    return these.length ? Math.round(sum(these.map((d) => values[d] ?? 0)) / these.length) : 0;
  });
  const topWeekday = byWeekday.indexOf(Math.max(...byWeekday));
  const table = useReportColumns("busiest-days", 2, 150);
  return (
    <>
      <Tiles
        items={[
          {
            label: t("Average a day"),
            value: days.length ? fmt(Math.round(sum(days.map((d) => values[d] ?? 0)) / days.length)) : "—",
          },
          {
            label: t("No-spend days"),
            value: days.length - spent.length,
            note: tn(days.length, "of {count} days · {share}", "of {count} days · {share}", {
              share: share(days.length - spent.length, days.length),
            }),
          },
          {
            label: t("Biggest day"),
            value: busiest[0] ? fmt(values[busiest[0]]) : "—",
            note: busiest[0] && formatDate(busiest[0]),
          },
          {
            label: t("Busiest weekday"),
            value: spent.length ? weekdayName(weekdays[topWeekday]) : "—",
            note: spent.length ? t("{amount} on average", { amount: fmt(byWeekday[topWeekday]) }) : undefined,
          },
        ]}
      />
      <Panel title={t("Spending by day")}>
        {days.length ? (
          <HeatCalendar
            from={from}
            to={to}
            values={values}
            format={fmt}
            formatDay={(d) => `${weekdayName(new Date(`${d}T12:00:00`).getDay())} ${formatDate(d)}`}
            weekStart={weekStart}
            label={t("Spending on each day, darker for more")}
            onSelect={(d) => scope.show({ title: `${weekdayName(new Date(`${d}T12:00:00`).getDay())} ${formatDate(d)}`, from: d, to: d })}
          />
        ) : (
          <p className="empty-state compact">{t("These months haven't started yet.")}</p>
        )}
      </Panel>
      <div className="report-pair">
        <Panel title={t("By day of the week")} aside={<span className="muted">{t("Average spent")}</span>}>
          <ColumnChart
            months={weekdays.map(String)}
            series={[{ key: "avg", label: t("Average"), color: SERIES(0), values: byWeekday }]}
            label={t("Average spending on each day of the week")}
            format={fmt}
            tick={(k) => weekdayName(Number(k), "short")}
            title={(k) => weekdayName(Number(k))}
            height={200}
            fill
          />
          <p className="help">
            {t("Each bar is the average spent on that day of the week, after refunds.")}
            {byWeekday.some((v) => v < 0) &&
              ` ${t("Below zero, more came back than was spent on that day, on average: a large refund, or money returned to a category, such as a sale.")}`}
          </p>
        </Panel>
        <Panel title={t("Biggest days")}>
          <ReportTable>
            <table className="fixed" style={table.style}>
              {table.cols}
              <thead>
                <tr>
                  <th>{t("Date")}{table.grip("label", "Date")}</th>
                  <th>{t("Day")}{table.grip("value", "Day")}</th>
                  <th className="num">{t("Spent")}{table.grip("value", "amount")}</th>
                  <th aria-hidden />
                </tr>
              </thead>
              <tbody>
                {busiest.slice(0, 10).map((d) => (
                  <tr key={d}>
                    <td>
                      <button
                        className="link-button cell-link"
                        onClick={() => scope.show({ title: `${weekdayName(new Date(`${d}T12:00:00`).getDay())} ${formatDate(d)}`, from: d, to: d })}
                        title={t("Show this day's transactions")}
                      >
                        {formatDate(d)}
                      </button>
                    </td>
                    <td>{weekdayName(new Date(`${d}T12:00:00`).getDay(), "short")}</td>
                    <td className="num">{money(values[d])}</td>
                    <td aria-hidden />
                  </tr>
                ))}
                {!busiest.length && (
                  <tr>
                    <td colSpan={4} className="muted">
                      {t("No spending in these months.")}
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </ReportTable>
        </Panel>
      </div>
    </>
  );
}
