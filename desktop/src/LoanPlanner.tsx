import { useState } from "react";
import { Modal } from "./forms";
import { DateInput } from "./ui";
import { Legend, LinesChart } from "./charts/Charts";
import { accountIn, useAccountView } from "./accountView";
import { monthTick } from "./charts/scale";
import { editableAmount, evaluateAmount, formatDate, money, monthName, ordinal } from "./format";
import { percent, useLoanActions } from "./Planning";
import { arrearsText, owedIncludesText, planOf, reservationText, unavailableText, useLoanReservations, useLoanSchedule, type Scenario } from "./loanQuote";
import { LoanPlanForm, type PlanSeed } from "./LoanPlanForm";
import type { Account, Budget, LoanProjection, LoanTerms } from "./types";
import { getLanguage, t, tc, tn } from "./i18n";
import "./reports.css";
import "./loans.css";
import { PrivateAmountInput } from "./ui/privacy";

/** "2 years 3 months" */
export function span(months: number) {
  const years = Math.floor(months / 12);
  const rest = months % 12;
  const y = years ? tn(years, "{count} year", "{count} years") : "";
  const m = rest ? tn(rest, "{count} month", "{count} months") : "";
  if (y && m) return t("{years} {months}", { years: y, months: m });
  return y || m || tn(0, "{count} month", "{count} months");
}
/** A typed amount, or null when it doesn't read; blank is 0. */
const amountOf = (text: string) => {
  try {
    return Math.max(0, evaluateAmount(text));
  } catch {
    return null;
  }
};
const CURRENT = "var(--muted)";
const CHANGED = "var(--accent)";

/** The balance after each payment, current plan against the changes, from today's balance. */
function PayoffChart({ owed, start, base, scenario, trying }: { owed: number; start: number; base: LoanProjection | null; scenario: LoanProjection | null; trying: boolean }) {
  const longest = [base, scenario].reduce<LoanProjection | null>(
    (a, p) => (p && (!a || p.schedule.length > a.schedule.length) ? p : a),
    null,
  );
  if (!longest) return null;
  // The first point is now; then one per payment, keyed by its date.
  const keys = ["now", ...longest.schedule.map((r) => r.date)];
  const values = (p: LoanProjection | null, from: number) =>
    p ? keys.map((_, i) => (i === 0 ? from : (p.schedule[i - 1]?.balance ?? null))) : [];
  const many = keys.length > 25;
  return (
    <div className="loan-chart">
      <LinesChart
        keys={keys}
        series={[
          ...(base ? [{ key: "current", label: t("Current plan"), color: CURRENT, values: values(base, owed), dashed: !!scenario }] : []),
          ...(scenario ? [{ key: "changed", label: t("With changes"), color: CHANGED, values: values(scenario, start) }] : []),
        ]}
        label={t("Balance owed after each payment")}
        format={money}
        height={200}
        title={(k) => (k === "now" ? t("Today") : formatDate(k))}
        // Every month's name when there are few, else each new year.
        tick={(k, i) =>
          k === "now"
            ? t("Now")
            : many
              ? k.slice(5, 7) === "01"
                ? k.slice(0, 4)
                : null
              : monthTick(k.slice(0, 7), i > 1 ? keys[i - 1].slice(0, 7) : undefined)
        }
      />
      {/* Kept while the changes' plan is worked out again at each keystroke, so the chart doesn't jump. */}
      {base && (scenario || trying) && (
        <Legend
          items={[
            { label: t("Current plan"), color: CURRENT, line: true, dashed: true },
            { label: t("With changes"), color: CHANGED, line: true },
          ]}
        />
      )}
    </div>
  );
}

function Schedule({ projection, fees }: { projection: LoanProjection; fees: string }) {
  return (
    <details className="loan-schedule">
      <summary>
        {tn(projection.schedule.length, "Payment schedule ({count} payment)", "Payment schedule ({count} payments)")}
      </summary>
      <div className="loan-schedule-scroll">
        <table className="data-table">
          <thead>
            <tr>
              <th>{t("Date")}</th>
              <th className="num">{t("Payment")}</th>
              <th className="num">{t("Interest")}</th>
              <th className="num">{fees}</th>
              <th className="num">{t("Principal")}</th>
              <th className="num">{t("Still owed")}</th>
            </tr>
          </thead>
          <tbody>
            {projection.schedule.map((r) => (
              <tr key={r.date}>
                <td>{formatDate(r.date)}</td>
                <td className="num">{money(r.payment)}</td>
                <td className="num">{money(r.interest)}</td>
                <td className="num">{money(r.fees)}</td>
                <td className="num">{money(r.principal)}</td>
                <td className="num">{money(r.balance)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </details>
  );
}

/**
 * The payoff planner (Request 36): what the saved plan (or, without one, the loan's terms) pays
 * off and when, beside a what-if of more each month, a one-off payment now or a date to be done
 * by. Every figure is the engine's (loanSchedule): the what-if is never saved by itself; "Use as
 * plan" opens the plan with it, to review and save there.
 */
export function LoanPlanner({
  budget,
  account,
  terms,
  close,
  initial,
}: {
  budget: Budget;
  account: Account;
  terms: LoanTerms;
  close: () => void;
  /** "plan" opens at the payoff plan (Edit plan, Set up payoff plan). */
  initial?: "plan";
}) {
  const actions = useLoanActions();
  const saved = planOf(budget, account.id);
  const [editing, setEditing] = useState<PlanSeed | null>(initial === "plan" ? {} : null);
  const [extraText, setExtraText] = useState("");
  const [oneOffText, setOneOffText] = useState("");
  const [by, setBy] = useState("");
  const extra = amountOf(extraText);
  const oneOff = amountOf(oneOffText);
  const base = useLoanSchedule(budget, account.id, true);
  const reservations = useLoanReservations(budget, account.id, saved);
  const now = base.read?.current ?? null;
  const quote = base.read?.quote;
  const regular = quote?.estimate?.regularMonthly ?? saved?.acceptedMonthly ?? terms.monthlyPayment;
  const changed = !!extra || !!oneOff || !!by;
  // A date asks the engine for the payment that clears it by then; otherwise more each month.
  const scenario: Scenario = by ? { payoffBy: by, lump: oneOff ?? 0 } : { acceptedMonthly: regular + (extra ?? 0), lump: oneOff ?? 0 };
  const tried = useLoanSchedule(budget, account.id, changed && extra !== null && oneOff !== null, { scenario }, `${extraText}\n${oneOffText}`);
  // The last answer stays while the next one is worked out: its figures change in place.
  const then = changed ? (tried.shown?.projected ?? null) : null;
  // What the changes save on the plan, the engine's (loanSchedule): with `then`, both are there.
  const saving = then ? tried.shown : undefined;
  const triedQuote = changed ? tried.shown?.quote : undefined;
  // The quote's (the last one while it's read again); none until it's in.
  const shownQuote = quote ?? base.stale?.quote;
  const owed = shownQuote ? Math.max(0, shownQuote.owed) : undefined;
  const working = changed && !tried.read && !tried.error;
  // A mortgage's fees are its escrow.
  const fees = accountIn(useAccountView(budget), account.id)?.accountType === "mortgage" ? t("Escrow") : t("Fees");
  const solved = by ? triedQuote?.estimate?.solvedMonthly : undefined;
  const rows = [
    { label: t("Paid off"), value: (p: LoanProjection) => monthName(p.payoffDate.slice(0, 7)) },
    { label: t("Time left"), value: (p: LoanProjection) => span(p.months) },
    { label: t("Interest"), value: (p: LoanProjection) => money(p.totalInterest) },
    ...(terms.monthlyFees ? [{ label: fees, value: (p: LoanProjection) => money(p.totalFees) }] : []),
    { label: t("Total cost"), value: (p: LoanProjection) => money(p.totalCost) },
  ];
  const title = t("Payoff planner · {account}", { account: account.name });
  if (editing)
    return (
      <Modal title={title} close={close} wide className="loan-planner">
        <LoanPlanForm budget={budget} account={account} terms={terms} seed={editing} back={initial === "plan" ? close : () => setEditing(null)} closes={initial === "plan"} done={close} />
      </Modal>
    );
  // What the what-if becomes as a plan: more each month, or paid off by a date.
  const seed: PlanSeed = by
    ? { mode: "deadline", payoffBy: by }
    : extra
      ? { mode: "monthly", acceptedMonthly: regular + extra }
      : {};
  return (
    <Modal title={title} close={close} wide className="loan-planner">
      <dl className="loan-facts">
        <div>
          <dt>{t("Owed")}</dt>
          <dd>{owed === undefined ? "" : money(owed)}</dd>
        </div>
        <div>
          <dt>{t("Interest rate")}</dt>
          <dd>{shownQuote?.rate === undefined ? "" : percent(shownQuote.rate)}</dd>
        </div>
        <div>
          <dt>{t("Monthly payment")}</dt>
          <dd>{money(regular)}</dd>
        </div>
        {quote && quote.funded !== null && quote.fundingTotal !== null && (
          <div>
            {/* Money already set aside for the loan, not the target kind's verb ("Set aside" in the inspector). */}
            <dt>{tc("amount", "Set aside")}</dt>
            <dd>{t("{funded} of {needed}", { funded: money(quote.funded), needed: money(quote.fundingTotal) })}</dd>
          </div>
        )}
      </dl>
      {/* A6-F8: "Owed" (and the total cost from it) includes what's estimated but not saved. */}
      {owedIncludesText(quote) && <p className="help">{owedIncludesText(quote)}</p>}
      <p className="help">
        {saved
          ? t("Your plan: {amount} a month, due on the {day} from {date}.", {
              amount: money(saved.acceptedMonthly),
              // "the 5th" in English, as the Forecast and targets say a day (A6-F42).
              day: getLanguage() === "en" ? ordinal(saved.dueDay) : String(saved.dueDay),
              date: formatDate(saved.firstDueDate),
            })
          : t("No payoff plan yet: these figures use the loan's details from next month.")}{" "}
        {actions?.setup && (
          <button className="link-button" onClick={() => setEditing({})}>
            {saved ? t("Edit plan") : t("Set up payoff plan")}
          </button>
        )}
      </p>
      {(reservations.items.length > 0 || reservations.late) && (
        <ul className="loan-applied" aria-label={t("Set aside for the next payments")}>
          {/* The late installments first, as the header calls them late; a later line is in the
              warning colour only when it says it's short (A6-F44). */}
          {reservations.late && <li className="warning-text">{arrearsText(reservations.late)}</li>}
          {reservations.items.map((r) => (
            <li key={`${r.key.kind}:${r.dueDate}`} className={r.status === "short" ? "warning-text" : undefined}>
              {reservationText(r)}
            </li>
          ))}
        </ul>
      )}
      <h3 className="loan-try-title">{t("What if")}</h3>
      <div className="form-grid loan-try">
        <label>
          {t("Extra each month")}
          <PrivateAmountInput
            aria-label={t("Extra each month")}
            inputMode="decimal"
            placeholder={editableAmount(0)}
            value={extraText}
            disabled={!!by}
            onChange={(e) => setExtraText(e.target.value)}
          />
        </label>
        <label>
          {t("One-off payment now")}
          <PrivateAmountInput
            aria-label={t("One-off payment")}
            inputMode="decimal"
            placeholder={editableAmount(0)}
            value={oneOffText}
            onChange={(e) => setOneOffText(e.target.value)}
          />
        </label>
        <label>
          {t("Pay off by")}
          <DateInput label={t("Pay off by")} value={by} onChange={setBy} />
        </label>
      </div>
      {(extra === null || oneOff === null) && (
        <p className="form-error" role="alert">
          {t("Enter amounts like 50 or 25.50.")}
        </p>
      )}
      {by && triedQuote && (
        <p className="loan-needed" role="status">
          {triedQuote.unavailable
            ? unavailableText(triedQuote.unavailable)
            : solved !== undefined && solved > regular
              ? t("To pay it off by {month}, pay {amount} a month: {more} more than now.", {
                  month: monthName(by.slice(0, 7)),
                  amount: money(solved, { symbol: true }),
                  more: money(solved - regular),
                })
              : t("Your current payment already pays it off by {month}.", { month: monthName(by.slice(0, 7)) })}
        </p>
      )}
      {(base.error || (quote?.unavailable && quote.unavailable !== "paidOff")) && (
        <p className="form-error" role="alert">
          {quote?.unavailable ? unavailableText(quote.unavailable) : base.error}
        </p>
      )}
      {changed && (tried.error || (!by && triedQuote?.unavailable)) && (
        <p className="form-error" role="alert">
          {tried.error || unavailableText(triedQuote!.unavailable!)}
        </p>
      )}
      {now && (then || working) && (
        <div className="loan-savings" aria-busy={working || undefined}>
          <div>
            <span>{t("Interest saved")}</span>
            <strong>{saving?.interestSaved !== undefined ? money(saving.interestSaved) : "\u00a0"}</strong>
          </div>
          <div>
            <span>{t("Time saved")}</span>
            {/* Changes that take longer save no time. */}
            <strong>{saving?.monthsSaved !== undefined ? span(Math.max(0, saving.monthsSaved)) : "\u00a0"}</strong>
          </div>
          <div>
            <span>{t("Paid off")}</span>
            <strong>{then ? monthName(then.payoffDate.slice(0, 7)) : "\u00a0"}</strong>
          </div>
        </div>
      )}
      {now && (
        <table className="data-table loan-compare">
          <thead>
            <tr>
              <th />
              <th className="num">{saved ? t("Your plan") : t("Current plan")}</th>
              {changed && <th className="num">{t("With changes")}</th>}
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.label}>
                <th scope="row">{r.label}</th>
                <td className="num">{r.value(now)}</td>
                {changed && <td className="num">{then ? r.value(then) : ""}</td>}
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {owed !== undefined && <PayoffChart owed={owed} start={owed} base={now} scenario={then} trying={changed} />}
      {(then ?? now) && <Schedule projection={(then ?? now)!} fees={fees} />}
      <div className="button-row">
        {actions?.setup && then && (
          <button className="primary" onClick={() => setEditing(seed)}>
            {saved ? t("Use as my plan") : t("Set up a plan like this")}
          </button>
        )}
        {actions?.compare && (
          <button className="secondary" onClick={actions.compare}>
            {t("Compare debts")}
          </button>
        )}
      </div>
      <p className="help">
        {t("A what-if: nothing here changes your budget until you save it as your plan. Interest compounds monthly and each charge is rounded to the cent, so a lender's own figures may differ a little.")}
      </p>
    </Modal>
  );
}
