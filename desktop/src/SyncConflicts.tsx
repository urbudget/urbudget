// Settings › Account & sync: the changes two devices made differently, record by record, for
// the person to choose between. Everything else was already combined by sync (sync_merge.rs).
import { useState } from "react";
import type { BudgetSync, SyncConflict } from "./cloud";
import { errorText, formatDate, money, monthName } from "./format";
import { Modal } from "./forms";
import { BusySpinner, useToast } from "./ui";
import { amountsHidden, MASK } from "./privacy";
import { RevealButton, useMasked, useReveal } from "./ui/privacy";
import { list, msg, msgc, t, tn } from "./i18n";
import { subcategoryPath } from "./categories";

export type Side = "local" | "cloud";

const KINDS: Record<SyncConflict["kind"], string> = {
  account: msg("Account"),
  category: msg("Category"),
  transaction: msg("Transaction"),
  assignment: msg("Assigned"),
  schedule: msg("Scheduled"),
  payee: msg("Payee"),
  payeeRule: msg("Bank name"),
  monthNote: msg("Month note"),
  loan: msg("Loan"),
  budget: msg("Budget"),
  setting: msg("Setting"),
  subcategory: msg("Subcategory"),
};
const FIELDS: Record<string, string> = {
  budgetVersion: msg("Whole budget version"),
  accounts: msg("Accounts"),
  categories: msg("Categories"),
  transactions: msg("Transactions"),
  reason: msg("Reason"),
  name: msg("Name"),
  group: msg("Group"),
  target: msg("Target"),
  goal: msg("Target"),
  forecastTreatment: msg("Forecast treatment"),
  note: msg("Note"),
  hidden: msg("Hidden"),
  memo: msg("Memo"),
  payee: msg("Payee"),
  date: msg("Date"),
  accountId: msg("Account"),
  amount: msg("Amount"),
  status: msg("Cleared"),
  flag: msg("Flag"),
  approved: msg("Approved"),
  importedPayee: msg("Bank's payee name"),
  openingBalance: msg("Starting balance"),
  archived: msgc("account state", "Closed"),
  kind: msg("Type"),
  accountType: msg("Account type"),
  onBudget: msg("On budget"),
  netWorth: msg("In net worth"),
  creditLimit: msg("Credit limit"),
  nextDate: msg("Next date"),
  anchorDate: msg("First date"),
  frequency: msg("Repeats"),
  paused: msg("Paused"),
  transaction: msg("Transaction"),
  match: msg("Matches"),
  categoryId: msg("Category"),
  paymentAccountId: msg("Card"),
  currency: msg("Currency"),
  numberFormat: msg("Number format"),
  dateFormat: msg("Date format"),
  categoryOrder: msg("Category order"),
  groupOrder: msg("Group order"),
  subcategoryId: msg("Subcategory"),
  funding: msg("Loans paid from this category"),
  coverage: msg("Scheduled loan payment"),
  payoffPlan: msg("Payoff plan"),
  confirmReconciledChanges: msg("Ask before reconciled entries change"),
};
const MONEY = new Set(["target", "openingBalance", "creditLimit", "monthlyPayment", "monthlyFees"]);
const DATES = new Set(["date", "nextDate", "anchorDate"]);
// An account's "Open" and "Closed" are states here, which Arabic words apart from the "Open"
// command, so their keys have a context.
const BOOLEANS: Record<string, [string, string]> = {
  approved: [msg("Approved"), msg("Not approved")],
  hidden: [msg("Hidden"), msg("Shown")],
  archived: [msgc("account state", "Closed"), msgc("account state", "Open")],
  paused: [msg("Paused"), msg("Active")],
  onBudget: [msg("On budget"), msg("Off budget")],
  netWorth: [msg("Counted"), msg("Not counted")],
};
const WORDS: Record<string, string> = {
  uncleared: msg("Uncleared"),
  cleared: msg("Cleared"),
  reconciled: msg("Reconciled"),
  cash: msg("Cash"),
  credit: msg("Credit card"),
  tracking: msg("Tracking"),
};

const fieldLabel = (field: string) =>
  FIELDS[field] ? t(FIELDS[field]) : field.replace(/([a-z])([A-Z])/g, "$1 $2").replace(/^./, (c) => c.toUpperCase());

type Money = {
  amount?: number | null;
  /** A loan payment's date and what it pays, which go with its money (sync_merge.rs). */
  date?: string;
  loans?: { loan: string; dueDate: string | null; amount: number | null; charge: unknown }[];
  lines?: { category: CategoryName | null; transfer: string | null; amount: number }[];
  transfer?: string | null;
  payee?: string;
  account?: string;
  status?: string;
  transferStatus?: string;
};
/** A category as the engine names it (sync_merge.rs): its name, or with a subcategory both names. */
type CategoryName = string | { type: "categoryPath"; category: string; subcategory: string };
/** That name as shown: a path through the shared isolating helper. Null for any other value. */
export function categoryName(v: unknown): string | null {
  if (typeof v === "string") return v;
  const path = v as { type?: string; category?: string; subcategory?: string } | null;
  return path?.type === "categoryPath" ? subcategoryPath(path.category ?? "", path.subcategory ?? "") : null;
}
/** An amount of the budget the conflict is in, which may not be the one open: `currency` is
 *  that budget's, and the open budget's stands in when the report doesn't say. */
const amountIn = (value: number, currency?: string, exact = false) => money(value, currency ? { currency, exact } : { exact });
/** A number the conflict doesn't name as money (it may be): the mask while amounts are hidden here. */
const rawNumber = (value: unknown, exact: boolean) => (exact || !amountsHidden() ? String(value) : MASK);

/** A transaction's money: the amount, then where it went. */
function moneyLine(m: Money, currency?: string, exact = false) {
  const where = (l: { category: CategoryName | null; transfer: string | null }) =>
    l.transfer ? t("Transfer: {account}", { account: l.transfer }) : (categoryName(l.category) ?? t("Ready to Assign"));
  const lines = m.lines ?? [];
  const to = m.transfer
    ? t("Transfer: {account}", { account: m.transfer })
    : lines.length > 1
      ? list(lines.map((l) => `${where(l)} ${amountIn(l.amount, currency, exact)}`))
      : lines[0]
        ? where(lines[0])
        : "";
  const loans = (m.loans ?? []).map((l) =>
    [l.loan, l.dueDate ? `${t("Due date")}: ${formatDate(l.dueDate)}` : "", typeof l.amount === "number" ? amountIn(l.amount, currency, exact) : ""]
      .filter(Boolean)
      .join(" · "),
  );
  return [m.date ? formatDate(m.date) : "", m.account, typeof m.amount === "number" ? amountIn(m.amount, currency, exact) : "", to,
    m.status ? t(WORDS[m.status] ?? m.status) : "",
    m.transferStatus ? t("Transfer status: {status}", {status:t(WORDS[m.transferStatus] ?? m.transferStatus)}) : "",
  ].filter(Boolean).join(" · ") + loans.map((l) => "\n" + l).join("");
}

/** A loan's decision as one side has it: which loans a category pays, which entries pay one
 *  scheduled payment, or a payoff plan's agreement. Null for any other value. */
function loanValue(v: unknown, currency?: string, exact = false): string | null {
  const typed = v as { type?: string } | null;
  if (typed?.type === "loanFunding") {
    const f = v as { categories: { name: string; loans: string[] }[] };
    return f.categories
      .map((c) => (c.loans.length ? `${c.name}: ${list(c.loans)}` : t("{category}: no loans", { category: c.name })))
      .join("\n");
  }
  if (typed?.type === "loanCoverage") {
    const c = v as { entries: { payee: string; date: string; account: string; amount: number }[] };
    return c.entries.map((e) => [e.payee, formatDate(e.date), e.account, amountIn(e.amount, currency, exact)].filter(Boolean).join(" · ")).join("\n");
  }
  if (typed?.type === "loanPlan") {
    const p = v as { hasPlan: boolean; category?: string | null; monthlyPayment?: number | null; acceptedMonthly?: number | null; fundFromCategory?: boolean };
    if (!p.hasPlan) return t("No payoff plan");
    const monthly = p.acceptedMonthly ?? p.monthlyPayment;
    return [typeof monthly === "number" ? t("{amount} a month", { amount: amountIn(monthly, currency, exact) }) : "",
      p.fundFromCategory && p.category ? t("Paid from {category}", { category: p.category }) : ""].filter(Boolean).join(" · ") || t("Payoff plan");
  }
  return null;
}

/**
 * One side's version, as the person reads it. `currency` is the conflicted budget's. While
 * amounts are hidden its figures are the mask, unless `exact` (the review's eye was chosen).
 */
export function shownValue(c: SyncConflict, v: unknown, currency?: string, exact = false): string {
  if (v && typeof v === "object" && (v as {type?: string}).type === "monthPlan") {
    const plan = v as {currency?: string; total: number; baseTotal: number; readyToAssignChange: number; moveCount: number; categories: {name: string; base: number; amount: number; delta: number}[]};
    const amount = (value: number) => amountIn(value, plan.currency ?? currency, exact);
    return [
      t("Month total: {before} → {after}", {before: amount(plan.baseTotal), after: amount(plan.total)}),
      t("Ready to Assign change: {amount}", {amount: amount(plan.readyToAssignChange)}),
      t("Moves: {count}", {count: plan.moveCount}),
      ...plan.categories.map(row => row.name + ": " + amount(row.base) + " → " + amount(row.amount) + " (" + t("Change: {amount}", {amount: amount(row.delta)}) + ")"),
    ].join("\n");
  }
  if (!c.field) {
    const changed = (v as { changed?: string[] } | null)?.changed ?? [];
    return v == null ? t("Deleted") : changed.length ? t("Edited: {fields}", { fields: list(changed.map(fieldLabel)) }) : t("Edited");
  }
  if (v == null) return c.field === "flag" ? t("No flag") : t("None");
  if ((v as { type?: string }).type === "categoryPath") return categoryName(v)!;
  const loan = loanValue(v, currency, exact);
  if (loan != null) return loan;
  if (c.kind === "transaction" && c.field === "amount") return moneyLine(v as Money, currency, exact);
  if (c.kind === "schedule" && c.field === "transaction") {
    const m = v as Money;
    return [m.payee, moneyLine(m, currency, exact)].filter(Boolean).join(" · ");
  }
  if (typeof v === "number") return MONEY.has(c.field) || c.kind === "assignment" ? amountIn(v, currency, exact) : rawNumber(v, exact);
  if (typeof v === "boolean") {
    const named = BOOLEANS[c.field]?.[v ? 0 : 1];
    return named ? t(named) : v ? t("Yes") : t("No");
  }
  if (typeof v === "string") {
    if (DATES.has(c.field) && /^\d{4}-\d{2}-\d{2}$/.test(v)) return formatDate(v);
    // A flag's colour, as the register names it.
    if (c.field === "flag") return t(v.charAt(0).toUpperCase() + v.slice(1));
    return WORDS[v] && ["status", "kind"].includes(c.field) ? t(WORDS[v]) : v === "" ? t("(empty)") : v;
  }
  if (Array.isArray(v))
    return v.every((x) => typeof x === "string") ? list(v as string[]) : tn(v.length, "{count} items", "{count} items");
  const flat = Object.entries(v as Record<string, unknown>).filter(([, x]) => x === null || typeof x !== "object");
  return flat.length ? flat.map(([k, x]) => `${fieldLabel(k)}: ${MONEY.has(k) || k === "amount" ? amountIn(Number(x), currency, exact) : typeof x === "number" ? rawNumber(x, exact) : String(x)}`).join(" · ") : t("Edited");
}

/** The record's name; a setting by what it's called, a month note by its month. */
function recordName(c: SyncConflict) {
  if (c.kind === "setting") return fieldLabel(c.label);
  if (c.kind === "monthNote" && /^\d{4}-\d{2}/.test(c.label)) return monthName(c.label.slice(0, 7));
  return c.label || t("(no name)");
}

/** What else tells the record apart. */
export function aboutText(c: SyncConflict, currency?: string, exact = false): string {
  if (c.about.wholeBudget === true) return t("This choice replaces all budget changes with the selected version.");
  const a = c.about as { date?: string | null; account?: string; amount?: number | null; month?: string; group?: string; match?: string };
  switch (c.kind) {
    case "transaction":
    case "schedule":
      return [a.date ? (c.kind === "schedule" ? t("Next {date}", { date: formatDate(a.date) }) : formatDate(a.date)) : "", a.account, typeof a.amount === "number" ? amountIn(a.amount, currency, exact) : ""]
        .filter(Boolean)
        .join(" · ");
    case "assignment":
      return a.month ? monthName(a.month) : "";
    case "category":
      return a.group ?? "";
    case "payeeRule":
      return a.match ? t("Matches “{text}”", { text: a.match }) : "";
    default:
      return "";
  }
}

export function SyncConflicts({
  budget,
  close,
  resolve,
}: {
  budget: BudgetSync;
  close: () => void;
  /** Merges again with these answers. */
  resolve: (choices: Record<string, Side>) => Promise<void>;
}) {
  const toast = useToast();
  const conflicts = budget.conflicts ?? [];
  const [choices, setChoices] = useState<Record<string, Side>>({});
  const [busy, setBusy] = useState(false);
  const here = t("This computer");
  const there = budget.device ?? t("The cloud copy");
  const shown = conflicts.slice(0, 100);
  const all = (side: Side) => setChoices(Object.fromEntries(conflicts.map((c) => [c.key, side])));
  const answered = conflicts.every((c) => choices[c.key]);
  // Hide amounts (F16): choosing between versions is a review of money; its eye shows this
  // dialog's figures until it closes or the window is left.
  const masked = useMasked();
  const review = useReveal();
  const exact = !masked || review.revealed;
  return (
    <Modal title={t("Changed in two places: {budget}", { budget: budget.name })} close={close} wide>
      <p className="sync-conflicts-lead">
        {budget.device != null
          ? t("Everything else from {device} and this computer was combined.", { device: budget.device })
          : t("Everything else from your other device and this computer was combined.")}{" "}
        {tn(
          conflicts.length,
          "This was changed differently on both: choose which to keep.",
          "These {count} were changed differently on both: choose which to keep.",
        )}
      </p>
      {masked && (
        <div className="masked-block">
          <span className="masked-block-text">{t("Amounts are hidden. Show them to compare the versions.")}</span>
          <RevealButton revealed={review.revealed} onToggle={review.toggle} label={t("Show amounts")} />
        </div>
      )}
      {conflicts.length > 1 && (
        <div className="sync-conflicts-all">
          <span className="muted">{t("Keep all:")}</span>
          <button className="secondary" onClick={() => all("local")}>
            {t("{device}'s", { device: here })}
          </button>
          <button className="secondary" onClick={() => all("cloud")}>
            {t("{device}'s", { device: there })}
          </button>
        </div>
      )}
      <ul className="sync-conflicts">
        {shown.map((c) => {
          const about = aboutText(c, budget.currency, exact);
          return (
            <li key={c.key} className="sync-conflict">
              <div className="sync-conflict-record">
                <strong>
                  {KINDS[c.kind] ? t(KINDS[c.kind]) : t("Record")}: {recordName(c)}
                </strong>
                {about && <small className="muted">{about}</small>}
              </div>
              <div className="sync-conflict-field">{c.field ? fieldLabel(c.field) : t("Deleted on one, edited on the other")}</div>
              <div className="sync-conflict-options" role="radiogroup" aria-label={`${t(KINDS[c.kind])} ${recordName(c)}: ${c.field ? fieldLabel(c.field) : t("keep or delete")}`}>
                {(["local", "cloud"] as const).map((side) => (
                  <label key={side} className={`sync-conflict-option${choices[c.key] === side ? " chosen" : ""}`}>
                    <input type="radio" name={c.key} checked={choices[c.key] === side} onChange={() => setChoices({ ...choices, [c.key]: side })} />
                    <span className="sync-conflict-side">{side === "local" ? here : there}</span>
                    <span className="sync-conflict-value">{shownValue(c, side === "local" ? c.local : c.remote, budget.currency, exact)}</span>
                  </label>
                ))}
              </div>
            </li>
          );
        })}
      </ul>
      {conflicts.length > shown.length && (
        <p className="muted">
          {tn(
            conflicts.length - shown.length,
            "And {count} more. Keep all chooses for those too.",
            "And {count} more. Keep all chooses for those too.",
          )}
        </p>
      )}
      <div className="modal-actions">
        <button className="secondary" onClick={close} disabled={busy}>
          {t("Cancel")}
        </button>
        <button
          className="primary"
          disabled={busy || !answered}
          onClick={async () => {
            setBusy(true);
            try {
              await resolve(choices);
              close();
            } catch (e) {
              toast({ message: errorText(e), tone: "error" });
              setBusy(false);
            }
          }}
        >
          <BusySpinner busy={busy} /> {t("Keep these and sync")}
        </button>
      </div>
    </Modal>
  );
}
