// Brief 01 (Requests 35, 36, 50): the review of an edit that needs the person's approval before it
// is saved (edit_review.rs): the first use of the newer budget format, and changes to reconciled
// entries of an account that asks first (F05). The engine refuses such an edit with a
// CONFIRM_UPGRADE: or CONFIRM_RECONCILED: message; the window asks for its review, shows it here,
// and saves again with the review's key. STALE_PREVIEW: means the edit or budget changed since the
// review was shown: it is reviewed and asked again.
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
export type Upgrade = { from: number; to: number; storageFrom: number; storageTo: number; reasons: string[] };
export type Review = {
  revision: number;
  summary: unknown;
  upgrade?: Upgrade;
  reconciled?: { transactions: number; changes: ReconciledChange[]; accounts: ReconciledAccount[] };
  sections?: Record<string, unknown>;
  approvals: ("upgrade" | "reconciled")[];
  asOf?: string;
  previewKey: string;
};
/** What the person chose: save with the review's key, keep things as they are, or (a budget synced
 * by the old sync) open the account's move to the new sync. */
export type ReviewAnswer = "approve" | "later" | "move";

const CODES = ["CONFIRM_UPGRADE:", "CONFIRM_RECONCILED:", "STALE_PREVIEW:"];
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

const REASONS: Record<string, string> = {
  subcategories: msg("Subcategories"),
  loanPlans: msg("Loan payoff plans"),
  loanPayments: msg("Loan payment details"),
  loanHistory: msg("Loan history"),
  loanPauses: msg("Paused loan payments"),
  reconciledProtection: msg("Asking before reconciled entries change"),
};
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

/** The review of an edit before it's saved: the format update and its reasons, and reconciled
 * entries with their accounts' balances before and after. A protocol-1 synced budget is offered
 * the account's move to the new sync instead of the update. */
export function EditReviewDialog({
  review,
  budgetName,
  oldSync,
  answer,
}: {
  review: Review;
  budgetName: string;
  /** The budget is synced by the old sync: the update waits for the account's move. */
  oldSync: boolean;
  answer: (answer: ReviewAnswer) => void;
}) {
  const upgrade = review.approvals.includes("upgrade") ? review.upgrade : undefined;
  const reconciled = review.approvals.includes("reconciled") ? review.reconciled : undefined;
  const reasons = (upgrade?.reasons ?? []).map((r) => (REASONS[r] ? t(REASONS[r]) : genericLine(r, true) ?? r));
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
  const title = upgrade
    ? oldSync ? t("Move to the new sync first") : t("Upgrade {budget}?", { budget: budgetName })
    : t("Change reconciled entries?");
  return (
    <Modal title={title} close={() => answer("later")} wide={!!reconciled}>
      <div className="edit-review">
        {upgrade && (
          <section className="edit-review-upgrade">
            <p>
              {t("This change uses features that need a newer budget format: {features}.", { features: list(reasons) })}
            </p>
            {oldSync ? (
              <>
                <p>
                  {t("{budget} is synced with the old sync. Before it can use the newer format, your sync account needs to move to the new sync. The move is for your whole account: devices too old for the new sync stop syncing until they're updated.", { budget: budgetName })}
                </p>
                <p className="muted">
                  {t("Until then, {budget} stays in its current format and you can keep editing it. To finish, choose Move to the new sync (or Account & sync, then Move to the new sync), then make your change again.", { budget: budgetName })}
                </p>
              </>
            ) : (
              <>
                <p>
                  {t("After the upgrade, {budget} can be edited only with this release of UrBudget or a later one.", { budget: budgetName })}
                </p>
                <p className="edit-review-warning">
                  <strong>{t("Update UrBudget on your other devices to keep syncing this budget. Undoing this change will not undo the format update.")}</strong>
                </p>
                <p className="muted">
                  {t("A backup is made first. If one of your devices can't update yet, choose Later: the budget stays as it is and your change isn't saved, so you can make it again.")}
                </p>
              </>
            )}
          </section>
        )}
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
          {upgrade ? t("Later") : t("Cancel")}
        </button>
        {upgrade && oldSync ? (
          <button className="primary" data-autofocus onClick={() => answer("move")}>
            {t("Move to the new sync…")}
          </button>
        ) : (
          <button className="primary" onClick={() => answer("approve")}>
            {upgrade ? t("Upgrade this budget") : t("Save the change")}
          </button>
        )}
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
