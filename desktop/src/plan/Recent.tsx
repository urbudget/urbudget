// A category's recent months against its target, on its Plan page: what it usually spends (the
// engine's average of its last full months, plan.rs `usual_of`), the months it spent more than its
// target asked, and a way to raise the target to what it usually spends.
import { TrendingUp } from "lucide-react";
import { monthName } from "../format";
import { t, tn } from "../i18n";
import { Tabs } from "../ui";
import { useMasked, useMoney } from "../ui/privacy";
import type { Spending } from "./model";
import "./recent.css";

/** A full month of a category's: what its target asked, and what it spent. */
export type Spent = { month: string; target: number; spent: number };
/** An everyday category's recent spending against its target (plan.rs `Usual`). */
export type Usual = { categoryId: string; months: Spent[]; amount: number; overRunning: number };

/**
 * How later months count everyday spending, for the whole planner: as the targets ask, or as recent
 * months went where a category usually spends more (it then runs short where its target doesn't cover it).
 */
export function SpendingSwitch({ spending, onSpending }: { spending: Spending; onSpending: (spending: Spending) => void }) {
  return (
    <div className="calendar-control">
      <span className="calendar-control-label" aria-hidden>
        {t("Plan everyday spending")}
      </span>
      <Tabs<Spending>
        label={t("Plan everyday spending")}
        value={spending}
        onChange={onSpending}
        tabs={[
          { id: "targets", label: t("As targets ask") },
          { id: "usual", label: t("As recent months went") },
        ]}
      />
    </div>
  );
}

/** What it usually spends, in whole units, rounded up: what a raise to it asks for. */
export const usualTarget = (amount: number) => Math.ceil(amount / 100) * 100;

export function Recent({
  usual,
  target,
  spending,
  onSpending,
  onRaise,
}: {
  usual: Usual;
  /** The target in force next month: a raise is offered while it asks for less than it usually spends. */
  target: number;
  spending?: Spending;
  onSpending?: (spending: Spending) => void;
  onRaise?: (amount: number) => void;
}) {
  const money = useMoney();
  // Bars are a chart: hidden with amounts, as the Plan chart is; over-target months keep their colour.
  const masked = useMasked();
  const scale = Math.max(1, ...usual.months.map((m) => Math.max(m.spent, m.target)));
  const raiseTo = usualTarget(usual.amount);
  return (
    <section className="plan-section plan-recent">
      <h3>{t("Recent months")}</h3>
      <div className="plan-recent-head">
        <p title={t("The average of its last full months, up to three.")}>
          <span>{t("Usually spends")}</span> <strong>{money(usual.amount)}</strong>
        </p>
        {usual.overRunning > 0 && (
          <p className="plan-recent-over" role="status">
            {usual.overRunning === 1
              ? t("Over its target last month")
              : tn(usual.overRunning, "Over its target {count} month running", "Over its target {count} months running")}
          </p>
        )}
        {onRaise && raiseTo > target && (
          <button className="secondary" onClick={() => onRaise(raiseTo)}>
            <TrendingUp size={15} aria-hidden /> {t("Raise the target to {amount}", { amount: money(raiseTo) })}
          </button>
        )}
      </div>
      {spending && onSpending && <SpendingSwitch spending={spending} onSpending={onSpending} />}
      <ul className="plan-recent-months">
        <li className="plan-recent-labels" aria-hidden>
          <span />
          <span />
          <span className="num">{t("Spent")}</span>
          <span className="num">{t("Target")}</span>
        </li>
        {usual.months.map((m) => {
          const over = m.target > 0 && m.spent > m.target;
          return (
            <li key={m.month} className={over ? "over" : undefined}>
              <span className="plan-recent-month">{monthName(m.month, "short")}</span>
              {masked ? (
                <span />
              ) : (
                <span className="plan-recent-bar" aria-hidden>
                  <i style={{ inlineSize: `${(Math.max(0, m.spent) / scale) * 100}%` }} />
                  {m.target > 0 && <b style={{ insetInlineStart: `${(m.target / scale) * 100}%` }} />}
                </span>
              )}
              <span className="num" aria-label={`${t("Spent")} ${money(m.spent)}`}>{money(m.spent)}</span>
              <span className="num plan-recent-target" aria-label={m.target > 0 ? `${t("Target")} ${money(m.target)}` : t("No target")}>
                {m.target > 0 ? money(m.target) : "—"}
              </span>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
