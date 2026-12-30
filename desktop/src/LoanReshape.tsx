import { useState } from "react";
import { Plus, X } from "lucide-react";
import { api } from "./bridge";
import { Modal } from "./forms";
import { CancelButton, Unsaved } from "./Unsaved";
import { CategoryPicker, useMeanwhile, usePageData } from "./ui";
import { editableAmount, errorText, evaluateAmount, formatDate, money } from "./format";
import { useLoanActions } from "./Planning";
import { estimateText, estimateWaivesText, removedWaivedText, useRepairChoices, withIds } from "./loanQuote";
import { ReviewDeclined } from "./EditReview";
import { id, today, type Budget } from "./types";
import { formatCount, t, tn } from "./i18n";
import { PrivateAmountInput } from "./ui/privacy";
import "./loans.css";

type Component = "interest" | "fees" | "escrow" | "unclassified";
type Setup = {
  transactionId: string;
  loanAccountId: string;
  shape: "split" | "collapse";
  dueDate: string;
  gross: number;
  /** `total`: its parts added up (loan_views.rs `EstimateRow`). */
  estimates: { transactionId: string; date: string; interest: number; fees: number; escrow: number; unclassified: number; total: number }[];
  costLines: { legId?: string; categoryId?: string; amount: number }[];
  /** What a collapse folds back into the payment: the cost lines added up. */
  costTotal: number;
  preview?: { owedBefore: number; owedAfter: number; section?: { transactions?: { transactionId: string; before: unknown; after: unknown }[] } };
};
type Line = { key: string; component: Component; amount: string; category: string };

const COMPONENTS: [Component, () => string][] = [
  ["interest", () => t("Interest")],
  ["fees", () => t("Fees")],
  ["escrow", () => t("Escrow")],
  ["unclassified", () => t("Other charges")],
];

/** The estimates ticked to be replaced (all of them until one is unticked), among those the setup lists now. */
function chosenOf(replaces: Set<string> | null, estimates: { transactionId: string }[] | undefined): Set<string> {
  const listed = (estimates ?? []).map((e) => e.transactionId);
  return new Set(replaces ? listed.filter((id) => replaces.has(id)) : listed);
}

/**
 * The loan-payment review sheet (03a's proposal, L07): the one place a planned loan payment's
 * lines change shape. A whole transfer gets its interest and fees as their own lines, each with
 * its charge type and the estimates it replaces; a split one is combined back into one transfer,
 * its costs kept as a charge on the loan. The engine previews the change with the review's own
 * loan section and what's owed before and after; saving is loanReshapePayment with brief 01's review.
 */
export function LoanReshape({ budget, transactionId, loanAccountId, close }: { budget: Budget; transactionId: string; loanAccountId: string; close: () => void }) {
  const actions = useLoanActions();
  const [lines, setLines] = useState<Line[]>(() => [{ key: id(), component: "interest", amount: "", category: "" }]);
  const [replaces, setReplaces] = useState<Set<string> | null>(null);
  const [chargeId] = useState(() => `loan-statement-${id()}`);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const asOfDate = today();
  const base = { loanAccountId, transactionId, asOfDate };
  const first = usePageData<Setup>("loanReshape", [transactionId], (signal) => api.engineRead<Setup>(budget, "loanReshapeSetup", base, signal), [budget]);
  const setup = first.current && !first.error ? first.data : undefined;
  // Only estimates the current setup still lists: one gone since it was ticked isn't sent.
  const chosen = chosenOf(replaces, setup?.estimates);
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
    ask ? (signal) => api.engineRead<Setup>(budget, "loanReshapeSetup", ask, signal) : null,
    [budget],
    { typed: lines.map((l) => l.amount).join("\n") },
  );
  const preview = previewPage.current && !previewPage.error ? previewPage.data?.preview : undefined;
  // What it comes to, the last one's while another amount is typed; only `preview` can be saved.
  const last = useMeanwhile(previewPage, String(!!ask))?.preview;
  const seen = ask && !previewPage.error ? last : undefined;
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
  const removed = seen?.section?.transactions?.filter((x) => x.after === null).length ?? 0;
  return (
    <Modal title={t("Review payment lines")} close={close} className="loan-reshape">
      <Unsaved draft={[lines.map(({ component, amount, category }) => [component, amount, category]), replaces && [...replaces]]} />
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
                  <div key={l.key} className="form-grid">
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
                <button type="button" className="link-button" onClick={() => setLines([...lines, { key: id(), component: "fees", amount: "", category: "" }])}>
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
                      {t("{amount} estimated on {date}", { amount: money(e.total), date: formatDate(e.date) })}
                    </label>
                  ))}
                </fieldset>
              )}
              {costs === null && <p className="form-error">{t("Enter amounts like 50 or 25.50.")}</p>}
            </>
          ) : (
            <p className="help">
              {tn(setup.costLines.length, "Its {count} cost line ({amount}) becomes one charge on the loan, kept as the statement's record; the payment becomes one transfer.",
                "Its {count} cost lines ({amount}) become one charge on the loan, kept as the statement's record; the payment becomes one transfer.", {
                count: formatCount(setup.costLines.length),
                amount: money(setup.costTotal),
              })}
            </p>
          )}
          {seen && (
            <ul className="loan-applied" role="status" aria-label={t("What changes")}>
              <li>{t("Owed now: {before}; after this change: {after}", { before: money(Math.max(0, seen.owedBefore)), after: money(Math.max(0, seen.owedAfter)) })}</li>
              {removed > 0 && <li>{tn(removed, "{count} estimated charge is removed.", "{count} estimated charges are removed.", { count: formatCount(removed) })}</li>}
            </ul>
          )}
          {previewPage.error && <p className="form-error" role="alert">{previewPage.error}</p>}
        </>
      )}
      {error && <p className="form-error" role="alert">{error}</p>}
      <div className="modal-actions">
        <CancelButton disabled={busy} />
        <button className="primary" disabled={busy || !preview || !actions?.change} onClick={() => void save()}>
          {t("Save")}
        </button>
      </div>
    </Modal>
  );
}

type StatementSetup = {
  transactionId: string;
  loanAccountId: string;
  date: string;
  amount: number;
  dueDates: string[];
  dueDate: string;
  estimates: Setup["estimates"];
  preview?: Setup["preview"];
};

/**
 * A lender's charge on a planned loan that says no month (05's UnknownCharge review, 04's lender's
 * row with fees or escrow and no estimate to split from): the person picks the installment it's the
 * statement of and splits it into interest, fees, escrow and other charges adding up to it, and the
 * estimates it replaces. The engine previews it (loanStatementSetup); saving is loanRepairCharge's
 * useStatement with brief 01's review.
 */
export function LoanStatement({ budget, transactionId, loanAccountId, close }: { budget: Budget; transactionId: string; loanAccountId: string; close: () => void }) {
  const actions = useLoanActions();
  const [due, setDue] = useState("");
  const [parts, setParts] = useState<Record<Component, string>>({ interest: "", fees: "", escrow: "", unclassified: "" });
  const [replaces, setReplaces] = useState<Set<string> | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const base = { loanAccountId, transactionId, asOfDate: today(), ...(due ? { dueDate: due } : {}) };
  const first = usePageData<StatementSetup>("loanStatement", [transactionId, due], (signal) => api.engineRead<StatementSetup>(budget, "loanStatementSetup", base, signal), [budget]);
  const setup = first.current && !first.error ? first.data : undefined;
  // Only estimates the current setup still lists: one gone since it was ticked isn't sent.
  const chosen = chosenOf(replaces, setup?.estimates);
  let values: Record<Component, number> | null = null;
  try {
    values = Object.fromEntries(COMPONENTS.map(([c]) => [c, parts[c].trim() ? evaluateAmount(parts[c]) : 0])) as Record<Component, number>;
    if (Object.values(values).some((v) => v < 0)) values = null;
  } catch {
    values = null;
  }
  const total = values ? Object.values(values).reduce((n, v) => n + v, 0) : 0;
  const answers = setup && values && total === setup.amount ? { ...values, replaces: [...chosen] } : null;
  const previewPage = usePageData<StatementSetup>(
    "loanStatementPreview",
    [transactionId, JSON.stringify({ base, answers })],
    answers ? (signal) => api.engineRead<StatementSetup>(budget, "loanStatementSetup", { ...base, ...answers }, signal) : null,
    [budget],
  );
  const preview = answers && previewPage.current && !previewPage.error ? previewPage.data?.preview : undefined;
  const save = async () => {
    if (!actions?.change || !setup || !answers || busy) return;
    setBusy(true);
    setError("");
    try {
      await actions.change("loanRepairCharge", { loanAccountId, dueDate: setup.dueDate, action: "useStatement", transactionId, ...answers },
        t("Saved the lender's charge as the {date} statement.", { date: formatDate(setup.dueDate) }));
      close();
    } catch (e) {
      if (!(e instanceof ReviewDeclined)) setError(errorText(e));
      setBusy(false);
    }
  };
  return (
    <Modal title={t("Split the lender's charge")} close={close}>
      <Unsaved draft={[due, parts, replaces && [...replaces]]} />
      {first.error && <p className="form-error" role="alert">{first.error}</p>}
      {setup && (
        <>
          <p className="help">{t("A {amount} charge on {date}. Choose the installment it's the statement of and what it's made of.", { amount: money(setup.amount), date: formatDate(setup.date) })}</p>
          <fieldset className="loan-reshape-lines" disabled={busy}>
            <label>
              {t("Installment")}
              <select value={setup.dueDate} onChange={(e) => { setDue(e.target.value); setReplaces(null); }}>
                {setup.dueDates.map((d) => <option key={d} value={d}>{t("Due {date}", { date: formatDate(d) })}</option>)}
              </select>
            </label>
            <div className="form-grid">
              {COMPONENTS.map(([c, label]) => (
                <label key={c}>
                  {label()}
                  <PrivateAmountInput aria-label={label()} inputMode="decimal" placeholder={editableAmount(0)} value={parts[c]} onChange={(e) => setParts({ ...parts, [c]: e.target.value })} />
                </label>
              ))}
            </div>
          </fieldset>
          {values === null ? <p className="form-error">{t("Enter amounts like 50 or 25.50.")}</p>
            : total !== setup.amount && <p className="help">{t("The parts add up to {total} of the {amount} charge.", { total: money(total), amount: money(setup.amount) })}</p>}
          {setup.estimates.length > 0 && (
            <fieldset className="loan-reshape-lines" disabled={busy}>
              <legend>{t("Estimated charges these lines replace")}</legend>
              {setup.estimates.map((e) => (
                <label key={e.transactionId} className="checkbox-label">
                  <input type="checkbox" checked={chosen.has(e.transactionId)} onChange={(ev) => {
                    const next = new Set(chosen);
                    if (ev.target.checked) next.add(e.transactionId);
                    else next.delete(e.transactionId);
                    setReplaces(next);
                  }} />
                  {t("{amount} estimated on {date}", { amount: money(e.total), date: formatDate(e.date) })}
                </label>
              ))}
            </fieldset>
          )}
          {preview && (
            <ul className="loan-applied" role="status" aria-label={t("What changes")}>
              <li>{t("Owed now: {before}; after this change: {after}", { before: money(Math.max(0, preview.owedBefore)), after: money(Math.max(0, preview.owedAfter)) })}</li>
            </ul>
          )}
          {previewPage.error && <p className="form-error" role="alert">{previewPage.error}</p>}
        </>
      )}
      {error && <p className="form-error" role="alert">{error}</p>}
      <div className="modal-actions">
        <CancelButton disabled={busy} />
        <button className="primary" disabled={busy || !preview || !actions?.change} onClick={() => void save()}>{t("Save")}</button>
      </div>
    </Modal>
  );
}

/**
 * Removing a planned loan's estimated charge from the register (loan-records.md, "Deleting an
 * estimate"): an estimate still needed for a paid installment is removed only with its part
 * waived in the same change (`loanRepairCharge` delete with `waive`); one another saved charge
 * or a waiver already covers goes as it is. Cancel leaves the debit as it was.
 */
export function LoanEstimateRemove({ budget, transactionId, loanAccountId, close }: { budget: Budget; transactionId: string; loanAccountId: string; close: () => void }) {
  const actions = useLoanActions();
  const { choices, error: readError } = useRepairChoices(budget, loanAccountId, true, transactionId);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const e = choices?.estimate;
  const remove = async () => {
    if (!e || !actions?.writes || busy) return;
    setBusy(true);
    setError("");
    try {
      await actions.writes(withIds([e.remove]), e.required
        ? removedWaivedText(e.component, { date: formatDate(e.dueDate) })
        : t("Removed the estimate."));
      close();
    } catch (err) {
      if (!(err instanceof ReviewDeclined)) setError(errorText(err));
      setBusy(false);
    }
  };
  return (
    <Modal title={t("Remove the estimate?")} close={close}>
      {readError && <p className="form-error" role="alert">{readError}</p>}
      {e && (
        <>
          <p className="help">{estimateText(e.component, { amount: money(e.amount), date: formatDate(e.dueDate) })}</p>
          <p className="help">
            {e.required
              ? estimateWaivesText(e.component)
              : t("Another charge or a waiver already covers it, so it can go as it is.")}
          </p>
        </>
      )}
      {error && <p className="form-error" role="alert">{error}</p>}
      <div className="modal-actions">
        <button type="button" className="secondary" disabled={busy} onClick={close}>{t("Cancel")}</button>
        <button className="danger" disabled={busy || !e || !actions?.writes} onClick={() => void remove()}>
          {e?.required ? t("Waive and remove") : t("Remove estimate")}
        </button>
      </div>
    </Modal>
  );
}
