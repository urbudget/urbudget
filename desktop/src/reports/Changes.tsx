import { DivergingList, Legend } from "../charts/Charts";
import { money, monthName } from "../format";
import { today } from "../types";
import { t, tn } from "../i18n";
import { Panel, type Change, type ReportData } from "./shared";

/**
 * The last month against the average of the months before it, the ten that changed the most
 * first: groups, categories or a category's subcategories. This month, still going, is compared
 * only when the range has no other months to compare.
 */
export function ChangesPanel({ changes: { month, months }, rows }: {
  changes: NonNullable<ReportData["changes"]>;
  rows: { key: string; label: string; change: Change }[];
}) {
  const shown = rows
    .map(({ key, label, change }) => ({ key, label, value: change.change, detail: t("avg {amount}", { amount: money(change.average) }) }))
    .sort((a, b) => Math.abs(b.value) - Math.abs(a.value))
    .slice(0, 10);
  const partial = month === today().slice(0, 7);
  return (
    <Panel
      title={
        partial
          ? t("{month} so far against your average", { month: monthName(month) })
          : t("{month} against your average", { month: monthName(month) })
      }
      aside={
        <span className="muted">
          {tn(months, "the {count}-month average before it", "the {count}-month average before it")}
        </span>
      }
    >
      {shown.length ? (
        <>
          <DivergingList
            rows={shown}
            format={money}
            label={t("Change in spending in {month}", { month: monthName(month) })}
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
