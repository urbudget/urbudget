import { useEffect, useState } from "react";
import { api } from "./bridge";
import { Modal } from "./forms";
import { useMeanwhile, usePageData } from "./ui";
import { editableAmount, evaluateAmount, monthName, money } from "./format";
import { percent, useLoanActions } from "./Planning";
import { span } from "./LoanPlanner";
import type { Comparison, Strategy } from "./loanQuote";
import { today, type Budget } from "./types";
import { t, tc } from "./i18n";
import { PrivateAmountInput, useMasked } from "./ui/privacy";
import "./loans.css";

const EXCLUDED = {
  noTerms: () => t("No loan details yet"),
  needsRepair: () => t("Its details need repair"),
  newerVersion: () => t("Set up in a newer version"),
  paidOff: () => tc("status", "Paid off"),
};

/**
 * Several debts paid from one monthly amount (Request 36, plan 9.8): every minimum first, then
 * what's left to one debt at a time, in the strategy's order, fixed at the start (loanCompare).
 * It only reads: putting a debt's figures into its plan is the person's choice, made in the plan.
 */
export function LoanCompare({ budget, close }: { budget: Budget; close: () => void }) {
  const actions = useLoanActions();
  // Hide amounts (F16): the minimums' total suggested in the empty field is an amount too.
  const masked = useMasked();
  const [limitText, setLimitText] = useState("");
  const [strategy, setStrategy] = useState<Strategy>("highestRate");
  let limit: number | null = null;
  try {
    limit = limitText.trim() ? evaluateAmount(limitText) : null;
  } catch {
    limit = null;
  }
  const asOfDate = today();
  // Without an amount, the minimums together: the comparison starts from what's needed (A6-F36).
  // The engine says what they come to, from a first read at none; the comparison shows from the
  // read at them, so the empty field never says "Enter at least that".
  const [minimums, setMinimums] = useState<number | null>(null);
  const empty = !limitText.trim();
  const ask = { asOfDate, limit: limit ?? (empty ? (minimums ?? 0) : 0), strategy };
  // Nothing typed is nothing to wait for: the read at the minimums goes at once.
  const page = usePageData<Comparison>("loanCompare", JSON.stringify(ask), (signal) => api.engineRead<Comparison>(budget, "loanCompare", ask, signal), [budget], { typed: empty ? undefined : limitText });
  const required = page.data?.required;
  useEffect(() => {
    if (required !== undefined) setMinimums(required);
  }, [required]);
  const invalid = !empty && limit === null;
  // The last comparison stays while an amount is typed: its figures change in place.
  // The first read only says what the minimums are: it's no comparison to go on showing.
  const shown = useMeanwhile(page, minimums === null ? "minimums" : "typed");
  const c = !invalid && !page.error && !(empty && minimums === null) ? shown : undefined;
  const byId = new Map(c?.debts.map((d) => [d.accountId, d]) ?? []);
  const ordered = c?.order.map((id) => byId.get(id)!).filter(Boolean) ?? [];
  const account = (id: string) => budget.accounts.find((a) => a.id === id);
  return (
    <Modal title={t("Compare debts")} close={close} wide className="loan-planner">
      <div className="form-grid">
        <label>
          {t("Each month for all of them")}
          <PrivateAmountInput aria-invalid={invalid || undefined} aria-label={t("Monthly amount for debts")} inputMode="decimal" placeholder={minimums !== null && !masked ? editableAmount(minimums) : ""} value={limitText} onChange={(e) => setLimitText(e.target.value)} />
        </label>
        <fieldset className="radio-row">
          <legend>{t("Pay extra to")}</legend>
          <label className="checkbox-label">
            <input type="radio" name="strategy" checked={strategy === "highestRate"} onChange={() => setStrategy("highestRate")} />
            {t("Highest rate first")}
          </label>
          <label className="checkbox-label">
            <input type="radio" name="strategy" checked={strategy === "smallestBalance"} onChange={() => setStrategy("smallestBalance")} />
            {t("Smallest balance first")}
          </label>
        </fieldset>
      </div>
      {c && (
        <p className="help" role="status">
          {c.unavailable === "short"
            ? t("The minimums together are {amount} a month. Enter at least that.", { amount: money(c.required) })
            : c.unavailable === "never"
              ? t("At this amount a debt never goes down: its interest is more than it's paid.")
              : c.unavailable === "tooLong"
                ? t("Paying these off takes more than 100 years at this amount.")
                : c.unavailable === "noDebts"
                  ? t("No debts with loan details to compare.")
                  : c.extra > 0
                    ? t("{extra} a month above the minimums goes to one debt at a time; when one is paid off, its payment moves to the next.", { extra: money(c.extra) })
                    : t("The minimums together, {amount} a month. When a debt is paid off, its payment moves to the next; enter more to pay them off sooner.", { amount: money(c.required) })}
        </p>
      )}
      {c && ordered.length > 0 && (
        // Debt names read as the first column, not as headings, as in the planner's table (A6-F37).
        <table className="data-table loan-compare">
          <thead>
            <tr>
              <th>{t("Order")}</th>
              <th>{t("Debt")}</th>
              <th className="num">{t("Owed")}</th>
              <th className="num">{t("Rate")}</th>
              <th className="num">{t("Minimum")}</th>
              <th className="num">{t("Paid off")}</th>
              <th className="num">{t("Interest")}</th>
              <th aria-label={t("Actions")} />
            </tr>
          </thead>
          <tbody>
            {ordered.map((d) => {
              const a = account(d.accountId);
              return (
                <tr key={d.accountId}>
                  <td className="num">{d.rank + 1}</td>
                  <th scope="row">{d.name}</th>
                  <td className="num">{money(d.owed)}</td>
                  <td className="num">{percent(d.rate)}</td>
                  <td className="num">{money(d.minimum)}</td>
                  <td className="num">{d.payoffDate ? monthName(d.payoffDate.slice(0, 7), "short") : "—"}</td>
                  <td className="num">{c.total ? money(d.interest) : "—"}</td>
                  <td className="row-actions">
                    {a && actions?.setup && (
                      <button className="link-button" onClick={() => { close(); actions.setup!(a); }}>
                        {t("Open its plan")}
                      </button>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      {c?.total && (
        <dl className="loan-facts">
          <div>
            <dt>{t("All paid off")}</dt>
            <dd>{c.total.payoffDate ? monthName(c.total.payoffDate.slice(0, 7)) : "—"}</dd>
          </div>
          <div>
            <dt>{t("Time")}</dt>
            <dd>{span(c.total.months)}</dd>
          </div>
          <div>
            <dt>{t("Interest")}</dt>
            <dd>{money(c.total.interest)}</dd>
          </div>
          {c.interestSaved !== undefined && (
            <div>
              <dt>{t("Interest saved")}</dt>
              <dd>{money(c.interestSaved)}</dd>
            </div>
          )}
        </dl>
      )}
      {c && c.excluded.length > 0 && (
        <p className="help">
          {t("Not included: {debts}.", { debts: c.excluded.map((e) => `${e.name} (${EXCLUDED[e.reason]()})`).join(", ") })}
        </p>
      )}
      {invalid ? <p className="form-error" role="alert">{t("Enter an amount like 12.50, or math like 10+2.50")}</p> : page.error && <p className="form-error" role="alert">{page.error}</p>}
      <p className="help">
        {t("Only a comparison: it changes no plan. Open a debt's plan to pay it that way. Until the 1st of next month, each debt gets only what's due, overdue payments included; the monthly amount starts then.")}
      </p>
    </Modal>
  );
}
