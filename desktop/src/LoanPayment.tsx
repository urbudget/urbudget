import { useState } from "react";
import { HandCoins } from "lucide-react";
import { api } from "./bridge";
import { Modal } from "./forms";
import { CategoryPicker, DateInput, usePageData } from "./ui";
import { editableAmount, errorText, evaluateAmount, formatDate, money } from "./format";
import { owedOn } from "./Planning";
import { installmentText, owedIncludesText, planOf, reviewText, useLoanQuote, type LoanRead } from "./loanQuote";
import { accountType } from "./accounts";
import { AppliedChangeError } from "./useBudget";
import { id, today, type Account, type Budget, type LoanTerms, type Transaction } from "./types";
import { t } from "./i18n";
import { PrivateAmountInput } from "./ui/privacy";

/** A loan payment to record (loanRecordPayment): `match` and `costs` only for a planned loan. */
export type LoanPaymentRequest = {
  terms: LoanTerms;
  from: string;
  amount: number;
  date: string;
  id: string;
  /** This payment's category only: it never changes the loan's or its plan's (Request 36). */
  categoryId: string;
  match?: string;
  costs?: { component: "interest" | "fees" | "escrow"; amount: number }[];
  planned: boolean;
};

/**
 * Recording a loan payment: a transfer from a budget account to the loan, spending a category
 * (loan_writes.rs's loanRecordPayment). A planned loan shows the engine's preview of which
 * installment it pays and what's owed after, and can count it as extra principal or carry the
 * interest and fees paid with it as their own line; without a plan the month's interest and
 * fees go onto the loan with its first payment that month.
 */
export function LoanPaymentForm({
  budget,
  loan,
  terms,
  balances,
  close,
  record,
}: {
  budget: Budget;
  loan: Account;
  terms: LoanTerms;
  /** Working balances by account id. */
  balances: Map<string, { balance: number }>;
  close: () => void;
  record: (payment: LoanPaymentRequest) => Promise<void>;
}) {
  // Stable across a retry, so a save that failed late records one payment, not two.
  const [paymentId] = useState(id);
  const sources = budget.accounts.filter((a) => a.kind === "cash" && !a.archived && a.onBudget !== false);
  const balanceOf = (a: Account) => balances.get(a.id)?.balance ?? 0;
  // The account that paid this loan last; else checking, then the most in it.
  const [from, setFrom] = useState(() => {
    const last = budget.transactions
      .filter((t) => t.transferAccountId === loan.id && t.amount < 0 && sources.some((a) => a.id === t.accountId))
      .reduce<Transaction | null>((latest, t) => (!latest || t.date > latest.date ? t : latest), null);
    if (last) return last.accountId;
    const rank = (a: Account) => (accountType(a) === "checking" ? 0 : 1);
    return [...sources].sort((a, b) => rank(a) - rank(b) || balanceOf(b) - balanceOf(a))[0]?.id ?? "";
  });
  const [amount, setAmount] = useState(editableAmount(terms.monthlyPayment));
  const [date, setDate] = useState(today());
  const [category, setCategory] = useState(
    budget.categories.some((c) => c.id === terms.categoryId) ? terms.categoryId : "",
  );
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const planned = !!planOf(budget, loan.id);
  const [match, setMatch] = useState("");
  const [costText, setCostText] = useState("");
  const [component, setComponent] = useState<"interest" | "fees" | "escrow">("interest");
  const [retrySave, setRetrySave] = useState<(() => Promise<void>) | null>(null);
  let shown = 0;
  try {
    shown = evaluateAmount(amount);
  } catch {
    // Shown as 0.00 until the amount reads as money.
  }
  const source = sources.find((a) => a.id === from);
  // Every loan's, so "Owed on the loan" is the figure its header shows (A6-F8).
  const { quote } = useLoanQuote(budget, loan.id, true);
  const owed = quote ? Math.max(0, quote.owed) : owedOn(balances.get(loan.id)?.balance ?? loan.openingBalance);
  let cost = 0;
  try {
    cost = costText.trim() ? evaluateAmount(costText) : 0;
  } catch {
    cost = -1;
  }
  // The engine's preview of this payment, for a planned loan without costs split out.
  const asOfDate = today();
  // A payment dated ahead goes to the next installment with no choices: a matched or itemized
  // payment is entered when it's paid (loan_writes.rs).
  const ahead = date > asOfDate;
  const chooses = planned && !ahead;
  if (!chooses) cost = 0;
  // L03: once the installment for the payment's month is paid, a payment is extra principal unless
  // the person says here that it pays the next installment (loanRecordPayment's `match`).
  const nextDue = chooses ? quote?.firstOpen?.dueDate : undefined;
  const early = !!nextDue && !!date && nextDue.slice(0, 7) > date.slice(0, 7);
  const counts = early ? (match === nextDue ? nextDue : "principal") : match === "principal" ? "principal" : "";
  const ask = { accountId: loan.id, asOfDate, amount: shown, date, id: paymentId, from, ...(chooses && counts ? { match: counts } : {}) };
  const preview = usePageData<LoanRead>(
    "loanPaymentPreview",
    [loan.id, JSON.stringify(ask)],
    planned && shown > 0 && date && from && !cost && !retrySave ? (signal) => api.loanRead<LoanRead>(budget, "loanPaymentPreview", ask, signal) : null,
    [budget],
    { typed: amount },
  );
  const applied = preview.current && !preview.error ? preview.data : undefined;
  const charges = !terms.monthlyFees
    ? t("The month's interest is added to the loan with its first payment that month.")
    : accountType(loan) === "mortgage"
      ? t("The month's interest and escrow are added to the loan with its first payment that month.")
      : t("The month's interest and fees are added to the loan with its first payment that month.");
  return (
    <Modal title={t("Pay {name}", { name: loan.name })} close={close}>
      <form
        className="card-payment"
        onSubmit={async (e) => {
          e.preventDefault();
          if (busy) return;
          try {
            if (retrySave) {
              setBusy(true);
              await retrySave();
              close();
              return;
            }
            const value = evaluateAmount(amount);
            if (!source) throw new Error(t("Choose the account the payment comes from."));
            if (value <= 0) throw new Error(t("Enter an amount to pay."));
            if (!category) throw new Error(t("Choose the category the payment comes from."));
            if (!date) throw new Error(t("Choose a date."));
            if (cost < 0 || cost >= value) throw new Error(t("Enter interest and fees as less than the payment."));
            setBusy(true);
            setError("");
            await record({
              terms: { ...terms, categoryId: category },
              from: source.id,
              amount: value,
              date,
              id: paymentId,
              categoryId: category,
              planned,
              ...(chooses && counts ? { match: counts } : {}),
              ...(chooses && cost > 0 ? { costs: [{ component, amount: cost }] } : {}),
            });
          } catch (err) {
            if (err instanceof AppliedChangeError) setRetrySave(() => err.retrySave);
            setError(errorText(err));
            setBusy(false);
          }
        }}
      >
        <div className="pay-facts">
          <div>
            <span>{t("Owed on the loan")}</span>
            <strong className="num">{money(owed)}</strong>
            {owedIncludesText(quote) && <span>{owedIncludesText(quote)}</span>}
          </div>
          <div>
            <span>{t("Monthly payment")}</span>
            <strong className="num">{money(quote?.estimate?.regularMonthly ?? terms.monthlyPayment)}</strong>
          </div>
        </div>
        {/* Late in the warning colour, as on the loan's card (A6-F45). */}
        {planned && quote?.firstOpen && (
          <p className={quote.firstOpen.overdue ? "loan-status warning-text" : "loan-status"}>{installmentText(quote.firstOpen)}</p>
        )}
        <fieldset disabled={busy || !!retrySave} style={{ border: 0, padding: 0, margin: 0, minWidth: 0, display: "contents" }}>
        <div className="form-grid">
          <label>
            {t("Amount")}
            <PrivateAmountInput
              aria-label={t("Payment amount")}
              inputMode="decimal"
              value={amount}
              onChange={(e) => setAmount(e.target.value)}
            />
          </label>
          <label>
            {t("Date")}
            <DateInput value={date} onChange={setDate} />
          </label>
        </div>
        <div className="form-grid">
          <label>
            {t("From")}
            <select value={from} onChange={(e) => setFrom(e.target.value)}>
              {sources.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name} ({money(balanceOf(a))})
                </option>
              ))}
            </select>
          </label>
          <div className="field">
            <span>{t("Category")}</span>
            <CategoryPicker
              budget={budget}
              label={t("Payment category")}
              value={category || null}
              onChange={setCategory}
              placeholder={t("Where the payment comes from")}
            />
          </div>
        </div>
        {planned && ahead && (
          <p className="help">{t("A payment dated ahead goes to the next installment. What it counts toward, and its interest and fees, are chosen once it's paid.")}</p>
        )}
        {chooses && (
          <div className="form-grid">
            <label>
              {t("Counts toward")}
              <select aria-label={t("Counts toward")} value={counts} onChange={(e) => setMatch(e.target.value)}>
                {early && nextDue
                  ? <option value={nextDue}>{t("The next installment, due {date}", { date: formatDate(nextDue) })}</option>
                  : <option value="">{t("The next installment due")}</option>}
                <option value="principal">{t("Extra principal only")}</option>
              </select>
            </label>
            <label>
              {t("Of which interest and fees")}
              <span className="inline-fields">
                <PrivateAmountInput aria-label={t("Interest and fees paid with it")} inputMode="decimal" placeholder={editableAmount(0)} value={costText} onChange={(e) => setCostText(e.target.value)} />
                <select aria-label={t("Charge type")} value={component} onChange={(e) => setComponent(e.target.value as "interest" | "fees" | "escrow")}>
                  <option value="interest">{t("Interest")}</option>
                  <option value="fees">{t("Fees")}</option>
                  <option value="escrow">{t("Escrow")}</option>
                </select>
              </span>
            </label>
          </div>
        )}
        </fieldset>
        {applied?.payment && (
          <ul className="loan-applied" role="status" aria-label={t("Where this payment goes")}>
            {Object.entries(applied.payment.applied.installments).map(([due, [required, extra]]) => (
              <li key={due}>
                {extra
                  ? t("{required} for the installment due {date}, {extra} extra", { required: money(required), extra: money(extra), date: formatDate(due) })
                  : t("{required} for the installment due {date}", { required: money(required), date: formatDate(due) })}
              </li>
            ))}
            {applied.payment.applied.principal > 0 && <li>{t("{amount} extra principal", { amount: money(applied.payment.applied.principal) })}</li>}
            {/* A6-F8: what it brings with it, so "Owed after" follows from "Owed on the loan". */}
            {applied.payment.charges > 0 && <li>{t("Interest and fees added: {amount}", { amount: money(applied.payment.charges) })}</li>}
            <li>{t("Owed after: {amount}", { amount: money(Math.max(0, applied.owed)) })}</li>
            {applied.payment.reviews.map((r, i) => <li key={i} className="warning-text">{reviewText(r)}</li>)}
          </ul>
        )}
        {chooses && cost > 0 && (
          <p className="help">{t("The {amount} of interest and fees is its own line, spending the category; the rest goes to the loan.", { amount: money(cost) })}</p>
        )}
        <p className="help">
          {t("Recorded as a transfer from {from} to {loan}, spending the category.", {
            from: source?.name ?? t("the account you choose"),
            loan: loan.name,
          })}{" "}
          {planned ? t("The category is for this payment only; the plan keeps its own.") : charges}
        </p>
        {error && <p className="form-error">{error}</p>}
        <div className="modal-actions">
          <button type="button" className="secondary" onClick={close}>
            {retrySave ? t("Close (draft kept)") : t("Cancel")}
          </button>
          <button className="primary" disabled={busy || !sources.length}>
            <HandCoins size={15} aria-hidden /> {retrySave ? t("Retry saving") : t("Pay {amount}", { amount: money(shown) })}
          </button>
        </div>
      </form>
    </Modal>
  );
}
