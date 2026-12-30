import { useState, type ReactNode } from "react";
import { ChevronRight, CircleCheck, CircleHelp } from "lucide-react";
import { openExplain } from "./guideState";
import { QuickAssignError, QuickGroups, quickEffect, useQuickAssign, type UnderfundedChoice } from "./QuickAssign";
import { money, monthOnly, shiftMonth } from "./format";
import type { Budget, Summary } from "./types";
import { PageProgress, Reveal, SlowSpinner, Steady } from "./ui";
import { useMasked } from "./ui/privacy";
import { t, tn } from "./i18n";

/** A budget view the panel can show: the categories it counts, as the filter tabs count them. */
export type MonthView = "underfunded" | "overfunded" | "overspent";

const OPEN_KEY = "lb:inspector:open";
type Folds = { more?: boolean; sums?: boolean };
const readFolds = (): Folds => {
  try {
    return JSON.parse(localStorage.getItem(OPEN_KEY) ?? "{}") as Folds;
  } catch {
    return {};
  }
};
/** Whether one of the panel's folds is open, remembered on this computer (Reset layout forgets it). */
function useFold(key: keyof Folds): [boolean, () => void] {
  const [open, setOpen] = useState(() => !!readFolds()[key]);
  const toggle = () => {
    setOpen(!open);
    try {
      localStorage.setItem(OPEN_KEY, JSON.stringify({ ...readFolds(), [key]: !open }));
    } catch {
      // Without storage it stays as it is until the app closes.
    }
  };
  return [open, toggle];
}

/** A fold's button: a chevron that turns, its title, and what to see without opening it. */
function Fold({ open, toggle, title, aside, children, id }: { open: boolean; toggle: () => void; title: string; aside?: ReactNode; children: ReactNode; id: string }) {
  return (
    <section className={`inspector-fold${open ? " open" : ""}`}>
      {/* The chevron at the end, so the title keeps the edge of the panel's other headings. */}
      <button className="fold-head" aria-expanded={open} aria-controls={id} onClick={toggle}>
        <span className="fold-title">{title}</span>
        {aside && <span className="fold-aside">{aside}</span>}
        <ChevronRight size={14} className="fold-chevron" aria-hidden />
      </button>
      <Reveal open={open}>
        <div id={id} className="fold-body">
          {children}
        </div>
      </Reveal>
    </section>
  );
}

/**
 * The month with no category selected (Request 68). It leads with what most people come for:
 * how much of the month's targets is funded, what's still needed with one button to fund it, and
 * what's held beyond the targets. Expected income sits beside the targets it's compared with.
 * The other Quick assign options and how Available adds up fold away, remembered open for
 * those who use them; selecting categories gives Quick assign for just those.
 */
export function MonthOverview({
  budget,
  budgetId,
  summary,
  month,
  visibleIds,
  onAutoAssign,
  onShowView,
  income,
  recent,
}: {
  budget: Budget;
  budgetId: string;
  summary: Summary;
  month: string;
  visibleIds: string[];
  onAutoAssign: (mode: string, label: string, ids: string[], all: boolean, change: number, asOfMonth: string, underfunded?: UnderfundedChoice) => void;
  /** Shows the budget's categories in one of the filter tabs. */
  onShowView?: (view: MonthView) => void;
  /** Expected income beside the month's targets. */
  income: ReactNode;
  /** The month's recent changes. */
  recent: ReactNode;
}) {
  const qa = useQuickAssign({
    budget,
    budgetId,
    month,
    ids: visibleIds,
    all: true,
    readyToAssign: summary.readyToAssign,
    onApply: (mode, label, change, asOfMonth, underfunded) => onAutoAssign(mode, label, visibleIds, true, change, asOfMonth, underfunded),
  });
  const [more, toggleMore] = useFold("more");
  const [sums, toggleSums] = useFold("sums");
  // The month's targets in the engine's figures (domain.rs MonthFunding): the same as each row's
  // and the filter tabs', and Return to Unassigned returns `extra`.
  const f = summary.monthFunding;
  const percent = f.percent;
  const carried = summary.carried;
  // Uncategorized has no carryover or assignment; its current spending belongs in both totals.
  const activity = summary.activityWithUncategorized;
  const available = summary.availableWithUncategorized;
  const fund = quickEffect(qa, "underfunded");
  // What Fund targets would assign: all that's needed, or what Unassigned can give of it.
  const covers = Math.max(0, fund.change);
  const calculating = !qa.shown && !qa.error;
  // Hidden amounts: no "+" or "−" before the mask to say which way it goes (its colour stays).
  const masked = useMasked();
  const Op = ({ n }: { n: number }) => (masked ? null : <span className="op">{n < 0 ? "−" : "+"}</span>);
  // Another month's panel comes whole: a line that depends on what can be assigned (what Unassigned
  // covers) would otherwise drop out and come back, moving everything under it.
  return (
    <Steady waiting={calculating}>
      <div className="inspector-head">
        <div>
          <h2>{t("This month")}</h2>
          <p>{t("Select categories to see their details.")}</p>
        </div>
      </div>
      <section className={`month-funding${qa.slow && qa.shown ? " stale" : ""}`} aria-label={t("Targets")} aria-busy={!qa.preview && !qa.error}>
        <PageProgress active={qa.slow && qa.held} />
        <div className="funding-head">
          <h3>{t("Targets")}</h3>
          {f.targets > 0 && <span className="funding-count">{t("{met} of {count} funded", { met: f.met, count: f.targets })}</span>}
        </div>
        {f.targets > 0 && (
          <div
            className={`funding-bar${percent >= 100 ? " full" : ""}`}
            role="progressbar"
            aria-label={t("Targets funded")}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={percent}
            aria-valuetext={t("{percent}% funded", { percent })}
          >
            <span style={{ width: `${percent}%` }} />
          </div>
        )}
        {f.needed > 0 ? (
          <>
            <div className="funding-need">
              <p>
                <strong>{money(f.needed)}</strong>{" "}
                <span>{t("still needed this month")}</span>
              </p>
              <button className="primary" disabled={qa.error || qa.held || fund.none || covers === 0} onClick={() => qa.open("underfunded", t("Fund targets"))}>
                {calculating ? <SlowSpinner size={12} label={t("Calculating")} /> : t("Fund targets")}
              </button>
            </div>
            {qa.shown && !qa.error && (covers === 0 || fund.none) ? (
              <p className="funding-note">{t("Unassigned has nothing left to fund them. Move money from a category that has more than it needs.")}</p>
            ) : (
              qa.shown && !qa.error && covers < f.needed && <p className="funding-note">{t("Unassigned covers {amount} of it.", { amount: money(covers) })}</p>
            )}
            {f.overspent > 0 && (
              <p className="funding-note over">
                <span>
                  {tn(f.overspentCount, "Includes {amount} overspent in {count} category.", "Includes {amount} overspent in {count} categories.", { amount: money(f.overspent) })}
                </span>
                {onShowView && (
                  <button className="link-button" aria-label={t("Show overspent categories")} onClick={() => onShowView("overspent")}>
                    {t("Show")}
                  </button>
                )}
              </p>
            )}
          </>
        ) : f.targets > 0 ? (
          <p className="target-status">
            <CircleCheck size={14} /> <span>{t("This month's funding is complete")}</span>
          </p>
        ) : (
          <p className="help">{t("No targets yet. Give a category a target, and this shows how much of the month's targets is funded.")}</p>
        )}
        {f.extraCount > 0 && (
          <div className="funding-extra">
            <span>
              {tn(f.extraCount, "{count} category has {amount} more than needed.", "{count} categories have {amount} more than needed.", {
                amount: <strong>{money(f.extra)}</strong>,
              })}
            </span>
            <span className="funding-actions">
              {onShowView && (
                <button className="link-button" aria-label={t("Show categories with more than needed")} onClick={() => onShowView("overfunded")}>
                  {t("Show")}
                </button>
              )}
              <button
                className="link-button"
                disabled={qa.error || qa.held || quickEffect(qa, "reduceOverfunding").none}
                onClick={() => qa.open("reduceOverfunding", t("Return to Unassigned"))}
              >
                {t("Return to Unassigned")}
              </button>
            </span>
          </div>
        )}
        <QuickAssignError qa={qa} />
        <div className="funding-income">{income}</div>
        {!!summary.depositTransfers && <div className="funding-head">
          <span>{t("Term deposits")} · {t("Unassigned")}</span><strong>{money(summary.depositTransfers)}</strong>
        </div>}
      </section>
      <Fold
        id="month-more-assign"
        open={more}
        toggle={toggleMore}
        title={t("More ways to assign")}
        aside={calculating ? <SlowSpinner size={12} label={t("Calculating")} /> : undefined}
      >
        <div className={`quick-assign${qa.slow && qa.shown ? " stale" : ""}`} aria-label={t("Quick assign")}>
          <p className="quick-hint">{t("Each option shows its changes before anything is assigned. Select categories to use them for just those.")}</p>
          {/* Fund targets and Return to Unassigned are the Targets card's own buttons. */}
          <QuickGroups qa={qa} groups={["history", "cleanup"]} skip={["reduceOverfunding"]} />
        </div>
      </Fold>
      <Fold id="month-sums" open={sums} toggle={toggleSums} title={t("How Available adds up")} aside={money(available)}>
        <dl className="month-flow" aria-label={t("How Available adds up")}>
          <div>
            <dt title={t("From {month}", { month: monthOnly(shiftMonth(month, -1)) })}>{t("Carried over")}</dt>
            <dd>{money(carried)}</dd>
          </div>
          <div>
            <dt>{t("Assigned")}</dt>
            <dd>
              <Op n={summary.assigned} />
              {money(Math.abs(summary.assigned))}
            </dd>
          </div>
          <div>
            <dt title={t("Includes uncategorized spending and movements into and out of credit-card payment reserves.")}>{t("Activity")}</dt>
            <dd>
              <Op n={activity} />
              {money(Math.abs(activity))}
            </dd>
          </div>
          <div className="total">
            <dt>{t("Available")}</dt>
            <dd className={available < 0 ? "negative" : ""}>{money(available)}</dd>
          </div>
        </dl>
        {budget.categories.some((c) => c.paymentAccountId) && (
          <p className="help">{t("Activity includes credit-card payment reserves. See Reports for purchases and refunds.")}</p>
        )}
        <button className="link-button inspector-explain" onClick={() => openExplain({ kind: "unassigned" })}>
          <CircleHelp size={14} aria-hidden /> {t("How Unassigned adds up")}
        </button>
      </Fold>
      {recent}
      {qa.dialog}
    </Steady>
  );
}
