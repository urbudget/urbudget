import { useRef, useState } from "react";
import { X } from "lucide-react";
import { CategoryPicker, MonthInput } from "./ui";
import { editableAmount, evaluateAmount, monthName } from "./format";
import { parseRate, parseRateChange, rateText } from "./Planning";
import { today, type Budget, type LoanTerms } from "./types";
import { t, tc } from "./i18n";
import "./loans.css";
import { PrivateAmountInput } from "./ui/privacy";

type Rates = NonNullable<LoanTerms["rateHistory"]>;
/** The loan fields as typed. */
export type LoanDraft = { rate: string; payment: string; fees: string; category: string; rateHistory: Rates };

const amountText = (cents: number) => (cents ? editableAmount(cents) : "");
export const loanDraft = (terms?: LoanTerms): LoanDraft => ({
  rate: terms ? rateText(terms.annualRateBasisPoints) : "",
  payment: terms ? amountText(terms.monthlyPayment) : "",
  fees: terms ? amountText(terms.monthlyFees) : "",
  category: terms?.categoryId ?? "",
  rateHistory: terms?.rateHistory ?? [],
});
/**
 * The typed fields as loan details to save, or null for none: a blank payment (with nothing
 * else filled in) clears them. Throws a sentence when something doesn't read.
 */
export function loanTermsOf(accountId: string, d: LoanDraft): LoanTerms | null {
  const payment = d.payment.trim() ? evaluateAmount(d.payment) : 0;
  const fees = d.fees.trim() ? evaluateAmount(d.fees) : 0;
  const rate = d.rate.trim() ? parseRate(d.rate) : 0;
  if (!payment) {
    if (rate || fees || d.rateHistory.length)
      throw new Error(t("Enter the loan's monthly payment, or clear its other details."));
    return null;
  }
  if (payment < 0) throw new Error(t("Enter the monthly payment as a positive amount."));
  if (fees < 0) throw new Error(t("Enter the monthly fees as a positive amount."));
  return {
    accountId,
    categoryId: d.category,
    annualRateBasisPoints: rate,
    monthlyPayment: payment,
    monthlyFees: fees,
    rateHistory: d.rateHistory,
  };
}

/** Dated rates that replace the base rate from their month, for variable-rate loans. */
export function RateChanges({ value, onChange }: { value: Rates; onChange: (rates: Rates) => void }) {
  const [month, setMonth] = useState(today().slice(0, 7));
  const [rate, setRate] = useState("");
  const [error, setError] = useState("");
  const row = useRef<HTMLDivElement>(null);
  const rateField = useRef<HTMLInputElement>(null);
  const add = () => {
    try {
      // Text in the month field that isn't a month leaves `month` at the last one that was: adding
      // then would date the rate from a month other than the one shown (Request 65).
      // Text that isn't a month, marked or not yet (it's marked once the field is left).
      if ([...(row.current?.querySelectorAll<HTMLInputElement>(".month-input input") ?? [])].some((i) => !i.validity.valid))
        throw new Error(t("Enter a valid month."));
      if (!month) throw new Error(t("Choose the month the rate starts."));
      const n = parseRateChange(rate);
      onChange(
        [...value.filter((r) => r.month !== month), { month, annualRateMilliPercent: n }].sort((a, b) =>
          a.month.localeCompare(b.month),
        ),
      );
      setRate("");
      setError("");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <details className="rate-changes">
      <summary>{t("Rate changes ({count})", { count: value.length })}</summary>
      <p className="help">{t("For a variable rate: each one replaces the rate above from its month.")}</p>
      <div className="rate-change-add" ref={row}>
        <label
          // Enter in the month goes on to the rate, whose Enter adds the change, rather than
          // submitting the loan's form around them (Request 65). Only the month field's own: the
          // month picker's Enter, which reaches here from its popover outside the label, picks a month.
          onKeyDown={(e) => {
            if (e.key !== "Enter" || !(e.target instanceof HTMLInputElement) || !e.currentTarget.contains(e.target)) return;
            e.preventDefault();
            rateField.current?.focus();
          }}
        >
          {tc("target change", "From")}
          <MonthInput label={t("Rate change month")} value={month} onChange={setMonth} />
        </label>
        <label>
          {t("New rate (%)")}
          <input
            ref={rateField}
            aria-label={t("New annual rate")}
            inputMode="decimal"
            value={rate}
            onChange={(e) => setRate(e.target.value)}
            onKeyDown={(e) => {
              if (e.key !== "Enter") return;
              e.preventDefault();
              add();
            }}
          />
        </label>
        <button type="button" className="secondary" onClick={add}>
          {t("Add rate change")}
        </button>
      </div>
      {error && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
      {value.length > 0 && (
        <table className="data-table">
          <thead>
            <tr>
              <th>{tc("target change", "From")}</th>
              <th className="num">{t("Annual rate")}</th>
              <th aria-label={t("Actions")} />
            </tr>
          </thead>
          <tbody>
            {value.map((r) => (
              <tr key={r.month}>
                <td>{monthName(r.month)}</td>
                <td className="num">{r.annualRateMilliPercent / 1000}%</td>
                <td className="row-actions">
                  <button
                    type="button"
                    className="icon-button"
                    aria-label={t("Remove the {month} rate", { month: monthName(r.month) })}
                    onClick={() => onChange(value.filter((x) => x.month !== r.month))}
                  >
                    <X size={14} />
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </details>
  );
}

/**
 * A debt account's loan details in the account form: what the payoff date, the interest left
 * and the interest added with each payment are worked out from.
 */
export function LoanDetailsFields({
  budget,
  type,
  value,
  onChange,
  imported,
  onUseImported,
  focus,
}: {
  budget: Budget;
  /** The account's type: a mortgage's fees are its escrow. */
  type: string;
  value: LoanDraft;
  onChange: (d: LoanDraft) => void;
  /** The fields were filled in from the YNAB import. */
  imported?: boolean;
  /** Fills the fields from the YNAB import's terms, when it has some to offer. */
  onUseImported?: () => void;
  /** Start in the rate field (opened from "Edit loan details"). */
  focus?: boolean;
}) {
  const set = (patch: Partial<LoanDraft>) => onChange({ ...value, ...patch });
  const mortgage = type === "mortgage";
  const monthlyFees = mortgage ? t("Monthly escrow") : t("Monthly fees");
  return (
    <fieldset className="loan-fields">
      <legend>{t("Loan details")}</legend>
      {imported ? (
        <p className="help">{t("Filled in from your YNAB import. Check them, then save.")}</p>
      ) : (
        onUseImported && (
          <p className="help">
            {t("Your YNAB import has this loan's terms.")}{" "}
            <button type="button" className="link-button" onClick={onUseImported}>
              {t("Use them")}
            </button>
          </p>
        )
      )}
      <div className="form-grid">
        <label>
          {t("Interest rate (%)")}
          <input
            aria-label={t("Interest rate")}
            inputMode="decimal"
            placeholder="0"
            data-autofocus={focus || undefined}
            value={value.rate}
            onChange={(e) => set({ rate: e.target.value })}
          />
        </label>
        <label>
          {t("Monthly payment")}
          <PrivateAmountInput
            aria-label={t("Monthly payment")}
            inputMode="decimal"
            placeholder={editableAmount(0)}
            value={value.payment}
            onChange={(e) => set({ payment: e.target.value })}
          />
        </label>
        <label>
          {monthlyFees}
          <PrivateAmountInput
            aria-label={monthlyFees}
            inputMode="decimal"
            placeholder={editableAmount(0)}
            value={value.fees}
            onChange={(e) => set({ fees: e.target.value })}
          />
        </label>
      </div>
      <div className="field">
        <span>{t("Payment category")}</span>
        <CategoryPicker
          budget={budget}
          label={t("Payment category")}
          value={value.category || null}
          onChange={(category) => set({ category })}
          placeholder={t("Where the payment comes from")}
        />
      </div>
      <RateChanges value={value.rateHistory} onChange={(rateHistory) => set({ rateHistory })} />
      <p className="help">
        {mortgage
          ? t("The payment includes the escrow. The month's interest and escrow are added to the loan with its first payment each month. Leave the payment blank for no loan details.")
          : t("The payment includes the fees. The month's interest and fees are added to the loan with its first payment each month. Leave the payment blank for no loan details.")}
      </p>
    </fieldset>
  );
}
