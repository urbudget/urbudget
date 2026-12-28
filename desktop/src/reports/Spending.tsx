import { PointControls, usePoint } from "./Inspection";
import { useMemo, useRef, useState } from "react";
import { ArrowDown, ChevronLeft, Search } from "lucide-react";
import {
  BarList,
  ColumnChart,
  Donut,
  HeatCalendar,
  Legend,
  Treemap,
  type Series,
} from "../charts/Charts";
import { formatDate, money, monthName } from "../format";
import { Tabs, useFirstWeekday, useVirtualRows } from "../ui";
import { formatCount, t, tn, weekdayNames } from "../i18n";
import {
  OTHER,
  Panel,
  ReportTable,
  SERIES,
  Tiles,
  averagedOver,
  fmt,
  groupLabel,
  lastDay,
  firstDay,
  rateText,
  share,
  sum,
  useReportColumns,
  NOTHING_OPEN,
  type Opened,
  type Scope,
} from "./shared";
import { ChangesPanel } from "./Changes";
import { BySubcategory, hasSubcategories, subcategoryCount } from "./Subcategories";

/** The spending of each category in one group, or (`group` null) of every category in a group. */
function categoryTotals(categories: Record<string, number>, scope: Scope, group: string | null) {
  const out = new Map<string, number>();
  for (const [id, v] of Object.entries(categories)) {
    const g = scope.groupOf.get(id);
    if (g && (group === null || g === group)) out.set(id, v);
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
  const totals = categoryTotals(categories, scope, null);
  const ring = scope.spendingGroups.flatMap((g) =>
    groupOrder(scope, g, totals.keys()).flatMap((id, place, order) => {
      const value = totals.get(id) ?? 0;
      return value ? [{ key: id, label: scope.nameOf.get(id) ?? id, value, color: scope.colorOf(g), tint: categoryTint(place, order.length), sub: groupLabel(g) }] : [];
    }),
  );
  return { ring, rows: [...ring].sort((a, b) => b.value - a.value) };
}

/** A list this long or longer shows its first few rows, with the rest behind "Show all", as on the phones. */
const FOLD_AT = 9,
  FOLDED = 6;

/**
 * Where spending went: by group, by category within a group, or every category on one ring; and a
 * category with subcategories opens on those (`BySubcategory`). The page can hold what is open
 * (`opened` with `onOpen`), so what is over the report follows it.
 */
export function ByCategory({ scope, opened, onOpen }: { scope: Scope; opened?: Opened; onOpen?: (opened: Opened) => void }) {
  const { data, nameOf, spendingGroups, colorOf } = scope;
  const [preview, setPreview] = useState<string | null>(null);
  const [own, setOwn] = useState(NOTHING_OPEN);
  const { group, category } = onOpen ? (opened ?? NOTHING_OPEN) : own;
  const setOpened = onOpen ?? setOwn;
  const setGroup = (group: string | null) => setOpened({ group, category: null });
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
  // The engine's spending by group; an open group's, by its categories.
  const totals = group ? categoryTotals(data.categories, scope, group) : new Map(Object.entries(data.groups));
  const all = flat ? flatCategories(data.categories, scope) : null;
  const rows: CategoryRow[] =
    all?.rows ??
    (group ? [...totals.keys()] : spendingGroups)
      .map((key) => ({
        key,
        label: group ? (nameOf.get(key) ?? key) : groupLabel(key),
        value: totals.get(key) ?? 0,
        color: group ? catColor(key) : colorOf(key),
      }))
      .filter((r) => r.value !== 0)
      .sort((a, b) => b.value - a.value);
  // The engine's figures for the whole range; an open group's are its own spending and rows.
  const total = group ? (data.groups[group] ?? 0) : data.spending;
  const groupName = group === null ? "" : groupLabel(group);
  // Every category has its own slice on the one ring; groups and a group's categories past the seventh share "Other":
  // the groups as the engine folds them (figures.rs `folds`), an open group's categories here.
  // The ring keeps the budget's order, so each slice stays in its place from one period to the next; the list ranks them.
  const other = group ? rows.filter((r) => r.color === OTHER && r.value > 0) : [];
  const folds = data.folds.groups;
  const slices = all
    ? all.ring.filter((r) => r.value > 0)
    : group
      ? [
          ...rows.filter((r) => r.color !== OTHER && r.value > 0).sort((a, b) => order.indexOf(a.key) - order.indexOf(b.key)),
          ...(other.length ? [{ key: "__other", label: t("Other"), value: sum(other.map((r) => r.value)), color: OTHER }] : []),
        ]
      : [
          ...folds.parts.flatMap((p) => (p.slot !== null && p.amount > 0 ? [{ key: p.key, label: groupLabel(p.key), value: p.amount, color: SERIES(p.slot) }] : [])),
          ...(folds.other && folds.other.amount > 0 ? [{ key: "__other", label: t("Other"), value: folds.other.amount, color: OTHER }] : []),
        ];
  const biggest = (key: string | null, label: (key: string) => string, value: number) => (key === null ? undefined : { label: label(key), value });
  const top = group
    ? rows[0]?.value > 0 ? rows[0] : undefined
    : flat
      ? biggest(data.biggestCategory, (id) => nameOf.get(id) ?? id, data.categories[data.biggestCategory ?? ""] ?? 0)
      : biggest(data.biggestGroup, groupLabel, data.groups[data.biggestGroup ?? ""] ?? 0);
  // Categories, as against groups, are what the figures count and what a row opens.
  const categories = !!group || flat;
  // A day's average is over the range's days so far (none without days).
  const perDay = group ? (data.averages.groupsPerDay[group] ?? null) : data.spendingPerDay;
  const open = (key: string) => {
    if (key === "__other") return;
    if (!categories) setGroup(key);
    else if (hasSubcategories(data, key)) setOpened({ group, category: key });
    else scope.show({ title: nameOf.get(key) ?? key, categoryId: key });
  };
  if (category !== null)
    return <BySubcategory scope={scope} category={category} group={group} onGroups={() => setOpened(NOTHING_OPEN)} onGroup={() => setGroup(group)} />;
  return (
    <>
      <Tiles
        items={[
          {
            label: group ? t("Spent in {group}", { group: groupName }) : t("Spending"),
            value: fmt(total),
            note: group
              ? t("{share} of all spending", { share: share(total, data.spending) })
              : single
                ? undefined
                : tn(n, "over {count} month", "over {count} months"),
          },
          single
            ? { label: t("Daily Average"), value: perDay === null ? "—" : fmt(perDay) }
            : { label: t("Monthly Average"), value: fmt(group ? (data.averages.groups[group] ?? 0) : data.spendingPerMonth), note: averagedOver(data) },
          {
            label: categories ? t("Top Category") : t("Top Group"),
            value: top?.label ?? "—",
            note: top ? `${fmt(top.value)} · ${share(top.value, total)}` : undefined,
          },
          {
            label: categories ? t("Categories With Spending") : t("Groups With Spending"),
            value: formatCount(group ? rows.filter((r) => r.value > 0).length : flat ? data.categoriesWithSpending : data.groupsWithSpending),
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
              <span className="muted">/</span> {groupName}
            </>
          ) : flat ? (
            t("Spending by Category")
          ) : (
            t("Spending by Group")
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
              label={group ? t("Spending in {group} by category", { group: groupName }) : flat ? t("Spending by Category") : t("Spending by Group")}
              format={fmt}
              center={{ value: money(total), label: group ? groupName : t("Spent") }}
              onSelect={open}
            />
            <div className="donut-list">
              <BarList linked={preview} onPreview={setPreview}
                rows={(rows.length < FOLD_AT || unfolded === listKey ? rows : rows.slice(0, FOLDED)).map((r) => ({
                  ...r,
                  // A category that opens on its subcategories says how many it has.
                  sub: [r.sub, categories ? subcategoryCount(data, r.key) : undefined].filter(Boolean).join(" · ") || undefined,
                  detail: share(r.value, total),
                  onSelect: () => open(r.key),
                  hint: !categories ? t("Show categories in {group}", { group: r.label })
                    : hasSubcategories(data, r.key) ? t("Show subcategories of {category}", { category: r.label })
                    : t("List these transactions"),
                }))}
                color={SERIES(0)}
                format={fmt}
                label={group ? t("Spending in {group}", { group: groupName }) : flat ? t("Spending by Category") : t("Spending by Group")}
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
          {!categories ? t("Select a group to see its categories.")
            : rows.some((r) => hasSubcategories(data, r.key)) ? t("Select a category to see its subcategories, or its transactions when it has none.")
            : t("Select a category to see its transactions.")}{" "}
          {t("Refunds reduce spending, so a category can be negative. The ring shows only groups or categories with net spending; the total and list include refunds.")}
        </p>
      </Panel>
      {data.changes && <Changes scope={scope} group={group} flat={flat} />}
    </>
  );
}

/** The engine's last month against the average of the months before it (`changes`): by group, by
 * category, or an open group's categories. */
function Changes({ scope, group, flat }: { scope: Scope; group: string | null; flat: boolean }) {
  const changes = scope.data.changes!;
  const byCategory = !!group || flat;
  return (
    <ChangesPanel
      changes={changes}
      rows={Object.entries(byCategory ? changes.categories : changes.groups)
        .filter(([key]) => !group || scope.groupOf.get(key) === group)
        .map(([key, change]) => ({ key, label: byCategory ? (scope.nameOf.get(key) ?? key) : groupLabel(key), change }))}
    />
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

type PayeeSpending = { name: string; amount: number; count: number; average: number };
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
              <td className="num">{money(p.average)}</td>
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
      Object.entries(data.payees)
        .map(([name, p]) => ({ name, ...p }))
        .sort((a, b) => b.amount - a.amount),
    [data.payees],
  );
  // The engine's: all spending, what payees with net spending took, refunds at the others.
  const total = data.spending;
  const count = data.transactionCount;
  const positive = useMemo(() => all.filter((p) => p.amount > 0), [all]);
  const positiveTotal = data.payeeSpending;
  const refunds = data.payeeRefunds;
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
      amount: money(p.average),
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
            label: t("Top Payee"),
            value: top ? top.name || t("No payee") : "—",
            note: top
              ? t("{amount} · {share} of spending shown", { amount: fmt(top.amount), share: share(top.amount, positiveTotal) })
              : undefined,
          },
          {
            label: t("Average per Transaction"),
            value: data.averagePerTransaction === null ? "—" : fmt(data.averagePerTransaction),
            note: tn(count, "{count} transaction", "{count} transactions"),
          },
          {
            label: t("Top 5 Payees"),
            value: share(data.topFivePayees, positiveTotal),
            note: t("of spending shown"),
          },
        ]}
      />
      <Panel
        title={rest.length ? tn(big.length, "Top {count} payee", "Top {count} payees") : t("Where your money goes")}
        aside={
          <span className="muted">
            {rest.length ? `${t("{share} of spending shown", { share: share(positiveTotal - restTotal, positiveTotal) })} · ` : ""}
            {t("Bigger tiles, more spent")}
          </span>
        }
      >
        {positive.length ? (
          <Treemap items={tiles} format={fmt} label={t("Spending by Payee")} onSelect={open} height={320} />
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
          title={t("All Payees")}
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
  const { data, groupOf, colorOf } = scope;
  const [mode, setMode] = useState<"groups" | "total">("groups");
  const months = data.months.map((m) => m.month);
  const point = usePoint(months);
  const [allPicked, setAllPicked] = useState(false);
  // Each month's spending by group, the groups past the seventh as one "Other", with each one's
  // average a month (the engine's `folds`).
  const { parts, other } = data.folds.groups;
  const series: (Series & { average: number })[] = [
    ...parts.flatMap((p) => (p.slot === null ? [] : [{ key: p.key, label: groupLabel(p.key), color: SERIES(p.slot), values: p.months, average: p.average ?? 0 }])),
    ...(other ? [{ key: "__other", label: t("Other"), color: OTHER, values: other.months, average: other.average ?? 0 }] : []),
  ];
  const averageOf = new Map(series.map((s) => [s.key, s.average]));
  const shown = series.filter((s) => s.values.some((v) => v !== 0));
  const totals = data.months.map((m) => m.spending);
  const nothing = !shown.length && totals.every((v) => v === 0);
  const picked = point.selected
    ? Object.entries(data.months[point.index].categories).filter(([, value]) => value !== 0).sort((a, b) => b[1] - a[1])
    : [];
  const hasRefund = picked.some(([, value]) => value < 0);
  const average = data.spendingPerMonth;
  // The engine's highest month, and its lowest among the months already over.
  const highest = data.months.find((m) => m.month === data.highestMonth);
  const lowest = data.months.find((m) => m.month === data.lowestMonth);
  // The last half of the months' average against the half before (the engine's `trend`).
  const trend = data.trend;
  const change = trend?.change ?? null;
  const table = useReportColumns("trends", (mode === "groups" ? shown.length : 0) + 1);
  return (
    <>
      <Tiles
        items={[
          { label: t("Monthly Average"), value: fmt(average), note: averagedOver(data) },
          {
            label: t("Highest Month"),
            value: highest ? fmt(highest.spending) : "—",
            note: highest && monthName(highest.month),
          },
          {
            label: t("Lowest Month"),
            value: lowest ? fmt(lowest.spending) : "—",
            note: lowest ? monthName(lowest.month) : undefined,
          },
          {
            label: t("Trend"),
            value: change === null ? "—" : rateText(change, 0, true),
            note: trend
              ? tn(trend.months, "last month against the one before", "last {count} months against the {count} before")
              : t("needs two months or more"),
            tone: trend && change !== null ? (trend.direction === "up" ? "negative" : "positive") : undefined,
          },
        ]}
      />
      <Panel
        title={t("Spending by Month")}
        aside={!nothing &&
          <Tabs<"groups" | "total">
            label={t("Show")}
            value={mode}
            onChange={setMode}
            tabs={[
              { id: "groups", label: t("By Group") },
              { id: "total", label: t("Total") },
            ]}
          />
        }
      >
        {nothing ? (
          <p className="empty-state compact">{t("No spending in these months.")}</p>
        ) : (
          <>
            <PointControls point={point}>{point.selected && <>{t("Spending")} {money(totals[point.index])}</>}</PointControls>
            {/* The pinned month's categories, largest first, each opening its transactions that month. */}
            {picked.length > 0 && (
              <div className="point-breakdown" key={point.selected}>
                <BarList
                  label={t("Spending by Category")}
                  signed={hasRefund}
                  color={SERIES(0)}
                  format={fmt}
                  rows={(allPicked || picked.length < FOLD_AT ? picked : picked.slice(0, FOLDED)).map(([id, value]) => {
                    const group = groupOf.get(id) ?? "";
                    return {
                      key: id,
                      label: scope.nameOf.get(id) ?? id,
                      sub: group ? groupLabel(group) : undefined,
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
              label={mode === "groups" ? t("Spending by month, stacked by category group") : t("Spending by Month")}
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
                          {money(averageOf.get(s.key) ?? 0)}
                        </th>
                      ))}
                    <th className="num">{money(average)}</th>
                    <th aria-hidden />
                  </tr>
                </tfoot>
              </table>
            </ReportTable>
          </>
        )}
      </Panel>
    </>
  );
}

// Arabic weekday names have no short forms.
const weekdayName = (d: number, style: "short" | "long" = "long") =>
  weekdayNames(style)?.[d] ?? new Date(2026, 1, 1 + d, 12).toLocaleDateString("en-GB", { weekday: style });

export function SpendingCalendar({ scope }: { scope: Scope }) {
  const { data } = scope;
  // The engine's calendar: the range's days through today, the days it draws, and their figures.
  const { calendar } = data;
  const weekStart = useFirstWeekday();
  const values = data.days;
  const busiest = calendar.biggestDays;
  // The week from its first day; the engine's averages are Sunday first.
  const weekdays = Array.from({ length: 7 }, (_, i) => (i + weekStart) % 7);
  const byWeekday = weekdays.map((w) => calendar.weekdays[w] ?? 0);
  const topWeekday = byWeekday.indexOf(Math.max(...byWeekday));
  const biggestDay = calendar.biggestDay;
  const table = useReportColumns("busiest-days", 2, 150);
  return (
    <>
      <Tiles
        items={[
          {
            label: t("Daily Average"),
            value: calendar.average === null ? "—" : fmt(calendar.average),
          },
          {
            label: t("No-Spend Days"),
            value: calendar.noSpendDays,
            note: tn(calendar.days, "of {count} day · {share}", "of {count} days · {share}", {
              share: share(calendar.noSpendDays, calendar.days),
            }),
          },
          {
            label: t("Highest-Spending Day"),
            value: biggestDay ? fmt(biggestDay.amount) : "—",
            note: biggestDay ? formatDate(biggestDay.date) : undefined,
          },
          {
            label: t("Highest-Spending Weekday"),
            value: biggestDay ? weekdayName(weekdays[topWeekday]) : "—",
            note: biggestDay ? t("{amount} on average", { amount: fmt(byWeekday[topWeekday]) }) : undefined,
          },
        ]}
      />
      <Panel title={t("Spending by Day")}>
        {calendar.from && calendar.to ? (
          <HeatCalendar
            from={calendar.from}
            to={calendar.to}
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
        <Panel title={t("By Day of the Week")} aside={<span className="muted">{t("Average spent")}</span>}>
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
        <Panel title={t("Highest-Spending Days")}>
          <ReportTable>
            <table className="fixed" style={table.style}>
              {table.cols}
              <thead>
                <tr>
                  <th>{t("Date")}{table.grip("label", "Date")}</th>
                  <th>{t("Weekday")}{table.grip("value", "Weekday")}</th>
                  <th className="num">{t("Spent")}{table.grip("value", "amount")}</th>
                  <th aria-hidden />
                </tr>
              </thead>
              <tbody>
                {busiest.map(({ date: d, amount }) => (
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
                    <td className="num">{money(amount)}</td>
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
