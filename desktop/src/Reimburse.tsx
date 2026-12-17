import { useEffect, useMemo, useRef, useState } from "react";
import { CircleCheck, HandCoins } from "lucide-react";
import { Modal } from "./forms";
import { DateInput, PayeeInput } from "./ui";
import { Placeholder } from "./ui/page";
import { editableAmount, errorText, evaluateAmount, formatDate, money } from "./format";
import { getPref } from "./prefs";
import { AppliedChangeError } from "./useBudget";
import { id, today, type Budget, type Transaction } from "./types";
import type { ReimbursementDetails, ReimbursementPreview, ReimburseRequest } from "./reimbursements";
import { CONFIRM_REDUCED_DETAIL, STALE_PREVIEW, engineCode } from "./engineCodes";
import { formatCount, t } from "./i18n";
import { PrivateAmountInput } from "./ui/privacy";

/**
 * Money that came back for an expense: a friend's share of a dinner, a work trip paid back. All of
 * what's left or part of it, as a new deposit or out of one already in the register (a bank
 * file's, say). The engine puts it in the expense's categories so the spending nets out
 * (crates/urbudget-core/src/reimburse.rs) and decides which deposits can be deleted.
 */
export function ReimburseForm({
  budget,
  expense,
  load,
  record,
  reverse,
  preview,
  close,
}: {
  budget: Budget;
  expense: Transaction;
  /** Reads the expense's reimbursements and the deposits that could pay it back, from `budget`. */
  load: (signal: AbortSignal) => Promise<ReimbursementDetails>;
  record: (request: ReimburseRequest) => Promise<void>;
  /** What `record` would write for the same request (reimburse::preview): read when the engine
   * asks for consent to less detail, or says the consent given no longer holds. */
  preview: (request: ReimburseRequest) => Promise<ReimbursementPreview>;
  reverse: (transactionId: string, deleteTransaction: boolean) => Promise<void>;
  close: () => void;
}) {
  const [details, setDetails] = useState<ReimbursementDetails | null>(null);
  const [loadError, setLoadError] = useState("");
  const [account, setAccount] = useState<string | null>(null);
  const [chosen, setChosen] = useState<string | null>(null);
  const initialized = useRef(false);
  // Read again whenever the transactions change (an unlink here, a sync), from the budget as it is.
  useEffect(() => {
    const controller = new AbortController();
    load(controller.signal).then(
      (d) => {
        if (controller.signal.aborted) return;
        // Show the first result with its defaults already selected. Later reads keep manual choices.
        if (!initialized.current) {
          initialized.current = true;
          setAccount(d.accountId);
          if (d.candidates[0]?.exact) setChosen(d.candidates[0].transactionId);
        }
        setDetails(d);
        setLoadError("");
      },
      (e) => {
        if (!controller.signal.aborted) setLoadError(errorText(e));
      },
    );
    return () => controller.abort();
  }, [budget.transactions]);

  const accountName = useMemo(() => new Map(budget.accounts.map((a) => [a.id, a.name])), [budget.accounts]);
  const targets = budget.accounts.filter((a) => !a.archived && a.kind !== "tracking" && a.onBudget !== false);
  const categoryNames = useMemo(() => new Map(budget.categories.map((c) => [c.id, c.name])), [budget.categories]);
  const categories = useMemo(() => {
    const names = categoryNames;
    const ids = [...new Set(expense.splits.filter((s) => s.amount < 0 && !s.transferAccountId).map((s) => s.categoryId ?? null))];
    return ids.map((c) => (c ? (names.get(c) ?? t("Unassigned")) : t("Unassigned")));
  }, [expense, budget.categories]);

  // The new deposit keeps its id across retries, so a save that failed after landing isn't doubled.
  const [depositId] = useState(id);
  const [mode, setMode] = useState<"full" | "partial">("full");
  const [partial, setPartial] = useState("");
  const [source, setSource] = useState<"new" | "recorded">("new");
  const [date, setDate] = useState(today());
  const [from, setFrom] = useState(expense.payee);
  const [confirming, setConfirming] = useState<string | null>(null);
  const [memo, setMemo] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [retrySave, setRetrySave] = useState<(() => Promise<void>) | null>(null);
  // Money back that fits the deposit only with less detail, as the person is asked to confirm it.
  const [reduced, setReduced] = useState<ReimbursementPreview | null>(null);
  const focused = useRef(false);
  const form = useRef<HTMLFormElement>(null);
  useEffect(() => {
    if (!details || focused.current) return;
    focused.current = true;
    // The dialog opened before its form was there to focus: start in it once it is.
    requestAnimationFrame(() => {
      const active = document.activeElement;
      if (!form.current || (active && form.current.contains(active) && active.matches("input,select,textarea"))) return;
      // The amount chosen, or Done for an expense paid back in full.
      (form.current.querySelector<HTMLElement>("input[name=reimburse-amount]:checked") ?? form.current.querySelector<HTMLElement>(".modal-actions .primary"))?.focus();
    });
  }, [details]);

  const remaining = details?.remaining ?? 0;
  let typed = NaN;
  try {
    typed = partial.trim() ? evaluateAmount(partial) : NaN;
  } catch {
    // Not money yet: the caption says so once there's something to read.
  }
  const wanted = mode === "full" ? remaining : typed;
  const candidates = details?.candidates ?? [];
  // With nothing recorded to choose from (any more), it's a new deposit.
  const via = candidates.length ? source : "new";
  // A recorded deposit exactly what's left: most likely this money, so it's pointed out.
  const match = candidates[0]?.exact ? candidates[0] : undefined;
  const candidate = via === "recorded" ? candidates.find((c) => c.transactionId === chosen) : undefined;
  // A deposit with less left than asked for pays what it has.
  const amount = candidate && wanted > candidate.free ? candidate.free : wanted;
  const tooMuch = mode === "partial" && typed > remaining;
  // Money back has come in already: one dated ahead would wait in Scheduled, paying nothing back.
  const ahead = date > today();
  const receiver = targets.find((a) => a.id === account);
  const valid =
    !!details &&
    remaining > 0 &&
    Number.isFinite(amount) &&
    amount > 0 &&
    amount <= remaining &&
    !confirming &&
    (via === "recorded" ? !!candidate : !!receiver && !!date && !ahead);

  const request = (): ReimburseRequest =>
    via === "recorded" && candidate
      ? { expenseId: expense.id, amount, existingId: candidate.transactionId }
      : {
          expenseId: expense.id,
          amount,
          deposit: {
            id: depositId,
            accountId: account!,
            date,
            payee: from.trim(),
            memo: memo.trim(),
            status: getPref("newCleared") ? "cleared" : "uncleared",
          },
        };
  // A consent belongs to the request it was given for: any change to it asks again.
  const asked = `${via}|${candidate?.transactionId ?? ""}|${account ?? ""}|${date}|${amount}`;
  useEffect(() => setReduced(null), [asked]);
  const submit = async () => {
    if (busy) return;
    try {
      if (retrySave) {
        setBusy(true);
        await retrySave();
        close();
        return;
      }
      if (!details || !valid) return;
      setBusy(true);
      setError("");
      const asking = request();
      try {
        await record(reduced ? { ...asking, confirmedPreviewKey: reduced.previewKey } : asking);
      } catch (e) {
        const code = engineCode(e);
        if (code !== CONFIRM_REDUCED_DETAIL && code !== STALE_PREVIEW) throw e;
        // Nothing was written. Read afresh what would be, and ask again: never retried by itself.
        setReduced(null);
        const fresh = await preview(asking);
        if (fresh.reducedDetail) setReduced(fresh);
        if (code === STALE_PREVIEW)
          setError(t("The expense or the deposit changed since you checked. Check what will be recorded and confirm again."));
        setBusy(false);
      }
    } catch (e) {
      if (e instanceof AppliedChangeError) setRetrySave(() => e.retrySave);
      setError(errorText(e));
      setBusy(false);
    }
  };
  const doReverse = async (transactionId: string, deleteTransaction: boolean) => {
    if (busy) return;
    setBusy(true);
    try {
      setError("");
      await reverse(transactionId, deleteTransaction);
    } catch (e) {
      if (e instanceof AppliedChangeError) setRetrySave(() => e.retrySave);
      setError(errorText(e));
    } finally {
      setConfirming(null);
      setBusy(false);
    }
  };

  const reimbursed = details?.reimbursed ?? 0;
  const spent = details?.spent ?? 0;
  const done = !!details && remaining <= 0;
  const share = spent > 0 ? Math.min(100, (reimbursed / spent) * 100) : 0;
  return (
    <Modal title={t("Reimburse")} close={close} className="reimburse-dialog">
      <form
        ref={form}
        className="reimburse"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        {/* The expense, as a fact like the card payment's: when, where and what it was for above,
            who and how much below. */}
        <div className="reimburse-expense">
          <small>
            {formatDate(expense.date)} · {accountName.get(expense.accountId) ?? ""} ·{" "}
            <span>{categories.length > 1 ? t("Split") : categories[0]}</span>
          </small>
          <span>
            <strong>{expense.payee || t("No payee")}</strong>
            <b className="num">{money(details?.spent ?? -expense.amount)}</b>
          </span>
        </div>
        {details && details.reimbursements.length > 0 && (
          <section className="reimburse-so-far" aria-label={t("Reimbursed so far")}>
            <div className="reimburse-progress" aria-hidden>
              <span style={{ width: `${share}%` }} />
            </div>
            <p>{t("{reimbursed} of {spent} reimbursed", { reimbursed: money(reimbursed), spent: money(spent) })}</p>
            <ul>
              {details.reimbursements.map((r) => {
                const where = accountName.get(r.accountId) ?? "";
                return (
                  <li key={r.transactionId}>
                    <span>
                      <strong>{r.payee || where}</strong>
                      <small>
                        {formatDate(r.date)}
                        {r.payee && <> · {where}</>}
                      </small>
                    </span>
                    <b className="num positive">{money(r.amount)}</b>
                    {r.reversal === "delete" || r.reversal === "choose" ? (
                      confirming === r.transactionId ? (
                        <div className="reimburse-confirm" role="group" aria-label={t("Reimbursement")}>
                          <strong>{t("Delete {name}?", { name: t("Reimbursement") })}</strong>
                          <button type="button" className="secondary" disabled={busy} onClick={() => setConfirming(null)}>{t("Cancel")}</button>
                          {r.reversal === "choose" && (
                            <button type="button" className="secondary" disabled={busy} onClick={() => void doReverse(r.transactionId, false)}>{t("Unlink")}</button>
                          )}
                          <button type="button" className="danger" disabled={busy} onClick={() => void doReverse(r.transactionId, true)}>{t("Delete")}</button>
                        </div>
                      ) : (
                        <button type="button" className="link-button danger" disabled={busy || !!retrySave} onClick={() => setConfirming(r.transactionId)}>
                          {r.reversal === "delete" ? t("Delete…") : t("Undo")}
                        </button>
                      )
                    ) : (
                      <button type="button" className="link-button" title={t("Keep the money where it is, but stop counting it as paid back")}
                        disabled={busy || !!retrySave} onClick={() => void doReverse(r.transactionId, false)}>
                        {t("Unlink")}
                      </button>
                    )}
                  </li>
                );
              })}
            </ul>
          </section>
        )}
        {!details ? (
          loadError ? (
            <p className="form-error" role="alert">
              {loadError}
            </p>
          ) : (
            <Placeholder height={150} />
          )
        ) : done ? (
          <p className="reimburse-done">
            <CircleCheck size={16} aria-hidden /> {t("Reimbursed in full")}
          </p>
        ) : (
          <fieldset disabled={busy || !!retrySave} className="reimburse-fields">
            <fieldset className="pay-options">
              <legend>{t("How much came back?")}</legend>
              <label className={`pay-option${mode === "full" ? " chosen" : ""}`}>
                <input type="radio" name="reimburse-amount" checked={mode === "full"} onChange={() => setMode("full")} />
                <span>
                  <strong>{t("Full")}</strong>
                  <small>{t("Everything still to come back")}</small>
                </span>
                <b className="num">{money(remaining)}</b>
              </label>
              <label className={`pay-option${mode === "partial" ? " chosen" : ""}`}>
                <input type="radio" name="reimburse-amount" checked={mode === "partial"} onChange={() => setMode("partial")} />
                <span>
                  <strong>{t("Partial")}</strong>
                  {mode === "partial" && (tooMuch || (typed > 0 && typed < remaining)) && (
                    <small className={tooMuch ? "warning-text" : undefined} aria-live="polite">
                      {tooMuch
                        ? t("That's more than the {remaining} left to reimburse.", { remaining: money(remaining) })
                        : t("{left} left to reimburse after this", { left: money(remaining - typed) })}
                    </small>
                  )}
                </span>
                <PrivateAmountInput
                  aria-label={t("Amount that came back")}
                  className="num-input"
                  inputMode="decimal"
                  placeholder={editableAmount(0)}
                  value={partial}
                  onFocus={() => setMode("partial")}
                  onChange={(e) => {
                    setPartial(e.target.value);
                    setMode("partial");
                  }}
                />
              </label>
            </fieldset>
            <fieldset className="reimburse-money">
              {/* Over the fields themselves it would be a second label: there, only screen readers have it. */}
              <legend className={candidates.length ? undefined : "sr-only"}>{t("Money in")}</legend>
              {candidates.length > 0 && (
                <div className="segmented small" role="radiogroup" aria-label={t("Money in")}>
                  <button type="button" role="radio" aria-checked={source === "new"} className={source === "new" ? "selected" : ""} onClick={() => setSource("new")}>
                    {t("New deposit")}
                  </button>
                  <button
                    type="button"
                    role="radio"
                    aria-checked={source === "recorded"}
                    className={source === "recorded" ? "selected" : ""}
                    onClick={() => setSource("recorded")}
                  >
                    {t("Already recorded")}
                  </button>
                </div>
              )}
              {via === "new" && match && (
                <p className="reimburse-hint">
                  {match.payee
                    ? t("{amount} from {payee} on {date} matches.", { amount: money(match.amount), payee: match.payee, date: formatDate(match.date) })
                    : t("{amount} on {date} matches.", { amount: money(match.amount), date: formatDate(match.date) })}{" "}
                  <button
                    type="button"
                    className="link-button"
                    onClick={() => {
                      setChosen(match.transactionId);
                      setSource("recorded");
                    }}
                  >
                    {t("Use it")}
                  </button>
                </p>
              )}
              {via === "new" ? (
                <>
                  <div className="form-grid">
                    <label>
                      {t("Into account")}
                      <select value={receiver?.id ?? ""} onChange={(e) => setAccount(e.target.value)}>
                        <option disabled value="">{t("Choose account")}</option>
                        {targets.map((a) => <option key={a.id} value={a.id}>{a.name}</option>)}
                      </select>
                    </label>
                    <label>
                      {t("Date")}
                      <DateInput value={date} onChange={setDate} />
                      {ahead && (
                        <small className="warning-text" role="alert">
                          {t("Choose today or an earlier date for money that came back.")}
                        </small>
                      )}
                    </label>
                  </div>
                  {/* Who paid it back is a payee, picked or added as on the transaction form. */}
                  <div className="field">
                    <span>{t("From")}</span>
                    <PayeeInput budget={budget} value={from} onChange={setFrom} label={t("From")} placeholder={t("Who paid you back")} />
                  </div>
                  <label>
                    {t("Memo")}
                    <input placeholder={t("Optional")} value={memo} onChange={(e) => setMemo(e.target.value)} />
                  </label>
                </>
              ) : (
                <div className="reimburse-candidates" role="radiogroup" aria-label={t("Already recorded")}>
                  {candidates.map((c) => {
                    const where = accountName.get(c.accountId) ?? "";
                    return (
                      <label key={c.transactionId} className={`pay-option${chosen === c.transactionId ? " chosen" : ""}`}>
                        <input type="radio" name="reimburse-deposit" checked={chosen === c.transactionId} onChange={() => setChosen(c.transactionId)} />
                        <span>
                          <strong>
                            {c.payee || t("No payee")}
                            {c.exact && <em className="reimburse-match">{t("Match")}</em>}
                          </strong>
                          <small>
                            {formatDate(c.date)} · {where}
                            {c.free !== c.amount && <> · {t("{free} left", { free: money(c.free) })}</>}
                          </small>
                        </span>
                        <b className="num positive">{money(c.amount)}</b>
                      </label>
                    );
                  })}
                </div>
              )}
              {candidate && wanted > candidate.free && (
                <p className="help">{t("This deposit covers {free} of it.", { free: money(candidate.free) })}</p>
              )}
            </fieldset>
            <p className="help">
              {categories.length > 1
                ? t("Recorded as money back into the categories it was spent from, so the spending there nets out.")
                : t("Recorded as money back into {category}, so the spending there nets out.", { category: categories[0] ?? "" })}
            </p>
          </fieldset>
        )}
        {reduced && !done && (
          <section className="reimburse-reduced" aria-label={t("Less detail")}>
            <p>
              {t("This deposit can only take {count} lines, so each category's share goes on one line without its subcategories.", {
                count: formatCount(100),
              })}
            </p>
            <ul>
              {reduced.allocations.map((a) => (
                <li key={`${a.categoryId}:${a.subcategoryId ?? ""}`}>
                  <span>{a.categoryId ? (categoryNames.get(a.categoryId) ?? t("Deleted category")) : t("Unassigned")}</span>
                  <b className="num positive">{money(a.amount)}</b>
                </li>
              ))}
            </ul>
          </section>
        )}
        {error && (
          <p className="form-error" role="alert">
            {error}
          </p>
        )}
        <div className="modal-actions">
          {done ? (
            <button type="button" className="primary" onClick={close}>
              {t("Done")}
            </button>
          ) : (
            <>
              <button type="button" className="secondary" onClick={close}>
                {retrySave ? t("Close (draft kept)") : t("Cancel")}
              </button>
              <button className="primary" disabled={busy || (!retrySave && !valid)}>
                <HandCoins size={15} aria-hidden />{" "}
                {retrySave
                  ? t("Retry saving")
                  : reduced
                    ? t("Confirm and record {amount}", { amount: money(Number.isFinite(amount) && amount > 0 ? amount : 0) })
                    : t("Record {amount}", { amount: money(Number.isFinite(amount) && amount > 0 ? amount : 0) })}
              </button>
            </>
          )}
        </div>
      </form>
    </Modal>
  );
}
