import { useState } from "react";
import { ArrowRight, ChevronLeft } from "lucide-react";
import { BarList, ColumnChart, Donut, Legend, type Series } from "../charts/Charts";
import { money } from "../format";
import { formatCount, t, tn } from "../i18n";
import { rowName, selectorOf } from "./subcategoryBreakdown";
import { PointControls, usePoint } from "./Inspection";
import { ChangesPanel } from "./Changes";
import { OTHER, Panel, SERIES, Tiles, averagedOver, firstDay, fmt, groupLabel, lastDay, share, type ReportData, type Scope, type SubcategoryFigures } from "./shared";

/** No subcategory's colour: a grey of its own, as Other's can be beside it. */
const NONE = "var(--series-plain)";
type Row = SubcategoryFigures["rows"][number];
/** A row's key in the charts: its id, or `__none` for No subcategory. */
const keyOf = (row: Row) => row.subcategoryId ?? "__none";
const colorOf = (row: Row) => (row.subcategoryId === null ? NONE : row.slot === null ? OTHER : SERIES(row.slot));

/** Whether a category opens on its subcategories: some of its spending in the range is under one.
 * Any other opens its transactions, as it always has. */
export const hasSubcategories = (data: ReportData, categoryId: string) =>
  !!data.subcategories[categoryId]?.rows.some((r) => r.subcategoryId !== null);
/** How many a category's spending is under, for its row in a list. */
export const subcategoryCount = (data: ReportData, categoryId: string) => {
  const count = data.subcategories[categoryId]?.rows.filter((r) => r.subcategoryId !== null).length ?? 0;
  return count ? tn(count, "{count} subcategory", "{count} subcategories") : undefined;
};

/**
 * A category opened in Spending by category: where its spending went by subcategory, as a group
 * shows its categories. The rows, their months, averages and change are the report's own
 * (figures.rs `Subcategories`), under the report's months, accounts and categories. Picking one
 * lists its transactions; so does See transactions for the whole category.
 */
export function BySubcategory({
  scope,
  category,
  group,
  onGroups,
  onGroup,
}: {
  scope: Scope;
  category: string;
  /** The group it was opened from; null when it was from the list of every category. */
  group: string | null;
  onGroups: () => void;
  onGroup: () => void;
}) {
  const { data } = scope;
  const [preview, setPreview] = useState<string | null>(null);
  const name = scope.nameOf.get(category) ?? category;
  const figures = data.subcategories[category];
  const rows = figures?.rows ?? [];
  const total = data.categories[category] ?? 0;
  const single = data.months.length === 1;
  const children = rows.filter((r) => r.subcategoryId !== null);
  const top = children.find((r) => r.amount > 0);
  // The ring keeps the category's own order, so a slice stays in its place from one period to the
  // next: the coloured ones, Other, and No subcategory last. The list ranks them.
  const other = figures?.other;
  const none = rows.find((r) => r.subcategoryId === null);
  const coloured = children.filter((r) => r.slot !== null).sort((a, b) => a.slot! - b.slot!);
  const slices = [
    ...coloured.map((r) => ({ key: keyOf(r), label: rowName(r), value: r.amount, color: colorOf(r) })),
    ...(other ? [{ key: "__other", label: t("Other"), value: other.amount, color: OTHER }] : []),
    ...(none ? [{ key: "__none", label: rowName(none), value: none.amount, color: NONE }] : []),
  ].filter((s) => s.value > 0);
  const open = (key: string, month?: string) => {
    const row = rows.find((r) => keyOf(r) === key);
    if (row) scope.show({ title: name, categoryId: category, subcategory: selectorOf(row), ...(month ? { from: firstDay(month), to: lastDay(month) } : {}) });
  };
  return (
    <>
      <Tiles
        items={[
          { label: t("Spent in {group}", { group: name }), value: fmt(total), note: t("{share} of all spending", { share: share(total, data.spending) }) },
          single
            ? { label: t("Daily Average"), value: figures?.averagePerDay == null ? "—" : fmt(figures.averagePerDay) }
            : { label: t("Monthly Average"), value: fmt(data.averages.categories[category] ?? 0), note: averagedOver(data) },
          { label: t("Top Subcategory"), value: top ? rowName(top) : "—", note: top && `${fmt(top.amount)} · ${share(top.amount, total)}` },
          { label: t("Subcategories With Spending"), value: formatCount(children.filter((r) => r.amount > 0).length) },
        ]}
      />
      <Panel
        title={
          <span className="report-path">
            <button className="link-button" onClick={onGroups}>
              <ChevronLeft size={15} /> {group === null ? t("All categories") : t("All groups")}
            </button>
            {group !== null && (
              <>
                <span className="muted">/</span>
                <button className="link-button" onClick={onGroup}>{groupLabel(group)}</button>
              </>
            )}
            <span className="muted">/</span> <span className="report-path-end">{name}</span>
          </span>
        }
        aside={
          <button className="secondary" onClick={() => scope.show({ title: name, categoryId: category })}>
            {t("See transactions")} <ArrowRight size={14} />
          </button>
        }
      >
        {rows.length ? (
          <div className="donut-layout">
            <Donut linked={preview} onPreview={setPreview} slices={slices}
              label={t("Spending by Subcategory")} format={fmt}
              center={{ value: money(total), label: name }}
              onSelect={(key) => open(key)}
            />
            <div className="donut-list">
              <BarList linked={preview} onPreview={setPreview}
                rows={rows.map((r) => ({
                  key: keyOf(r),
                  label: rowName(r),
                  sub: r.archived ? t("Archived") : undefined,
                  value: r.amount,
                  color: colorOf(r),
                  detail: share(r.amount, total),
                  onSelect: () => open(keyOf(r)),
                  hint: t("List these transactions"),
                }))}
                color={SERIES(0)}
                format={fmt}
                label={t("Spending by Subcategory")}
              />
            </div>
          </div>
        ) : (
          <p className="empty-state compact">{t("No spending in these months.")}</p>
        )}
        <p className="help">
          {t("Select a subcategory to see its transactions.")}{" "}
          {t("Refunds reduce spending, so a subcategory can be negative. The ring shows only those with net spending; the total and list include refunds.")}
        </p>
      </Panel>
      {data.changes && (
        <ChangesPanel
          changes={data.changes}
          rows={rows.flatMap((r) => (r.change ? [{ key: keyOf(r), label: rowName(r), change: r.change }] : []))}
        />
      )}
      {!single && rows.length > 0 && <ByMonth scope={scope} category={category} rows={rows} other={figures?.other ?? null} onOpen={open} />}
    </>
  );
}

/** The category month by month, stacked by subcategory; a month picked lists what it was spent on. */
function ByMonth({ scope, category, rows, other, onOpen }: {
  scope: Scope;
  category: string;
  rows: Row[];
  other: SubcategoryFigures["other"];
  onOpen: (key: string, month: string) => void;
}) {
  const { data } = scope;
  const months = data.months.map((m) => m.month);
  const totals = data.months.map((m) => m.categories[category] ?? 0);
  const point = usePoint(months);
  // As the ring orders them, so a colour is in the same place on both.
  const coloured = rows.filter((r) => r.slot !== null).sort((a, b) => a.slot! - b.slot!);
  const none = rows.find((r) => r.subcategoryId === null);
  const series: Series[] = [
    ...coloured.map((r) => ({ key: keyOf(r), label: rowName(r), color: colorOf(r), values: r.months })),
    ...(other ? [{ key: "__other", label: t("Other"), color: OTHER, values: other.months }] : []),
    ...(none ? [{ key: "__none", label: rowName(none), color: NONE, values: none.months }] : []),
  ].filter((s) => s.values.some((v) => v !== 0));
  const picked = point.selected ? rows.map((r) => ({ row: r, value: r.months[point.index] })).filter((r) => r.value !== 0).sort((a, b) => b.value - a.value) : [];
  const hasRefund = picked.some((r) => r.value < 0);
  return (
    <Panel title={t("Spending by Month")}>
      <PointControls point={point}>{point.selected && <>{t("Spending")} {money(totals[point.index])}</>}</PointControls>
      {picked.length > 0 && (
        <div className="point-breakdown" key={point.selected}>
          <BarList
            label={t("Spending by Subcategory")}
            signed={hasRefund}
            color={SERIES(0)}
            format={fmt}
            rows={picked.map(({ row, value }) => ({
              key: keyOf(row),
              label: rowName(row),
              value,
              color: colorOf(row),
              detail: hasRefund ? undefined : share(value, totals[point.index]),
              onSelect: () => onOpen(keyOf(row), point.selected!),
              hint: t("List these transactions"),
            }))}
          />
        </div>
      )}
      <ColumnChart
        selection={point}
        months={months}
        series={series}
        average={{ label: t("Average"), value: data.averages.categories[category] ?? 0 }}
        label={t("Spending by Month")}
        format={fmt}
      />
      <Legend items={series.map((s) => ({ label: s.label, color: s.color }))} />
    </Panel>
  );
}
