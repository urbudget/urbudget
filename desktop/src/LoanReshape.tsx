import { useState } from "react";
import { Plus, X } from "lucide-react";
import { api } from "./bridge";
import { Modal } from "./forms";
import { CategoryPicker, usePageData } from "./ui";
import { editableAmount, errorText, evaluateAmount, formatDate, money } from "./format";
import { useLoanActions } from "./Planning";
import { ReviewDeclined } from "./EditReview";
import { id, today, type Budget } from "./types";
import { t } from "./i18n";
import { PrivateAmountInput } from "./ui/privacy";
import "./loans.css";

type Component = "interest" | "fees" | "escrow" | "unclassified";
type Setup = {
  transactionId: string;
  loanAccountId: string;
  shape: "split" | "collapse";
  dueDate: string;
  gross: number;
  estimates: { transactionId: string; date: string; interest: number; fees: number; escrow: number; unclassified: number }[];
  costLines: { legId?: string; categoryId?: string; amount: number }[];
  preview?: { owedBefore: number; owedAfter: number; section?: { transactions?: { transactionId: string; before: unknown; after: unknown }[] } };
};
type Line = { component: Component; amount: string; category: string };

const COMPONENTS: [Component, () => string][] = [
  ["interest", () => t("Interest")],
  ["fees", () => t("Fees")],
  ["escrow", () => t("Escrow")],
  ["unclassified", () => t("Other charges")],
];

/**
 * The loan-payment review sheet (03a's proposal, L07): the one place a planned loan payment's
 * lines change shape. A whole transfer gets its interest and fees as their own lines, each with
 * its charge type and the estimates it replaces; a split one is combined back into one transfer,
 * its costs kept as a charge on the loan. The engine previews the change with the review's own
 * loan section and what's owed before and after; saving is loanReshapePayment with brief 01's review.
 */
export function LoanReshape({ budget, transactionId, loanAccountId, close }: { budget: Budget; transactionId: string; loanAccountId: string; close: () => void }) {
  const actions = useLoanActions();
  const [lines, setLines] = useState<Line[]>([{ component: "interest", amount: "", category: "" }]);
  const [replaces, setReplaces] = useState<Set<string> | null>(null);
  const [chargeId] = useState(() => `loan-statement-${id()}`);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const asOfDate = today();
  const base = { loanAccountId, transactionId, asOfDate };
  const first = usePageData<Setup>("loanReshape", [transactionId], (signal) => api.loanRead<Setup>(budget, "loanReshapeSetup", base, signal), [budget]);
  const setup = first.current && !first.error ? first.data : undefined;
  const chosen = replaces ?? new Set(setup?.estimates.map((e) => e.transactionId) ?? []);
  let costs: { component: Component; amount: number; categoryId?: string }[] | null = [];
  try {
    costs = lines.filter((l) => l.amount.trim()).map((l) => ({ component: l.component, amount: evaluateAmount(l.amount), ...(l.category ? { categoryId: l.category } : {}) }));
    if (costs.some((c) => c.amount <= 0)) costs = null;
  } catch {
    costs = null;
  }
  const answers =
    setup?.shape === "collapse"
      ? { chargeId }
      : costs && costs.length
        ? { costs, replaces: [...chosen] }
        : null;
  const ask = answers ? { ...base, ...answers } : null;
  const previewPage = usePageData<Setup>(
    "loanReshapePreview",
    [transactionId, JSON.stringify(ask)],
    ask ? (signal) => api.loanRead<Setup>(budget, "loanReshapeSetup", ask, signal) : null,
    [budget],
  );
  const preview = previewPage.current && !previewPage.error ? previewPage.data?.preview : undefined;
  const save = async () => {
    if (!actions?.change || !setup || !answers || busy) return;
    setBusy(true);
    setError("");
    try {
      await actions.change(
        "loanReshapePayment",
        { transactionId, loanAccountId, shape: setup.shape, ...answers },
        setup.shape === "split" ? t("Split the interest and fees out of the payment.") : t("Combined the payment's lines into one transfer."),
      );
      close();
    } catch (e) {
      if (!(e instanceof ReviewDeclined)) setError(errorText(e));
      setBusy(false);
    }
  };
  const removed = preview?.section?.transactions?.filter((x) => x.after === null).length ?? 0;
  return (
    <Modal title={t("Review payment lines")} close={close} className="loan-reshape">
      {first.error && <p className="form-error" role="alert">{first.error}</p>}
      {setup && (
        <>
          <p className="help">
            {t("A {amount} payment for the installment due {date}. It stays that amount and counts for that installment.", {
              amount: money(setup.gross),
              date: formatDate(setup.dueDate),
            })}
          </p>
          {setup.shape === "split" ? (
            <>
              <fieldset className="loan-reshape-lines" disabled={busy}>
                <legend>{t("Interest and fees paid with it")}</legend>
                {lines.map((l, i) => (
                  <div key={i} className="form-grid">
                    <label>
                      {t("Charge type")}
                      <select value={l.component} onChange={(e) => setLines(lines.map((x, j) => (j === i ? { ...x, component: e.target.value as Component } : x)))}>
                        {COMPONENTS.map(([value, label]) => (
                          <option key={value} value={value}>
                            {label()}
                          </option>
                        ))}
                      </select>
                    </label>
                    <label>
                      {t("Amount")}
                      <PrivateAmountInput aria-label={t("Charge amount")} inputMode="decimal" placeholder={editableAmount(0)} value={l.amount}
                        onChange={(e) => setLines(lines.map((x, j) => (j === i ? { ...x, amount: e.target.value } : x)))} />
                    </label>
                    <div className="field">
                      <span>{t("Category")}</span>
                      <CategoryPicker budget={budget} label={t("Charge category")} value={l.category || null}
                        onChange={(c) => setLines(lines.map((x, j) => (j === i ? { ...x, category: c } : x)))} placeholder={t("The payment's category")} />
                    </div>
                    {lines.length > 1 && (
                      <button type="button" className="icon-button" aria-label={t("Remove line")} onClick={() => setLines(lines.filter((_, j) => j !== i))}>
                        <X size={14} />
                      </button>
                    )}
                  </div>
                ))}
                <button type="button" className="link-button" onClick={() => setLines([...lines, { component: "fees", amount: "", category: "" }])}>
                  <Plus size={13} aria-hidden /> {t("Add a line")}
                </button>
              </fieldset>
              {setup.estimates.length > 0 && (
                <fieldset className="loan-reshape-lines" disabled={busy}>
                  <legend>{t("Estimated charges these lines replace")}</legend>
                  {setup.estimates.map((e) => (
                    <label key={e.transactionId} className="checkbox-label">
                      <input
                        type="checkbox"
                        checked={chosen.has(e.transactionId)}
                        onChange={(ev) => {
                          const next = new Set(chosen);
                          if (ev.target.checked) next.add(e.transactionId);
                          else next.delete(e.transactionId);
                          setReplaces(next);
                        }}
                      />
                      {t("{amount} estimated on {date}", { amount: money(e.interest + e.fees + e.escrow + e.unclassified), date: formatDate(e.date) })}
                    </label>
                  ))}
                </fieldset>
              )}
              {costs === null && <p className="form-error">{t("Enter amounts like 50 or 25.50.")}</p>}
            </>
          ) : (
            <p className="help">
              {t("Its {count} cost lines ({amount}) become one charge on the loan, kept as the statement's record; the payment becomes one transfer.", {
                count: String(setup.costLines.length),
                amount: money(setup.costLines.reduce((n, l) => n + l.amount, 0)),
              })}
            </p>
          )}
          {preview && (
            <ul className="loan-applied" role="status" aria-label={t("What changes")}>
              <li>{t("Owed now: {before}; after this change: {after}", { before: money(Math.max(0, preview.owedBefore)), after: money(Math.max(0, preview.owedAfter)) })}</li>
              {removed > 0 && <li>{t("{count} estimated charges are removed.", { count: String(removed) })}</li>}
            </ul>
          )}
          {previewPage.error && <p className="form-error" role="alert">{previewPage.error}</p>}
        </>
      )}
      {error && <p className="form-error" role="alert">{error}</p>}
      <div className="modal-actions">
        <button type="button" className="secondary" onClick={close}>
          {t("Cancel")}
        </button>
        <button className="primary" disabled={busy || !preview || !actions?.change} onClick={() => void save()}>
          {t("Save")}
        </button>
      </div>
    </Modal>
  );
}
