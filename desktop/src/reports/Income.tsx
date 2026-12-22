import { PointControls, usePoint } from "./Inspection";
import { firstDay, lastDay } from "./shared";
import { useState } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import { BarList, ColumnChart, Donut, Legend, LinesChart } from "../charts/Charts";
import { money, monthName } from "../format";
import { ltr, t, tn } from "../i18n";
import {
  Panel,
  ReportTable,
  OTHER,
  SERIES,
  SectionRow,
  Tiles,
  fmt,
  groupLabel,
  rateText,
  share,
  signed,
  sum,
  useReportColumns,
  type Scope,
} from "./shared";

const percent = (v: number) => ltr(`${v}%`);

/** Income against spending at the budget boundary, including categorized tracking transfers. */
export function IncomeExpense({ scope }: { scope: Scope }) {
  const { data, groupOf, nameOf, spendingGroups } = scope;
  const [open, setOpen] = useState<Set<string>>(new Set());
  const months = data.months.map((m) => m.month);
  const point = usePoint(months);
  const month = data.months[point.index];
  const averages = data.averages;
  // The engine's surplus figures: each month's, its rate and running total, and the range's.
  const net = data.months.map((m) => m.netIncome);
  const kept = data.netIncome;
  const rates = data.months.map((m) => (m.surplusRate === null ? null : Math.round(m.surplusRate / 100) / 10));
  const cumulative = data.months.map((m) => m.runningNetIncome);
  const sources = Object.entries(data.incomeSources).sort((a, b) => b[1] - a[1]);
  const groupRows = spendingGroups
    .map((g) => {
      const ids = Object.keys(data.categories).filter((id) => groupOf.get(id) === g);
      return {
        group: g,
        values: data.months.map((m) => m.groups[g] ?? 0),
        categories: ids
          .map((id) => ({ id, values: data.months.map((m) => m.categories[id] ?? 0) }))
          .sort((a, b) => sum(b.values) - sum(a.values)),
      };
    })
    .filter((g) => g.values.some((v) => v !== 0));
  const table = useReportColumns("income-expense", months.length + 2);
  // Each row's total, and its average a month as the engine works it out.
  const cells = (values: number[], average: number, strong = false) => (
    <>
      {values.map((v, i) => (
        <td key={months[i]} data-picked={months[i] === point.selected} className={`num${v < 0 && strong ? " negative" : ""}`}>
          {strong ? <strong>{money(v)}</strong> : money(v)}
        </td>
      ))}
      <td className="num">
        <strong>{money(sum(values))}</strong>
      </td>
      <td className="num">{money(average)}</td>
      <td aria-hidden />
    </>
  );
  return (
    <>
      <Tiles
        items={[
          { label: t("Income"), value: fmt(data.income), note: t("{amount} a month", { amount: fmt(data.incomePerMonth) }) },
          { label: t("Spending"), value: fmt(data.spending), note: t("{amount} a month", { amount: fmt(data.spendingPerMonth) }) },
          {
            label: t("Budget surplus"),
            value: fmt(kept),
            tone: kept < 0 ? "negative" : "positive",
            note: t("{amount} a month", { amount: signed(data.surplusPerMonth) }),
          },
          {
            label: t("Budget surplus rate"),
            value: data.surplusRate === null ? "—" : rateText(data.surplusRate),
            note: t("surplus as a share of income"),
          },
          {
            label: t("Positive-surplus months"),
            value: t("{count} of {total}", { count: data.surplusMonths, total: data.months.length }),
            note: data.bestMonth ? t("best: {month}", { month: monthName(data.bestMonth) }) : undefined,
          },
        ]}
      />
      <p className="help">
        {t("Transfers to investment accounts leave budget surplus unchanged. Categorized loan payments can reduce it.")}
        {scope.someCategories && ` ${t("Income stays included; spending reflects the chosen categories.")}`}
      </p>
      <Panel title={t("Income and spending by month")}>
        <PointControls point={point}>{month && <>{t("Income")} {money(month.income)} · {t("Spending")} {money(month.spending)} · {t("Budget surplus")} {signed(month.netIncome)}</>}</PointControls>
        <ColumnChart selection={point}
          months={months}
          grouped
          series={[
            { key: "income", label: t("Income"), color: SERIES(0), values: data.months.map((m) => m.income) },
            { key: "spending", label: t("Spending"), color: SERIES(1), values: data.months.map((m) => m.spending) },
          ]}
          line={{ label: t("Budget surplus"), color: "var(--text)", values: net }}
          label={t("Income and spending side by side each month, with budget surplus as a line")}
          format={fmt}
        />
        <Legend
          items={[
            { label: t("Income"), color: SERIES(0) },
            { label: t("Spending"), color: SERIES(1) },
            { label: t("Budget surplus"), color: "var(--text)", line: true },
          ]}
        />
      </Panel>
      <div className="report-pair">
        <Panel title={t("Budget surplus rate")} aside={<span className="muted">{t("Surplus as a share of income")}</span>}>
          <LinesChart selection={point}
            keys={months}
            series={[{ key: "rate", label: t("Budget surplus rate"), color: SERIES(0), values: rates }]}
            label={t("Budget surplus each month, as a percentage of income")}
            format={percent}
            axisFormat={percent}
            height={200}
          />
        </Panel>
        <Panel title={t("Cumulative budget surplus")} aside={<span className="muted">{t("Surplus added up")}</span>}>
          <LinesChart selection={point}
            keys={months}
            series={[{ key: "surplus", label: t("Cumulative budget surplus"), color: SERIES(2), values: cumulative }]}
            label={t("Budget surplus added up month by month")}
            format={fmt}
            height={200}
          />
        </Panel>
      </div>
      <Panel title={t("Income and spending")} aside={<span className="muted">{t("Select a group to see its categories")}</span>}>
        <ReportTable wide>
          <table className="fixed" style={table.style}>
            {table.cols}
            <thead>
              <tr>
                <th>{t("Source or group")}{table.grip("label", "Name")}</th>
                {months.map((m) => (
                  <th key={m} className="num">
                    <button className="link-button" onClick={() => point.onSelect(m)}>{monthName(m, "short")}</button>
                    {table.grip("value", "amount")}
                  </th>
                ))}
                <th className="num">{t("Total")}{table.grip("value", "amount")}</th>
                <th className="num">{t("Average")}{table.grip("value", "amount")}</th>
                <th aria-hidden />
              </tr>
            </thead>
            <tbody>
              <SectionRow title={t("Income")} columns={months.length + 4} />
              {sources.map(([payee]) => (
                <tr key={`in-${payee}`}>
                  <td><button className="link-button" onClick={() => scope.show({title:payee || t("No payee"), payee,income:true, ...(month ? {from:firstDay(month.month),to:lastDay(month.month)} : {})})}>{payee || t("No payee")}</button></td>
                  {cells(data.months.map((m) => m.incomeSources[payee] ?? 0), averages.incomeSources[payee] ?? 0)}
                </tr>
              ))}
              <tr className="total-row">
                <td>{t("Total income")}</td>
                {cells(
                  data.months.map((m) => m.income),
                  data.incomePerMonth,
                  true,
                )}
              </tr>
              <SectionRow title={t("Spending")} columns={months.length + 4} />
              {groupRows.map((g) => {
                const expanded = open.has(g.group);
                return [
                  <tr key={`g-${g.group}`} className="group-line">
                    <td>
                      <button
                        className="link-button"
                        aria-expanded={expanded}
                        onClick={() =>
                          setOpen((s) => {
                            const next = new Set(s);
                            if (!next.delete(g.group)) next.add(g.group);
                            return next;
                          })
                        }
                      >
                        {expanded ? <ChevronDown size={14} /> : <ChevronRight size={14} />} {groupLabel(g.group)}
                      </button>
                    </td>
                    {cells(g.values, averages.groups[g.group] ?? 0)}
                  </tr>,
                  ...(expanded
                    ? g.categories.map((c) => (
                        <tr key={`c-${c.id}`} className="child-line">
                          <td>{nameOf.get(c.id) ?? c.id}</td>
                          {cells(c.values, averages.categories[c.id] ?? 0)}
                        </tr>
                      ))
                    : []),
                ];
              })}
              <tr className="total-row">
                <td>{t("Total spending")}</td>
                {cells(
                  data.months.map((m) => m.spending),
                  data.spendingPerMonth,
                  true,
                )}
              </tr>
              <tr className="net-row">
                <td>{t("Budget surplus")}</td>
                {cells(net, data.surplusPerMonth, true)}
              </tr>
              <tr className="net-row">
                <td>{t("Budget surplus rate")}</td>
                {rates.map((r, i) => (
                  <td key={months[i]} data-picked={months[i] === point.selected} className={`num${r !== null && r < 0 ? " negative" : ""}`}>
                    {r === null ? "—" : percent(r)}
                  </td>
                ))}
                <td className="num">
                  <strong>{data.surplusRate === null ? "—" : rateText(data.surplusRate)}</strong>
                </td>
                <td className="num" />
                <td aria-hidden />
              </tr>
            </tbody>
          </table>
        </ReportTable>
      </Panel>
    </>
  );
}

/** Where income comes from: sources ranked, as a whole and month by month. */
export function IncomeBreakdown({ scope }: { scope: Scope }) {
  const { data } = scope;
  const [preview,setPreview] = useState<string | null>(null);
  const all = Object.entries(data.incomeSources).map(([name, value]) => ({
    key: name,
    label: name || t("No payee"),
    value,
  }));
  const negative = all.filter((s) => s.value < 0).sort((a, b) => a.value - b.value);
  // The engine's sources that gave money, largest first, the first seven with their own colour and
  // the rest folded into "Other sources" (figures.rs `folds`).
  const { parts, other } = data.folds.incomeSources;
  const positive = parts.map((p) => ({ key: p.key, label: p.key || t("No payee"), value: p.amount, color: p.slot === null ? OTHER : SERIES(p.slot) }));
  // The engine's: what the sources that gave money gave, and what was taken out at the others.
  const total = data.incomeReceived;
  const months = data.months.map((m) => m.month);
  const point = usePoint(months);
  const month = data.months[point.index];
  const openSource = (key: string) => {
    scope.show({title:key || t("No payee"), payee:key, income:true, ...(month ? {from:firstDay(month.month),to:lastDay(month.month)} : {})});
  };
  const series = [
    ...parts.flatMap((p) => (p.slot === null ? [] : [{ key: p.key, label: p.key || t("No payee"), color: SERIES(p.slot), values: p.months }])),
    ...(other ? [{ key: "__other", label: t("Other sources"), color: OTHER, values: other.months }] : []),
  ];
  const table = useReportColumns("income-sources", 4, 200);
  const top = data.biggestSource === null ? undefined
    : { label: data.biggestSource || t("No payee"), value: data.incomeSources[data.biggestSource] ?? 0 };
  return (
    <>
      <Tiles
        items={[
          {
            label: t("Income"),
            value: fmt(data.income),
            note: negative.length
              ? t("after {amount} taken out", { amount: fmt(data.incomeTakenOut) })
              : tn(positive.length, "from {count} source", "from {count} sources"),
          },
          { label: t("Monthly average"), value: fmt(data.incomePerMonth) },
          {
            label: t("Largest source"),
            value: top?.label ?? "—",
            note: top ? `${fmt(top.value)} · ${share(top.value, total)}` : undefined,
          },
          { label: t("Months with income"), value: t("{count} of {total}", { count: data.incomeMonths, total: data.months.length }) },
        ]}
      />
      <Panel title={t("Where your income comes from")}>
        {positive.length ? (
          <div className="donut-layout">
            <Donut
              slices={positive} linked={preview} onPreview={setPreview} onSelect={openSource}
              label={t("Income by source")}
              format={fmt}
              center={{ value: money(total), label: t("Positive sources") }}
            />
            <BarList
              linked={preview} onPreview={setPreview} rows={positive.map((s) => ({ ...s, onSelect:() => openSource(s.key), detail: share(s.value, total) }))}
              color={SERIES(0)}
              format={fmt}
              label={t("Income by source")}
            />
          </div>
        ) : (
          <p className="empty-state compact">{t("No income in these months.")}</p>
        )}
        {negative.length > 0 && (
          <p className="help">{t("The charts show positive source contributions. The income total and source table include amounts taken out of Unassigned.")}</p>
        )}
      </Panel>
      {positive.length > 0 && (
        <Panel title={t("Income by month")}>
          <PointControls point={point}>{month && <>{t("Income")} {money(month.income)}</>}</PointControls>
          <ColumnChart selection={point} months={months} series={series} label={t("Income each month, stacked by source")} format={fmt} />
          <Legend items={series.map((s) => ({ label: s.label, color: s.color }))} />
        </Panel>
      )}
      <Panel title={t("Sources")}>
        <ReportTable>
          <table className="fixed" style={table.style}>
            {table.cols}
            <thead>
              <tr>
                <th>{t("Source")}{table.grip("label", "Source")}</th>
                <th className="num">{t("Total")}{table.grip("value", "amount")}</th>
                <th className="num">{t("Monthly average")}{table.grip("value", "amount")}</th>
                <th className="num">{t("Share")}{table.grip("value", "amount")}</th>
                <th className="num">{t("Months")}{table.grip("value", "amount")}</th>
                <th aria-hidden />
              </tr>
            </thead>
            <tbody>
              {[...positive, ...negative].map((s) => (
                <tr key={s.key}>
                  <td>
                    <button
                      className="link-button cell-link"
                      onClick={() => openSource(s.key)}
                      title={t("Show these transactions")}
                    >
                      {s.label}
                    </button>
                  </td>
                  <td className={`num${s.value < 0 ? " negative" : ""}`}>{money(s.value)}</td>
                  <td className="num">{money(data.averages.incomeSources[s.key] ?? 0)}</td>
                  <td className="num">{s.value > 0 ? share(s.value, total) : "—"}</td>
                  <td className="num">{data.months.filter((m) => (m.incomeSources[s.key] ?? 0) !== 0).length}</td>
                  <td aria-hidden />
                </tr>
              ))}
            </tbody>
          </table>
        </ReportTable>
        {negative.length > 0 && (
          <p className="help">
            {t("Negative sources are amounts explicitly taken from Unassigned, such as a reconciliation adjustment or a transfer to a tracking account assigned to Unassigned.")}
          </p>
        )}
      </Panel>
    </>
  );
}

/**
 * Flows across the budget-account boundary, based on recorded account movements. Credit purchases
 * and tracking transfers count; transfers between budget accounts do not.
 */
export function CashFlow({ scope }: { scope: Scope }) {
  const { data } = scope;
  const months = data.months.map((m) => m.month);
  const point = usePoint(months);
  const month = data.months[point.index];
  // The engine's flows: each month's, its net and running total, and the range's, and a month of each.
  const inflow = data.months.map((m) => m.inflow);
  const outflow = data.months.map((m) => m.outflow);
  const net = data.months.map((m) => m.netFlow);
  const cumulative = data.months.map((m) => m.runningNetFlow);
  const totalIn = data.inflow,
    totalOut = data.outflow;
  const table = useReportColumns("cash-flow", 4);
  return (
    <>
      <Tiles
        items={[
          { label: t("Money in"), value: fmt(totalIn), note: t("{amount} a month", { amount: fmt(data.inflowPerMonth) }) },
          { label: t("Money out"), value: fmt(totalOut), note: t("{amount} a month", { amount: fmt(data.outflowPerMonth) }) },
          { label: t("Net flow"), value: fmt(data.netFlow), tone: data.netFlow < 0 ? "negative" : "positive" },
          { label: t("Months in the black"), value: t("{count} of {total}", { count: data.flowMonths, total: months.length }) },
        ]}
      />
      <Panel title={t("Money in and out by month")}>
        <PointControls point={point}>{month && <>{t("Net")} {signed(net[point.index])}</>}</PointControls>
        <ColumnChart selection={point}
          months={months}
          series={[
            { key: "in", label: t("Money in"), color: SERIES(0), values: inflow },
            { key: "out", label: t("Money out"), color: SERIES(1), values: outflow.map((v) => -v) },
          ]}
          line={{ label: t("Net flow"), color: "var(--text)", values: net }}
          label={t("Money into budget accounts above the line, money out below, with the net as a line")}
          format={fmt}
        />
        <Legend
          items={[
            { label: t("Money in"), color: SERIES(0) },
            { label: t("Money out"), color: SERIES(1) },
            { label: t("Net flow"), color: "var(--text)", line: true },
          ]}
        />
        <p className="help">
          {t("Account movements across your budget boundary, including credit-card purchases and transfers to tracking accounts. Card payments, other transfers between budget accounts and starting balances are excluded. Split inflows and outflows may be netted; these are account movements rather than gross category splits.")}
          {scope.someCategories && ` ${t("Income stays included; spending reflects the chosen categories.")}`}
        </p>
      </Panel>
      <Panel title={t("Running total")} aside={<span className="muted">{t("Net flow added up")}</span>}>
        <LinesChart selection={point}
          keys={months}
          series={[{ key: "running", label: t("Running total"), color: SERIES(2), values: cumulative }]}
          label={t("Net flow added up month by month")}
          format={fmt}
          height={200}
        />
      </Panel>
      <Panel title={t("By month")}>
        <ReportTable>
          <table className="fixed" style={table.style}>
            {table.cols}
            <thead>
              <tr>
                <th>{t("Month")}{table.grip("label", "Month")}</th>
                <th className="num">{t("In")}{table.grip("value", "amount")}</th>
                <th className="num">{t("Out")}{table.grip("value", "amount")}</th>
                <th className="num">{t("Net")}{table.grip("value", "amount")}</th>
                <th className="num">{t("Running total")}{table.grip("value", "amount")}</th>
                <th aria-hidden />
              </tr>
            </thead>
            <tbody>
              {months.map((m, i) => (
                <tr key={m} data-picked={point.selected === m}>
                  <td><button className="link-button" onClick={() => point.onSelect(m)}>{monthName(m, "short")}</button></td>
                  <td className="num">{money(inflow[i])}</td>
                  <td className="num">{money(outflow[i])}</td>
                  <td className={`num${net[i] < 0 ? " negative" : ""}`}>{money(net[i])}</td>
                  <td className="num">{money(cumulative[i])}</td>
                  <td aria-hidden />
                </tr>
              ))}
            </tbody>
            <tfoot>
              <tr>
                <th>{t("Average")}</th>
                <th className="num">{money(data.inflowPerMonth)}</th>
                <th className="num">{money(data.outflowPerMonth)}</th>
                <th className="num">{money(data.netFlowPerMonth)}</th>
                <th className="num" />
                <th aria-hidden />
              </tr>
            </tfoot>
          </table>
        </ReportTable>
      </Panel>
    </>
  );
}
