import { useEffect, useState } from "react";
import { CreditCard, Plus } from "lucide-react";
import { Modal } from "./forms";
import { CancelButton, Unsaved } from "./Unsaved";
import { DateInput } from "./ui";
import { editableAmount, errorText, evaluateAmount, money } from "./format";
import { getPref } from "./prefs";
import { id, today, type Account, type Budget, type Transaction } from "./types";
import { t, tc } from "./i18n";
import { PrivateAmountInput } from "./ui/privacy";
import type { api } from "./bridge";

type Choice = "aside" | "balance" | "other";

/**
 * Paying a credit card: a transfer from a budget account to the card, for the money set aside in
 * its payment category, the whole balance, or another amount. As a transfer it isn't spending: it
 * uses up the payment category and lowers what the card owes. What it owes, what's set aside, the
 * accounts that can pay it and the one to start on are the engine's (accounts.rs
 * `card_payment_preview`); until they're in, the form shows none.
 */
export function CardPaymentForm({
  budget,
  card,
  balances,
  preview,
  close,
  pay,
  onAddAccount,
}: {
  budget: Budget;
  card: Account;
  /** Working balances by account id, beside each account to pay from. */
  balances: Map<string, { balance: number }>;
  preview: typeof api.cardPaymentPreview;
  close: () => void;
  /** `revision` is what the form was shown (accounts.rs `payment_revision`): sent with the payment so
   * a card, source or payment category changed since is refused. */
  pay: (t: Transaction, revision?: string, choice?: Choice) => Promise<void>;
  /** Adds an account, when none can pay the card. */
  onAddAccount?: () => void;
}) {
  const category = budget.categories.find((c) => c.paymentAccountId === card.id);
  // One ID for this payment, so a retry after a failed save records it once.
  const [paymentId] = useState(id);
  const [selected, setFrom] = useState<string>();
  const [quote, setQuote] = useState<Awaited<ReturnType<typeof api.cardPaymentPreview>>>();
  const [picked, setChoice] = useState<Choice>();
  const owed = quote?.owed;
  const aside = quote?.aside ?? null;
  const choice: Choice = picked ?? ((aside ?? 0) > 0 ? "aside" : (owed ?? 0) > 0 ? "balance" : "other");
  const sources = quote?.cardEligible ? budget.accounts.filter((a) => quote.sources.includes(a.id)) : [];
  const balanceOf = (a: Account) => balances.get(a.id)?.balance ?? 0;
  const from = selected ?? quote?.defaultSource ?? sources[0]?.id ?? "";
  const [other, setOther] = useState("");
  const [date, setDate] = useState(today());
  const [memo, setMemo] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  // What the payment depends on as the form shows it, read as it opens and whenever the source
  // changes, and again after a refusal.
  const [revisionRead, setRevisionRead] = useState(0);
  const [previewError, setPreviewError] = useState("");
  const [readFor, setReadFor] = useState<{ budget: Budget; selected?: string; attempt: number }>();
  const ready = !!(quote?.revision && readFor?.budget === budget && readFor.selected === selected && readFor.attempt === revisionRead);
  useEffect(() => {
    let live = true;
    setPreviewError("");
    preview(budget, card.id, selected).then((result) => {
      if (!live) return;
      setQuote(result);
      setReadFor({ budget, selected, attempt: revisionRead });
    }).catch((err) => { if (live) setPreviewError(errorText(err)); });
    return () => { live = false; };
  }, [preview, budget, card.id, selected, revisionRead]);
  const amount = () => (choice === "aside" ? (aside ?? 0) : choice === "balance" ? (owed ?? 0) : evaluateAmount(other || "0"));
  let shown = 0;
  try {
    shown = amount();
  } catch {
    // Shown as 0.00 until the other amount reads as money.
  }
  const source = sources.find((a) => a.id === from);
  const option = (value: Choice, title: string, detail: string, figure?: number | null) => (
    <label className={`pay-option${choice === value ? " chosen" : ""}`}>
      <input type="radio" name="pay-amount" checked={choice === value} onChange={() => setChoice(value)} />
      <span>
        <strong>{title}</strong>
        <small>{detail}</small>
      </span>
      {figure != null && <b className="num">{money(figure)}</b>}
    </label>
  );
  return (
    <Modal title={t("Pay {card}", { card: card.name })} close={close}>
      <Unsaved draft={[selected, picked, other, date, memo]} />
      <form
        className="card-payment"
        onSubmit={async (e) => {
          e.preventDefault();
          if (busy) return;
          try {
            if (!ready) return;
            const value = amount();
            if (!source) throw new Error(t("Choose the account the payment comes from."));
            if (value <= 0) throw new Error(t("Enter an amount to pay."));
            if (!date) throw new Error(t("Choose a date."));
            setBusy(true);
            setError("");
            await pay({
              id: paymentId,
              accountId: source.id,
              date,
              payee: "",
              memo,
              amount: -value,
              status: getPref("newCleared") ? "cleared" : "uncleared",
              approved: true,
              transferAccountId: card.id,
              transferStatus: "uncleared",
              transferSource: { memo },
              splits: [],
            }, quote?.revision, choice);
          } catch (err) {
            setRevisionRead((n) => n + 1);
            setError(errorText(err));
            setBusy(false);
          }
        }}
      >
        <div className="pay-facts">
          <div>
            <span>{t("Owed on the card")}</span>
            <strong className="num">{owed === undefined ? "—" : money(owed)}</strong>
          </div>
          <div>
            <span>{t("Set aside to pay it")}</span>
            <strong className="num">{aside === null ? "—" : money(aside)}</strong>
          </div>
        </div>
        <fieldset disabled={busy} style={{ border: 0, padding: 0, margin: 0, minWidth: 0, display: "contents" }}>
        <fieldset className="pay-options">
          <legend>{t("Amount")}</legend>
          {category && option("aside", t("What's set aside"), t("In the {category} payment category", { category: category.name }), aside)}
          {option("balance", t("The whole balance"), t("Pays the card off"), owed)}
          <label className={`pay-option${choice === "other" ? " chosen" : ""}`}>
            <input type="radio" name="pay-amount" checked={choice === "other"} onChange={() => setChoice("other")} />
            <span>
              <strong>{t("Another amount")}</strong>
            </span>
            <PrivateAmountInput
              aria-label={t("Payment amount")}
              className="num-input"
              inputMode="decimal"
              placeholder={editableAmount(0)}
              value={other}
              onFocus={() => setChoice("other")}
              onChange={(e) => {
                setOther(e.target.value);
                setChoice("other");
              }}
            />
          </label>
        </fieldset>
        {quote && !sources.length && (
          <p className="help">
            {t("Add a cash account in your budget to pay the card from.")}{" "}
            {onAddAccount && (
              <button type="button" className="link-button" onClick={onAddAccount}>
                <Plus size={14} aria-hidden /> {t("Add account")}
              </button>
            )}
          </p>
        )}
        <div className="form-grid">
          <label>
            {tc("source", "From")}
            <select value={source ? from : ""} onChange={(e) => setFrom(e.target.value)} disabled={!sources.length}>
              {/* One that can no longer pay it is never swapped for another: the person chooses. */}
              {!source && <option value="">{t("Choose an account.")}</option>}
              {sources.map((a) => (
                <option key={a.id} value={a.id}>
                  {t("{name} ({amount})", { name: a.name, amount: money(balanceOf(a)) })}
                </option>
              ))}
            </select>
          </label>
          <label>
            {t("Date")}
            <DateInput value={date} onChange={setDate} />
          </label>
        </div>
        <label>
          {t("Memo")}
          <input placeholder={t("Optional")} value={memo} onChange={(e) => setMemo(e.target.value)} />
        </label>
        </fieldset>
        <p className="help">
          {t("Recorded as a transfer from {from} to {card}, so it isn't spending: it uses up what's set aside and lowers what the card owes.", {
            from: source?.name ?? t("the account you choose"),
            card: card.name,
          })}
        </p>
        {previewError && <p className="form-error">{previewError}{" "}
          <button type="button" className="link-button" onClick={() => setRevisionRead((n) => n + 1)}>{t("Try again")}</button>
        </p>}
        {error && <p className="form-error">{error}</p>}
        <div className="modal-actions">
          <CancelButton />
          <button className="primary" disabled={busy || !ready || !sources.length}>
            <CreditCard size={15} aria-hidden /> {t("Pay {amount}", { amount: quote ? money(shown) : "—" })}
          </button>
        </div>
      </form>
    </Modal>
  );
}
