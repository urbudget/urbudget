import { useState } from "react";
import { ChartSpline, CircleCheck, HandCoins, Landmark } from "lucide-react";
import { typeName } from "./accounts";
import { accountIn, typeIn, useAccountView } from "./accountView";
import { errorText, formatDate, money } from "./format";
import { loanTerms, percent, useLoanActions } from "./Planning";
import {
  installmentText,
  overlapText,
  payoffText,
  planOf,
  repairText,
  restoredText,
  reviewText,
  unavailableText,
  owedIncludesText,
  useLoanQuote,
  useRepairChoices,
  waivedPartText,
  waivedText,
  waivePartText,
  withIds,
  type LoanRead,
  type LoanWrite,
} from "./loanQuote";
import { today, type Account, type Budget, type Category, type LoanTerms } from "./types";
import { t } from "./i18n";
import { workflow, type Step } from "./steps";
import { ReviewDeclined } from "./EditReview";
import "./loans.css";

/**
 * What needs a look on a loan (Request 36), each with what fixes it: a payment that came without
 * its interest, an estimate no longer needed, a payment that went to the next installment. Every
 * fix is a typed write with brief 01's review; nothing is fixed by itself.
 */
function LoanIssues({ quote, budget }: { quote: LoanRead; budget: Budget }) {
  const actions = useLoanActions();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const loan = quote.loanAccountId;
  // The engine's answers (loanRepairChoices): waivers, coverage, late extras, overlaps.
  const { choices } = useRepairChoices(budget, loan, quote.basis === "plan" && !!actions?.writes);
  const answer = (writes: LoanWrite[] | undefined, done: string) => async () => {
    if (!actions?.writes || !writes?.length || busy) return;
    setBusy(true);
    setError("");
    try {
      await actions.writes(withIds(writes), done);
    } catch (e) {
      if (!(e instanceof ReviewDeclined)) setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  const run = (method: string, params: Record<string, unknown>, done: string) => async () => {
    if (!actions?.change || busy) return;
    setBusy(true);
    setError("");
    try {
      await actions.change(method, params, done);
    } catch (e) {
      if (!(e instanceof ReviewDeclined)) setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  const waivers = choices?.waivers ?? [];
  // The engine leaves `repairs` out when there are none.
  const repairs = quote.repairs ?? [];
  if (!repairs.length && !quote.reviews.length && !waivers.length) return null;
  return (
    <>
    {waivers.length > 0 && (
      <ul className="loan-issues" aria-label={t("Waived")}>
        {waivers.map((w) => (
          <li key={w.id}>
            <span>{waivedText(w.component, { amount: money(w.amount), date: formatDate(w.dueDate) })}</span>
            <button className="link-button" disabled={busy} onClick={answer([w.restore], restoredText(w.component, { date: formatDate(w.dueDate) }))}>
              {t("Restore")}
            </button>
          </li>
        ))}
      </ul>
    )}
    {(repairs.length > 0 || quote.reviews.length > 0) && (
    <ul className="loan-issues" aria-label={t("Needs a look")}>
      {repairs.map((r, i) => (
        <li key={`r${i}`}>
          <span>{repairText(r)}</span>
          {/* An issue's answers wrap as one group, never one of them alone on a line (A6-F84). */}
          {r.kind === "missingCharge" && (
          <span className="loan-answers">
          {actions?.change && (
            <button className="link-button" disabled={busy}
              onClick={run("loanRepairCharge", { loanAccountId: loan, dueDate: r.dueDate, action: "addEstimate" }, t("Added the estimated charges."))}>
              {t("Add estimate")}
            </button>
          )}
          {choices?.missing.filter((m) => m.dueDate === r.dueDate).map((m) => (
            <span key={m.dueDate} className="loan-choices">
              {m.components.map((c) => (
                <button key={c.component} className="link-button" disabled={busy}
                  onClick={answer(c.waive, waivedPartText(c.component, { date: formatDate(m.dueDate) }))}>
                  {waivePartText(c.component, { amount: money(c.amount) })}
                </button>
              ))}
              {m.waiveAll && (
                <button className="link-button" disabled={busy} onClick={answer(m.waiveAll, t("Waived the charges for {date}.", { date: formatDate(m.dueDate) }))}>
                  {t("Waive all")}
                </button>
              )}
            </span>
          ))}
          </span>
          )}
          {r.kind === "chargeOverlap" && choices?.overlaps.filter((o) => o.dueDate === r.dueDate && o.component === r.component).map((o) => (
            <ul key={o.dueDate + o.component} className="loan-choices">
              {o.charges.map((c) => (
                <li key={c.transactionId}>
                  <span>
                    {overlapText(o.component, c.source === "generated", { amount: money(c.amount), date: formatDate(c.date) })}
                  </span>
                  {c.remove && (
                    <button className="link-button" disabled={busy} onClick={answer([c.remove], t("Removed the estimate."))}>
                      {t("Remove estimate")}
                    </button>
                  )}
                  {c.reassign && actions?.statement && (
                    <button className="link-button" disabled={busy} onClick={() => actions.statement!(c.transactionId, loan)}>
                      {t("Move to its installment…")}
                    </button>
                  )}
                </li>
              ))}
            </ul>
          ))}
          {r.kind === "competingCoverage" && choices?.coverage.filter((c) => c.scheduleId === r.scheduleId && c.scheduledDate === r.scheduledDate).map((c) => (
            <ul key={c.scheduledDate} className="loan-choices" aria-label={t("Which payment is the {amount} transfer due {date}?", { amount: money(c.amount), date: formatDate(c.scheduledDate) })}>
              {c.payments.map((p) => (
                <li key={p.transactionId}>
                  <span>{t("{amount} on {date}", { amount: money(p.amount), date: formatDate(p.date) })}</span>
                  <button className="link-button" disabled={busy}
                    onClick={answer([p.keep], t("The {date} payment is the scheduled transfer; the other stays a payment.", { date: formatDate(p.date) }))}>
                    {t("This is the transfer")}
                  </button>
                </li>
              ))}
            </ul>
          ))}
          {r.kind === "unneededCharge" && actions?.change && (
            <button className="link-button" disabled={busy}
              onClick={run("loanRepairCharge", { loanAccountId: loan, dueDate: r.dueDate, action: "delete", transactionId: r.transactionId }, t("Removed the estimate."))}>
              {t("Remove estimate")}
            </button>
          )}
        </li>
      ))}
      {quote.reviews.map((r, i) => (
        <li key={`v${i}`}>
          <span>{reviewText(r)}</span>
          {r.kind === "nextInstallment" && actions?.change && (
            <span className="loan-answers">
              <button className="link-button" disabled={busy}
                onClick={run("loanRematch", { transactionId: r.transactionId, loanAccountId: loan, match: r.dueDate }, t("Counted it toward the installment due {date}.", { date: formatDate(r.dueDate) }))}>
                {t("Count it toward the installment due {date}", { date: formatDate(r.dueDate) })}
              </button>
              <button className="link-button" disabled={busy}
                onClick={run("loanRematch", { transactionId: r.transactionId, loanAccountId: loan, match: "principal" }, t("Counted it as extra principal."))}>
                {t("Count as extra principal")}
              </button>
            </span>
          )}
          {r.kind === "lateScheduledExtra" && choices?.lateExtras.filter((l) => l.transactionId === r.transactionId && l.dueDate === r.dueDate).map((l) => (
            <span key={l.transactionId} className="loan-choices">
              <button className="link-button" disabled={busy} onClick={answer([l.principal], t("Kept the {amount} as extra principal.", { amount: money(l.extra) }))}>
                {t("Keep {amount} as extra principal", { amount: money(l.extra) })}
              </button>
              {l.next && l.nextDueDate && (
                <button className="link-button" disabled={busy}
                  onClick={answer([l.next], t("Counted the {amount} toward the installment due {date}.", { amount: money(l.extra), date: formatDate(l.nextDueDate) }))}>
                  {t("Count it toward the installment due {date}", { date: formatDate(l.nextDueDate) })}
                </button>
              )}
            </span>
          ))}
          {r.kind === "unknownCharge" && actions?.statement && (
            <button className="link-button" disabled={busy} onClick={() => actions.statement!(r.transactionId, loan)}>
              {t("Split into a statement…")}
            </button>
          )}
          {r.kind === "openOccurrence" && actions?.change && (
            <span className="loan-answers">
              <button className="link-button" disabled={busy}
                onClick={run("loanPostResidual", { scheduleId: r.scheduleId, scheduledDate: r.scheduledDate, date: today(), asOfDate: today() }, t("Entered the scheduled transfer."))}>
                {t("Enter the transfer")}
              </button>
              {actions.skipOccurrence && (
                <button className="link-button" disabled={busy} onClick={async () => {
                  if (busy) return;
                  setBusy(true);
                  setError("");
                  try {
                    await actions.skipOccurrence!(r.scheduleId, r.scheduledDate);
                  } catch (e) {
                    if (!(e instanceof ReviewDeclined)) setError(errorText(e));
                  } finally {
                    setBusy(false);
                  }
                }}>
                  {t("Skip it: a payment stood in for it")}
                </button>
              )}
            </span>
          )}
        </li>
      ))}
    </ul>
    )}
    {error && <p className="form-error" role="alert">{error}</p>}
    </>
  );
}

/** What the plan has set aside and still needs (brief 07's funding), when the loan funds from its category. */
const funding = (q: LoanRead | undefined) => {
  if (!q || q.funded === null || q.remaining === null || q.fundingTotal === null) return "";
  const parts = { funded: money(q.funded), remaining: money(q.remaining) };
  // The two add up to the month's whole amount, extra included (the engine's `fundingTotal`): when
  // that isn't what's still due of the installment named before them, the sentence says which
  // amount they're of (A6-F41).
  const month = q.fundingTotal;
  const next = q.firstOpen ? q.firstOpen.requiredRemaining : month;
  return month === next
    ? t("{funded} set aside · {remaining} still needed", parts)
    : t("{amount} planned this month: {funded} set aside · {remaining} still needed", { amount: money(month), ...parts });
};

/**
 * Where a loan stands, over its register: what's owed, the rate and payment, when it's paid off
 * and the interest still to pay, from the engine's quote for today (loanSummary), with buttons to
 * record a payment and open the planner. A debt account without loan details asks for them.
 */
export function LoanHeader({ budget, account }: { budget: Budget; account: Account }) {
  const actions = useLoanActions();
  const terms = loanTerms(budget, account.id);
  const plan = planOf(budget, account.id);
  // Its type as the engine reads it (its balance now when none is set), and whether that's a loan.
  const view = useAccountView(budget);
  const type = accountIn(view, account.id)?.accountType;
  const loanType = account.kind === "tracking" && !!type && !!typeIn(view, type)?.loan;
  const { quote, error, stale } = useLoanQuote(budget, account.id, !!terms);
  const [confirming, setConfirming] = useState(false);
  const [confirmError, setConfirmError] = useState("");
  if (!terms) {
    if (!loanType || account.archived || !actions) return null;
    return (
      <div className="loan-header loan-prompt">
        <Landmark size={18} aria-hidden />
        <p>
          <strong>{t("When will it be paid off?")}</strong>
          <span>{t("Add the interest rate and monthly payment to see the payoff date and the interest left to pay.")}</span>
        </p>
        <button className="secondary" onClick={() => actions.details(account)}>
          {t("Add loan details")}
        </button>
      </div>
    );
  }
  // What the quote says is owed (the last one while it's read again); none until it's in. A quote
  // that can't be read leaves the actions offered.
  const owed = (quote ?? stale)?.owed;
  // The rate in effect today, from the quote's saved terms.
  const rate = (quote ?? stale)?.rate;
  const owing = owed === undefined ? !!error : owed > 0;
  const paidOff = quote?.unavailable === "paidOff";
  const linked = plan?.linkedScheduleId ? budget.schedules?.find((s) => s.id === plan.linkedScheduleId) : undefined;
  const charges = !terms.monthlyFees
    ? t("Interest is added to the loan with the first payment each month.")
    : type === "mortgage"
      ? t("Interest and escrow are added to the loan with the first payment each month.")
      : t("Interest and fees are added to the loan with the first payment each month.");
  const confirm = async () => {
    if (!actions?.change || confirming) return;
    setConfirming(true);
    setConfirmError("");
    try {
      await actions.change("loanConfirmPayoff", { loanAccountId: account.id, asOfDate: today() }, t("Confirmed {account} is paid off.", { account: account.name }));
    } catch (e) {
      if (!(e instanceof ReviewDeclined)) setConfirmError(errorText(e));
    } finally {
      setConfirming(false);
    }
  };
  const problem = quote?.unavailable && !paidOff ? unavailableText(quote.unavailable) : error;
  return (
    <section className="loan-header" aria-label={t("Loan")}>
      <dl className="loan-facts">
        <div>
          <dt>{t("Owed")}</dt>
          <dd>{owed === undefined ? "" : money(Math.max(0, owed))}</dd>
        </div>
        <div>
          <dt>{t("Rate")}</dt>
          <dd>{rate === undefined ? "" : percent(rate)}</dd>
        </div>
        <div>
          <dt>{t("Payment")}</dt>
          <dd>{money(quote?.estimate?.regularMonthly ?? plan?.acceptedMonthly ?? terms.monthlyPayment)}</dd>
        </div>
        <div>
          <dt>{t("Paid off")}</dt>
          <dd>{payoffText(quote)}</dd>
        </div>
        <div>
          <dt>{t("Interest to pay")}</dt>
          <dd>{quote?.estimate ? money(quote.estimate.remainingInterest) : paidOff ? money(0) : quote ? "—" : ""}</dd>
        </div>
      </dl>
      {/* A6-F8: "Owed" is the quote's, which is more than the register while an estimate isn't saved. */}
      {owedIncludesText(quote) && <p className="loan-status">{owedIncludesText(quote)}</p>}
      {quote && quote.basis === "plan" && quote.firstOpen && (
        <p className={quote.firstOpen.overdue ? "loan-status warning-text" : "loan-status"} role="status">
          {installmentText(quote.firstOpen)}
          {funding(quote) && <span className="loan-funding"> {funding(quote)}</span>}
        </p>
      )}
      {paidOff && owed !== undefined && owed < 0 && (
        <p className="loan-status" role="status">
          {t("{amount} more was paid than owed: a credit on this loan.", { amount: money(-owed) })}
        </p>
      )}
      {quote && <LoanIssues quote={quote} budget={budget} />}
      {actions && (owing || (paidOff && linked && !linked.paused)) && (
        <div className="loan-actions">
          {!account.archived && owing && (
            <button className="primary" onClick={() => actions.record(account)}>
              <HandCoins size={15} aria-hidden /> {t("Record payment")}
            </button>
          )}
          {owing && (
            <button className="secondary" onClick={() => actions.plan(account)}>
              <ChartSpline size={15} aria-hidden /> {t("Payoff planner")}
            </button>
          )}
          {paidOff && linked && !linked.paused && actions.change && (
            <button className="primary" disabled={confirming} onClick={() => void confirm()}>
              <CircleCheck size={15} aria-hidden /> {t("Confirm paid off")}
            </button>
          )}
        </div>
      )}
      {confirmError && <p className="form-error" role="alert">{confirmError}</p>}
      <p className="loan-note">
        {problem ? <span className="warning-text">{problem}</span> : <span>{charges}</span>}
        {actions && (
          <button className="link-button" onClick={() => actions.details(account)}>
            {t("Edit loan details")}
          </button>
        )}
      </p>
      {!loanType && type && (
        <p className="loan-note">
          <span>
            {t("This account is set as {type}. Change its type to a loan, such as Personal loan, to list it with your debts.", {
              type: typeName(type).toLowerCase(),
            })}
          </span>
        </p>
      )}
    </section>
  );
}

function CategoryLoan({
  budget,
  category,
  terms,
  account,
  transform,
  onSaved,
  month,
}: {
  budget: Budget;
  category: Category;
  terms: LoanTerms;
  account: Account;
  transform: (steps: Step[]) => Promise<unknown>;
  onSaved: (message: string) => void;
  month: string;
}) {
  const actions = useLoanActions();
  const { quote, error, stale } = useLoanQuote(budget, account.id, true);
  const plan = planOf(budget, account.id);
  // The quote's (the last one while it's read again), as the loan's header shows it.
  const owed = (quote ?? stale)?.owed;
  const owing = owed === undefined ? !!error : owed > 0;
  const linkedGoal = category.goal?.goal_type === "LOAN";
  const [targetError, setTargetError] = useState("");
  // A monthly debt payment target of the loan's saved payment, as the engine makes one
  // (target_changes.rs `payment_target`): one without a target starts in the month shown.
  const useAsTarget = async () => {
    setTargetError("");
    try {
      await transform([workflow({ type: "setTarget", categoryId: category.id, loanPayment: { accountId: account.id, month } })]);
    } catch (e) {
      if (!(e instanceof ReviewDeclined)) setTargetError(errorText(e));
      return;
    }
    onSaved(
      t("Set {category}'s target to the {amount} {account} payment.", {
        category: category.name,
        amount: money(terms.monthlyPayment),
        account: account.name,
      }),
    );
  };
  const open = actions?.setup ?? actions?.plan;
  return (
    <section className="loan-category" aria-label={t("{account} loan", { account: account.name })}>
      <h3>
        <Landmark size={13} aria-hidden /> {t("Pays {account}", { account: account.name })}
      </h3>
      <dl className="detail-list">
        <div>
          <dt>{t("Still owed")}</dt>
          <dd>{owed === undefined ? "" : money(Math.max(0, owed))}</dd>
        </div>
        <div>
          <dt>{t("Paid off")}</dt>
          <dd>{payoffText(quote)}</dd>
        </div>
        <div>
          <dt>{t("Monthly payment")}</dt>
          <dd>{money(quote?.estimate?.regularMonthly ?? plan?.acceptedMonthly ?? terms.monthlyPayment)}</dd>
        </div>
      </dl>
      {owedIncludesText(quote) && <p className="help">{owedIncludesText(quote)}</p>}
      {quote?.basis === "plan" && quote.firstOpen && (
        <p className={quote.firstOpen.overdue ? "help warning-text" : "help"}>
          {installmentText(quote.firstOpen)} {funding(quote)}
        </p>
      )}
      {actions && (
        <div className="button-row">
          {!account.archived && owing && (
            <button className="primary" onClick={() => actions.record(account)}>
              <HandCoins size={15} aria-hidden /> {t("Record payment")}
            </button>
          )}
          {owing && (
            <button className="secondary" onClick={() => actions.plan(account)}>
              {t("Open planner")}
            </button>
          )}
        </div>
      )}
      {linkedGoal || plan ? (
        // The plan sets what the category asks for: edit the plan, never a payment target beside it.
        open && owing && (
          <button className="link-button" onClick={() => open(account)}>
            {t("Edit plan")}
          </button>
        )
      ) : (
        <>
          {open && owing && (
            <button className="link-button" onClick={() => open(account)}>
              {t("Set up payoff plan")}
            </button>
          )}
          {quote?.offersPaymentTarget && (
            <button className="link-button" onClick={() => void useAsTarget()}>
              {t("Use this payment as target")}
            </button>
          )}
        </>
      )}
      {targetError && <p className="form-error" role="alert">{targetError}</p>}
    </section>
  );
}

/** A loan's payment category, in the budget's inspector: the loans it pays and their actions. */
export function CategoryLoans({
  budget,
  category,
  transform,
  onSaved,
  month = today().slice(0, 7),
}: {
  budget: Budget;
  category: Category;
  /** Saves engine steps as one edit (useBudget's `transform`): the payment as the category's target. */
  transform: (steps: Step[]) => Promise<unknown>;
  onSaved: (message: string) => void;
  /** The month shown ("YYYY-MM"): a new target from the payment starts in it. */
  month?: string;
}) {
  const loans = (budget.loans ?? []).flatMap((terms) => {
    const account = terms.categoryId === category.id && budget.accounts.find((a) => a.id === terms.accountId);
    return account ? [{ terms, account }] : [];
  });
  return loans.map(({ terms, account }) => (
    <CategoryLoan
      key={account.id}
      budget={budget}
      category={category}
      terms={terms}
      account={account}
      transform={transform}
      onSaved={onSaved}
      month={month}
    />
  ));
}
