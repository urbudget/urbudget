// Brief 01 (Requests 35, 36, 50): the review of an edit that needs the person's approval before it
// is saved (edit_review.rs): changes to reconciled entries of an account that asks first (F05). The
// engine refuses such an edit with a CONFIRM_RECONCILED: message; the window asks for its review,
// shows it here, and saves again with the review's key. STALE_PREVIEW: means the edit or budget
// changed since the review was shown: it is reviewed and asked again. A budget's move to the newer
// format asks nothing (the owner's decision of 19 Dec 2026): the engine makes it with the edit.
import { useEffect, useRef } from "react";
import { Modal } from "./forms";
import { formatDate, money } from "./format";
import { formatCount, list, msg, t, tn } from "./i18n";
import { useToast } from "./ui";
import type { Account, Budget } from "./types";
import type { AccountUpdateImpact } from "./accounts";
import { RevealButton, useMasked, useReveal } from "./ui/privacy";

export type Approval = { previewKey: string };
export type Posting = { accountId: string; amount: number; date: string; status: "cleared" | "uncleared" | "reconciled" };
export type ReconciledChange = {
  transactionId: string;
  leg?: string;
  side: "source" | "destination";
  payee: string;
  before?: Posting;
  after?: Posting;
};
export type ReconciledAccount = {
  accountId: string;
  name: string;
  changes: number;
  balanceBefore: number;
  balanceAfter: number;
  clearedBefore: number;
  clearedAfter: number;
};
export type Review = {
  revision: number;
  summary: unknown;
  reconciled?: { transactions: number; changes: ReconciledChange[]; accounts: ReconciledAccount[] };
  sections?: Record<string, unknown>;
  approvals: "reconciled"[];
  asOf?: string;
  previewKey: string;
};
/** What the person chose: save with the review's key, or keep things as they are. */
export type ReviewAnswer = "approve" | "later";

const CODES = ["CONFIRM_RECONCILED:", "STALE_PREVIEW:"];
/** A refusal the person can answer by reviewing the edit. */
export const needsReview = (error: unknown) => {
  const message = String(error).replace(/^Error: /, "");
  return CODES.some((code) => message.startsWith(code));
};
/** The person chose not to save an edit that needed approval: nothing was saved. Not an error to
 * show; a form that sent it stays open to try again. */
export class ReviewDeclined extends Error {
  constructor(readonly answer: Exclude<ReviewAnswer, "approve">) {
    super(t("Not saved."));
    this.name = "ReviewDeclined";
  }
}
/**
 * Review 5, as Android says it (brief 01 wave 3): a change declined at its review saved nothing and
 * is kept, an edit in Redo and an Undo or Redo where it was. Each one's message says so and offers
 * Try again, which makes it again and reviews it again. `notSaved` is the newest one's number
 * (useBudget), 0 for none.
 */
export function useNotSavedMessage(notSaved: number, tryAgain: (id: number) => unknown) {
  const toast = useToast();
  const again = useRef(tryAgain);
  again.current = tryAgain;
  useEffect(() => {
    if (!notSaved) return;
    toast({ message: t("Not saved. Your change is still here to try again."), action: { label: t("Try again"), onClick: () => again.current(notSaved) } });
  }, [notSaved, toast]);
}
/** Whether an undo or redo between these could change a protected reconciled entry, so it is
 * reviewed first; otherwise it stays immediate. */
export const protectsReconciled = (...budgets: (Budget | null | undefined)[]) =>
  budgets.some((b) => b?.accounts.some((a: Account) => a.confirmReconciledChanges === true));

const STATUS: Record<Posting["status"], string> = {
  cleared: msg("Cleared"),
  uncleared: msg("Uncleared"),
  reconciled: msg("Reconciled"),
};
const posting = (p: Posting | undefined, exact = false) =>
  p ? `${formatDate(p.date)} · ${money(p.amount, { exact })} · ${t(STATUS[p.status] ?? p.status)}` : t("None");

/** A short, generic line for what the review's other owners add, or an impact field this build
 * doesn't know yet: its name in words, and a count or yes. */
export function genericLine(key: string, value: unknown): string | null {
  const words = key.replace(/([a-z])([A-Z])/g, "$1 $2").toLowerCase();
  const name = words.charAt(0).toUpperCase() + words.slice(1);
  if (value === null || value === undefined || value === false) return null;
  if (Array.isArray(value)) return value.length ? `${name}: ${value.length}` : null;
  if (typeof value === "number") return `${name}: ${value}`;
  if (typeof value === "string") return value ? `${name}: ${value}` : null;
  if (value === true) return name;
  if (typeof value === "object") return Object.keys(value).length ? name : null;
  return null;
}

/** The review of an edit before it's saved: reconciled entries with their accounts' balances
 * before and after. */
export function EditReviewDialog({
  review,
  answer,
}: {
  review: Review;
  answer: (answer: ReviewAnswer) => void;
}) {
  const reconciled = review.approvals.includes("reconciled") ? review.reconciled : undefined;
  const names = new Map((reconciled?.accounts ?? []).map((a) => [a.accountId, a.name]));
  // A transfer with both sides changed shows which side each line is.
  const sides = new Map<string, number>();
  for (const c of reconciled?.changes ?? []) sides.set(c.transactionId, (sides.get(c.transactionId) ?? 0) + 1);
  const others = Object.entries(review.sections ?? {}).map(([k, v]) => genericLine(k, v)).filter((l): l is string => !!l);
  // Hide amounts (F16): approving a change to reconciled entries is a review of money; its eye
  // shows this review's figures until it closes or the window is left.
  const masked = useMasked();
  const reveal = useReveal();
  const exact = !masked || reveal.revealed;
  return (
    <Modal title={t("Change reconciled entries?")} close={() => answer("later")} wide={!!reconciled}>
      <div className="edit-review">
        {reconciled && (
          <section className="edit-review-reconciled">
            <p>{t("This changes reconciled entries in an account that asks before they change.")}</p>
            {masked && (
              <div className="masked-block-bar">
                <RevealButton revealed={reveal.revealed} onToggle={reveal.toggle} label={t("Show amounts")} />
              </div>
            )}
            <ul className="edit-review-changes">
              {reconciled.changes.map((c, i) => {
                const account = names.get((c.after ?? c.before)?.accountId ?? "") ?? "";
                const side = (sides.get(c.transactionId) ?? 0) > 1 || c.side === "destination"
                  ? c.side === "source" ? t("Outgoing side") : t("Incoming side")
                  : "";
                return (
                  <li key={`${c.transactionId}:${c.leg ?? ""}:${c.side}:${i}`} className="edit-review-change">
                    <strong>{c.payee || t("No payee")}</strong>
                    <small className="muted">{[account, side].filter(Boolean).join(" · ")}</small>
                    <div className="edit-review-figures">
                      <span>{t("Before")}: {posting(c.before, exact)}</span>
                      <span>{t("After")}: {c.after ? posting(c.after, exact) : t("Deleted")}</span>
                    </div>
                  </li>
                );
              })}
            </ul>
            <table className="edit-review-accounts">
              <thead>
                <tr>
                  <th scope="col">{t("Account")}</th>
                  <th scope="col">{t("Balance")}</th>
                  <th scope="col">{t("Cleared balance")}</th>
                </tr>
              </thead>
              <tbody>
                {reconciled.accounts.map((a) => (
                  <tr key={a.accountId}>
                    <th scope="row">{a.name}</th>
                    <td>{t("{before} to {after}", { before: money(a.balanceBefore, { exact }), after: money(a.balanceAfter, { exact }) })}</td>
                    <td>{t("{before} to {after}", { before: money(a.clearedBefore, { exact }), after: money(a.clearedAfter, { exact }) })}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        )}
        {others.length > 0 && (
          <ul className="edit-review-other muted">
            {others.map((line) => <li key={line}>{line}</li>)}
          </ul>
        )}
      </div>
      <div className="modal-actions">
        <button className="secondary" onClick={() => answer("later")}>
          {t("Cancel")}
        </button>
        <button className="primary" onClick={() => answer("approve")}>
          {t("Save the change")}
        </button>
      </div>
    </Modal>
  );
}

const IMPACT_KNOWN = new Set(["paymentCategory", "paymentCategoryAdded", "loanCapableBefore", "loanCapableAfter", "loanTerms", "schedules", "loans"]);
/** What an account's close, reopen, type change or removal touches beyond the account, as lines to
 * show before it's saved (accounts.rs `update_impact`). Fields this build doesn't know yet (brief 05
 * adds some) are shown generically. Empty when it touches nothing else. */
export function impactLines(impact: AccountUpdateImpact & Record<string, unknown>, budget: Pick<Budget, "schedules">): string[] {
  const lines: string[] = [];
  if (impact.schedules?.length) {
    const names = impact.schedules
      .map((id) => budget.schedules?.find((s) => s.id === id))
      .map((s) => s?.transaction.payee || "")
      .filter(Boolean);
    lines.push(
      names.length
        ? t("Scheduled transactions that use this account stay as they are: {schedules}.", { schedules: list(names) })
        : t("Scheduled transactions that use this account stay as they are."),
    );
  }
  if (impact.loanTerms) lines.push(t("Its loan details are kept."));
  if (impact.loanCapableBefore && !impact.loanCapableAfter) lines.push(t("Loan details won't be offered for this account type."));
  if (!impact.loanCapableBefore && impact.loanCapableAfter) lines.push(t("Loan details will be offered for this account type."));
  if (impact.paymentCategory) lines.push(t("Its payment category is renamed {name}.", { name: impact.paymentCategory[1] }));
  if (impact.paymentCategoryAdded) lines.push(t("A payment category is added for it."));
  // The loan payoff plans this account is the loan or the payment source of (loan_writes.rs
  // `account_effects`): a sentence to translate, not the field's name (A6-F13).
  const loans = impact.loans;
  if (Array.isArray(loans) && loans.length)
    lines.push(tn(loans.length, "{count} loan payoff plan uses this account.", "{count} loan payoff plans use this account.", { count: formatCount(loans.length) }));
  for (const [key, value] of Object.entries(impact)) {
    if (IMPACT_KNOWN.has(key) && !(key === "loans" && !Array.isArray(value))) continue;
    const line = genericLine(key, value);
    if (line) lines.push(line);
  }
  return lines;
}
