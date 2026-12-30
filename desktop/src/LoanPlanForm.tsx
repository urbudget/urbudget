import { useEffect, useState } from "react";
import { api } from "./bridge";
import { DateInput, useMeanwhile, usePageData } from "./ui";
import { editableAmount, errorText, evaluateAmount, formatDate, money, monthName } from "./format";
import { useLoanActions } from "./Planning";
import { draftPlan, planOf, unavailableText, useLoanSchedule, type PayoffPlan, type PlanMode, type PlanSetup } from "./loanQuote";
import { ReviewDeclined } from "./EditReview";
import { id, today, type Account, type Budget, type LoanTerms } from "./types";
import { formatCount, t, tn } from "./i18n";
import { PrivateAmountInput } from "./ui/privacy";
import { CancelButton, Unsaved } from "./Unsaved";
import "./loans.css";

/** What the planner's what-if starts the plan with. */
export type PlanSeed = { mode?: PlanMode; acceptedMonthly?: number; payoffBy?: string };

/**
 * The plan setup read (loan_views.rs): the suggestion, the category, funding sets and transfers.
 * A draft typed a key at a time (`typed`) is read once typing pauses; `now` reads it at once, for
 * a save that comes first.
 */
function useSetup(budget: Budget, accountId: string, plan: PayoffPlan | null, category?: string, typed?: string) {
  const asOfDate = today();
  const ask = JSON.stringify([plan, category]);
  const read = (signal?: AbortSignal) =>
    api.engineRead<PlanSetup>(budget, "loanPlanSetup", { accountId, asOfDate, plan, ...(category ? { terms: { categoryId: category } } : {}) }, signal);
  const page = usePageData<PlanSetup>("loanPlanSetup", [accountId, ask], read, [budget, asOfDate], { typed });
  const setup = page.current && !page.error ? page.data : undefined;
  // The last one read, while a draft is typed: what's shown changes in place, and a save asks `now`.
  const last = useMeanwhile(page, accountId);
  return { setup, shown: page.error ? undefined : last, error: page.error ?? "", now: async () => setup ?? (await read()) };
}

/**
 * A loan's payoff plan (Request 36, plan 9.1–9.4): the first due date, how much to pay, whether
 * the payment category sets the money aside, where it comes from and, as a separate choice, a
 * monthly transfer. Each decision is the person's: the setup read suggests a date and names
 * every loan a shared category would fund; saving sends the exact sets it showed (loanSavePlan)
 * and goes through brief 01's review.
 */
export function LoanPlanForm({
  budget,
  account,
  terms,
  seed,
  back,
  closes = false,
  done,
}: {
  budget: Budget;
  account: Account;
  terms: LoanTerms;
  seed: PlanSeed;
  back: () => void;
  /** `back` closes the dialog (the form opened by itself, with no planner behind it): its button says Cancel. */
  closes?: boolean;
  done: () => void;
}) {
  const actions = useLoanActions();
  const saved = planOf(budget, account.id);
  const first = useSetup(budget, account.id, null);
  const [ready, setReady] = useState(false);
  const [firstDue, setFirstDue] = useState(saved?.firstDueDate ?? "");
  const [mode, setMode] = useState<PlanMode>(seed.mode ?? saved?.mode ?? "required");
  const [monthlyText, setMonthlyText] = useState(editableAmount(seed.acceptedMonthly ?? saved?.acceptedMonthly ?? terms.monthlyPayment));
  const [by, setBy] = useState(seed.payoffBy ?? saved?.payoffBy ?? "");
  const [fund, setFund] = useState(saved?.fundFromCategory ?? true);
  const [source, setSource] = useState(saved?.sourceAccountId ?? "");
  // The monthly transfer: none, a new one, or one already going into the loan.
  const [transfer, setTransfer] = useState<string>(saved?.linkedScheduleId ?? "none");
  const [transferDate, setTransferDate] = useState(saved?.firstScheduleDate ?? "");
  // Approval belongs to the exact funding change that was shown, including the old target.
  const [confirmed, setConfirmed] = useState<Set<string>>(new Set());
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [scheduleId] = useState(() => `loan-${id()}`);
  // The suggestion fills the first due date once, for a loan without a plan.
  useEffect(() => {
    if (ready || !first.setup) return;
    setReady(true);
    if (!firstDue && first.setup.suggestion) setFirstDue(first.setup.suggestion.firstDueDate);
    if (!source) setSource(first.setup.sources[0]?.accountId ?? "");
  }, [first.setup, ready]);
  let monthly: number | null = null;
  try {
    monthly = mode === "monthly" ? evaluateAmount(monthlyText) : terms.monthlyPayment;
  } catch {
    monthly = null;
  }
  const suggestion = first.setup?.suggestion;
  // The day of the month: the suggestion's or the saved plan's when the date is theirs (a 31st
  // shown as February 28 stays the 31st).
  const dueDay = suggestion?.firstDueDate === firstDue ? suggestion.dueDay : saved?.firstDueDate === firstDue ? saved.dueDay : undefined;
  const linkedSchedule = first.setup?.schedules.find((s) => s.id === transfer);
  const category = first.setup?.category;
  // A loan with no payment category has nowhere to set the money aside: the engine refuses such a
  // plan (PlanCategory, "Invalid loan payoff details."), so the box isn't offered and isn't sent.
  const noCategory = !!first.setup && !category;
  const draft: PayoffPlan | null =
    firstDue && monthly !== null && (mode !== "deadline" || by)
      ? draftPlan(saved, {
          firstDueDate: firstDue,
          dueDay,
          mode,
          acceptedMonthly: monthly,
          payoffBy: mode === "deadline" ? by : undefined,
          fundFromCategory: fund && !noCategory,
          sourceAccountId: source || undefined,
          linkedScheduleId: transfer !== "none" && transfer !== "new" ? transfer : undefined,
          firstScheduleDate: transfer === "new" ? transferDate || undefined : linkedSchedule?.nextDate,
        })
      : null;
  const changes = useSetup(budget, account.id, draft, undefined, monthlyText);
  const preview = useLoanSchedule(budget, account.id, !!draft, { plan: draft }, monthlyText);
  const estimate = preview.shown?.quote.estimate;
  const unavailable = preview.shown?.quote.unavailable;
  const funding = changes.shown?.funding ?? [];
  const unconfirmed = funding.filter((f) => !confirmed.has(JSON.stringify(f)));
  const lateTransfer = transfer === "new" && transferDate && firstDue && transferDate > firstDue;
  const save = async () => {
    if (!actions?.change || busy) return;
    try {
      if (!draft) throw new Error(t("Choose the first due date and the amount."));
      if (unconfirmed.length) throw new Error(t("Review the categories this plan changes first."));
      if (transfer === "new" && !transferDate) throw new Error(t("Choose the date of the first transfer."));
      setBusy(true);
      setError("");
      // The sets this draft changes: those shown, or, when typing hasn't paused long enough for
      // them to be read, read now. One not shown yet waits for the person to confirm it.
      const sets = (await changes.now()).funding;
      if (sets.some((f) => !confirmed.has(JSON.stringify(f)))) throw new Error(t("Review the categories this plan changes first."));
      await actions.change(
        "loanSavePlan",
        {
          accountId: account.id,
          plan: draft,
          funding: sets.map((f) => ({ categoryId: f.categoryId, loanAccountIds: f.after })),
          ...(transfer === "new" ? { schedule: { id: scheduleId, firstDate: transferDate } } : {}),
        },
        t("Saved the payoff plan for {account}.", { account: account.name }),
      );
      done();
    } catch (e) {
      if (!(e instanceof ReviewDeclined)) setError(errorText(e));
      setBusy(false);
    }
  };
  // Removing the plan releases its funding: the sets with this loan taken out.
  const release = useSetup(budget, account.id, saved ? { ...saved, fundFromCategory: false } : null);
  const remove = async () => {
    if (!actions?.change || busy || !saved) return;
    setBusy(true);
    setError("");
    try {
      await actions.change(
        "loanSavePlan",
        { accountId: account.id, plan: null, funding: (await release.now()).funding.map((f) => ({ categoryId: f.categoryId, loanAccountIds: f.after })) },
        t("Removed the payoff plan for {account}. Its loan details stay.", { account: account.name }),
      );
      done();
    } catch (e) {
      if (!(e instanceof ReviewDeclined)) setError(errorText(e));
      setBusy(false);
    }
  };
  const pause = async (resume: boolean) => {
    if (!actions?.change || !saved?.linkedScheduleId || busy) return;
    setBusy(true);
    setError("");
    try {
      await actions.change(
        resume ? "loanResume" : "loanPause",
        resume ? { scheduleId: saved.linkedScheduleId, asOfDate: today() } : { scheduleId: saved.linkedScheduleId, reason: "manual" },
        resume ? t("Resumed the transfers to {account}.", { account: account.name }) : t("Paused the transfers to {account}.", { account: account.name }),
      );
    } catch (e) {
      if (!(e instanceof ReviewDeclined)) setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  const savedSchedule = saved?.linkedScheduleId ? budget.schedules?.find((s) => s.id === saved.linkedScheduleId) : undefined;
  return (
    <form
      className="loan-plan-form"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <Unsaved ready={ready} draft={[firstDue, mode, monthlyText, by, fund, source, transfer, transferDate]} />
      <h3>{saved ? t("Edit plan") : t("Set up payoff plan")}</h3>
      <fieldset disabled={busy} style={{ border: 0, padding: 0, margin: 0, minWidth: 0, display: "contents" }}>
        <div className="form-grid">
          <label>
            {t("First due date")}
            {/* Drawn again once the suggestion fills it: a focused date field keeps what it shows. */}
            <DateInput key={ready ? "ready" : "loading"} label={t("First due date")} value={firstDue} onChange={setFirstDue} required />
          </label>
          <label>
            {t("Pay")}
            <select aria-label={t("How much to pay")} value={mode} onChange={(e) => setMode(e.target.value as PlanMode)}>
              <option value="required">{t("The required payment ({amount})", { amount: money(terms.monthlyPayment) })}</option>
              <option value="monthly">{t("More each month")}</option>
              <option value="deadline">{t("Enough to pay it off by a date")}</option>
            </select>
          </label>
          {mode === "monthly" && (
            <label>
              {t("Each month")}
              <PrivateAmountInput aria-label={t("Monthly amount")} inputMode="decimal" value={monthlyText} onChange={(e) => setMonthlyText(e.target.value)} />
            </label>
          )}
          {mode === "deadline" && (
            <label>
              {t("Pay off by")}
              <DateInput label={t("Pay off by")} value={by} onChange={setBy} />
            </label>
          )}
        </div>
        {suggestion?.approximate && suggestion.firstDueDate === firstDue && (
          <p className="help">
            {suggestion.basis === "schedule"
              ? t("Suggested from the monthly transfer into this loan. Check it against your statement.")
              : suggestion.basis === "lastPayment"
                ? t("Suggested from the day of your last payment. Check it against your statement.")
                : t("Check the first due date against your statement.")}
          </p>
        )}
        {monthly === null && <p className="form-error">{t("Enter amounts like 50 or 25.50.")}</p>}
        {!noCategory && (
          <label className="checkbox-label">
            <input type="checkbox" checked={fund} onChange={(e) => setFund(e.target.checked)} />
            {category ? t("Set the money aside in {category} each month", { category: category.name }) : t("Set the money aside in its payment category each month")}
          </label>
        )}
        {funding.map((f) => (
          <div key={f.categoryId} className="loan-funding-change" role="group" aria-label={f.categoryName}>
            <p>
              {f.after.length
                ? t("{category}'s target becomes the plan for: {loans}.", { category: f.categoryName, loans: f.members.map((m) => m.name).join(", ") })
                : t("{category} stops setting money aside for this loan.", { category: f.categoryName })}{" "}
              {f.replacesTarget !== undefined && f.replacesTarget > 0
                ? t("It replaces its {amount} monthly target.", { amount: money(f.replacesTarget) })
                : f.replacesGoal
                  ? t("It replaces its current target.")
                  : ""}
            </p>
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={confirmed.has(JSON.stringify(f))}
                onChange={(e) =>
                  setConfirmed((c) => {
                    const next = new Set(c);
                    if (e.target.checked) next.add(JSON.stringify(f));
                    else next.delete(JSON.stringify(f));
                    return next;
                  })
                }
              />
              {t("Change {category}", { category: f.categoryName })}
            </label>
          </div>
        ))}
        <div className="form-grid">
          <label>
            {t("Pay from")}
            <select aria-label={t("Pay from")} value={source} onChange={(e) => {
              setSource(e.target.value);
              if (!e.target.value && transfer === "new") setTransfer("none");
            }}>
              <option value="">{t("Choose each time")}</option>
              {(first.setup?.sources ?? []).map((s) => (
                <option key={s.accountId} value={s.accountId}>
                  {s.name}
                </option>
              ))}
            </select>
          </label>
          <label>
            {t("Monthly transfer")}
            <select aria-label={t("Monthly transfer")} value={transfer} onChange={(e) => setTransfer(e.target.value)}>
              <option value="none">{t("None: I'll record each payment")}</option>
              {source && <option value="new">{t("Add a monthly transfer")}</option>}
              {(first.setup?.schedules ?? [])
                .filter((s) => !s.linkedElsewhere)
                .map((s) => (
                  <option key={s.id} value={s.id}>
                    {t("The {amount} transfer on {date}", { amount: money(s.amount), date: s.nextDate ? formatDate(s.nextDate) : formatDate(s.anchorDate) })}
                  </option>
                ))}
            </select>
          </label>
          {transfer === "new" && (
            <label>
              {t("First transfer")}
              <DateInput label={t("First transfer")} value={transferDate} onChange={setTransferDate} />
            </label>
          )}
        </div>
        {lateTransfer && (
          <p className="help warning-text">{t("The first transfer is after the first due date: that installment would be late.")}</p>
        )}
      </fieldset>
      {draft && (
        <p className="loan-needed" role="status">
          {unavailable
            ? unavailableText(unavailable)
            : estimate
              ? tn(estimate.paymentsLeft, "Paid off {month}: {count} payment, the last {last}, with {interest} of interest.",
                  "Paid off {month}: {count} payments, the last {last}, with {interest} of interest.", {
                  month: monthName(estimate.payoffDate.slice(0, 7)),
                  count: formatCount(estimate.paymentsLeft),
                  last: money(estimate.lastAmount),
                  interest: money(estimate.remainingInterest),
                }) + (estimate.solvedMonthly !== undefined ? " " + t("That takes {amount} a month.", { amount: money(estimate.regularMonthly) }) : "")
              : preview.error}
        </p>
      )}
      {savedSchedule && (
        <p className="help">
          {savedSchedule.paused ? t("The linked transfer is paused.") : t("The linked transfer is on.")}{" "}
          <button type="button" className="link-button" disabled={busy} onClick={() => void pause(savedSchedule.paused)}>
            {savedSchedule.paused ? t("Resume transfers") : t("Pause transfers")}
          </button>
        </p>
      )}
      {(error || first.error) && <p className="form-error" role="alert">{error || first.error}</p>}
      <div className="modal-actions">
        {saved && (
          // The app's secondary destructive button (Delete account's), not as heavy as Save plan (A6-F47).
          <button type="button" className="secondary danger-text" disabled={busy} onClick={() => void remove()}>
            {t("Remove plan")}
          </button>
        )}
        <CancelButton onLeave={back}>{closes ? t("Cancel") : t("Back")}</CancelButton>
        <button className="primary" disabled={busy || !draft || !actions?.change}>
          {t("Save plan")}
        </button>
      </div>
    </form>
  );
}
