// How search's rows read on the desktop (Request 57; contract.md section 3): answers worded from
// their sentence ids in this window's catalog, figures formatted and masked here (the engine sends
// numbers, never prose), and the labels of groups, scopes, related links and states. Every amount
// goes through `useMoney` (or `Amount`), so Hide amounts masks it before the first paint, in visible
// and accessible text alike, and a reveal around it shows it.
import type { ReactNode } from "react";
import { formatDate, monthName } from "../format";
import { list, msg, t, tn } from "../i18n";
import { MaskText, useMasked, useMoney } from "../ui/privacy";
import type { Answer, AttentionKind, Figure, GroupKind, Period, Related, Scope, SearchHit, SubjectRef } from "./contract";

/** The names the window knows, for ids in a page (the engine sends ids, the client names them). */
export type Names = {
  category(id: string): string | undefined;
  /** A child of a category by its id, "Groceries › Fruit" (the engine sends the resolved child). */
  subcategory?(categoryId: string, id: string): string | undefined;
  account(id: string): string | undefined;
  /** A destination's breadcrumb, in the language shown (routes.ts). */
  crumb?(key: string): string | undefined;
};

export const SCOPE_LABELS: Record<Scope, string> = {
  all: msg("All"),
  transactions: msg("Transactions"),
  budget: msg("Budget"),
  goTo: msg("Go to"),
  learn: msg("Learn"),
};
export const GROUP_LABELS: Record<GroupKind, string> = {
  payees: msg("Payees"),
  transactions: msg("Transactions"),
  savedViews: msg("Saved views"),
  categories: msg("Categories"),
  accounts: msg("Accounts"),
  bills: msg("Bills"),
  loans: msg("Loans"),
  holdings: msg("Holdings"),
  attention: msg("Needs attention"),
  goTo: msg("Go to"),
  learn: msg("Learn"),
};
const RELATED_LABELS: Record<string, string> = {
  spendingThisMonth: msg("Spending this month"),
  howItAddsUp: msg("How it adds up"),
  activity: msg("Activity"),
  target: msg("Target"),
  definition: msg("What the word means"),
  lesson: msg("Lesson"),
  payeeHistory: msg("Payee history"),
  payeeRules: msg("Payee rules"),
  cardPayment: msg("Card payment"),
  scenario: msg("Try a one-off payment"),
  recordPayment: msg("Record a loan payment"),
  setUpPlan: msg("Set up a payoff plan"),
  schedule: msg("Scheduled transaction"),
  occurrence: msg("Scheduled date"),
  register: msg("Open the register"),
  reimbursedBy: msg("Reimbursed by"),
  reimburses: msg("Reimburses"),
  explainCategory: msg("How it adds up"),
  // The same words as the places they open (routes.ts), so nothing new to translate.
  available: msg("Available"),
  moves: msg("Movement history"),
  payCard: msg("Pay a card"),
  shortBills: msg("Bills to fund"),
  snooze: msg("Snooze a target"),
  forecastTreatment: msg("Forecast treatment"),
};
const ATTENTION_LABELS: Record<AttentionKind, string> = {
  overspent: msg("Overspent"),
  underfunded: msg("Underfunded"),
  overdueBills: msg("Overdue bills"),
  needsCategory: msg("Needs a category"),
  unapproved: msg("Unapproved"),
  flagged: msg("Flagged"),
  loanRepairs: msg("Loans to review"),
  fundingReview: msg("Funding to review"),
  incompleteForecast: msg("Forecast gaps"),
  syncReview: msg("Sync to review"),
  importReview: msg("Imports to review"),
  savedViewRepair: msg("Saved views to repair"),
  bankMessages: msg("Bank messages to review"),
};
const KIND_LABELS: Partial<Record<SearchHit["kind"], string>> = {
  payee: msg("Payee"),
  savedView: msg("Saved view"),
  category: msg("Category"),
  subcategory: msg("Subcategory"),
  group: msg("Group"),
  account: msg("Account"),
  schedule: msg("Scheduled"),
  loan: msg("Loan"),
  holding: msg("Holding"),
  lesson: msg("Lesson"),
  term: msg("Word"),
  tour: msg("Tour"),
  formTour: msg("Tour"),
  task: msg("Practice task"),
};

// An attention answer's links are its groups, named as its sentence names them.
export const relatedLabel = (r: Related) =>
  r.title ?? t(RELATED_LABELS[r.role] ?? ATTENTION_LABELS[r.role as AttentionKind] ?? msg("Open"));
export const kindLabel = (hit: SearchHit) => (KIND_LABELS[hit.kind] ? t(KIND_LABELS[hit.kind]!) : "");

/** A period's two endpoints, as the person reads them: "1 Dec 2026 to 31 Dec 2026". */
export function periodText(p: Period) {
  return t("{from} to {to}", { from: formatDate(p.from), to: formatDate(p.to) });
}
const monthOfPeriod = (p?: Period) => (p ? monthName(p.from.slice(0, 7)) : "");

function subjectName(s: SubjectRef | undefined, names: Names, fallback: string) {
  if (!s) return fallback;
  switch (s.kind) {
    case "category":
      return names.category(s.categoryId) ?? fallback;
    case "subcategory":
      return names.subcategory?.(s.categoryId, s.subcategoryId) ?? names.category(s.categoryId) ?? fallback;
    case "account":
    case "loan":
      return names.account(s.accountId) ?? fallback;
    case "holding":
      return s.symbol;
    case "payee":
      return s.payee;
    case "group":
      return s.group;
    default:
      return fallback;
  }
}

/** One answer's sentence, its figures masked while amounts are hidden here. */
export function AnswerSentence({ hit, names }: { hit: SearchHit; names: Names }) {
  const money = useMoney();
  const masked = useMasked();
  const answer = hit.answer;
  if (!answer) return null;
  const fig = (role: string) => answer.figures.find((f) => f.role === role);
  // The mask as seen ("•••") and as read ("Amount hidden"); the figure under a reveal.
  const amount = (f?: Figure): ReactNode => (f?.amount === undefined ? "" : masked ? <MaskText /> : money(f.amount));
  const name = subjectName(answer.subject, names, hit.title);
  const sentence = (): ReactNode => {
    switch (answer.summary) {
      case "spentAcross": {
        const count = fig("count")?.count ?? answer.transactions?.length ?? 0;
        return tn(count, "{amount} spent across {count} transaction", "{amount} spent across {count} transactions", { amount: amount(fig("spent")) });
      }
      case "availableIn":
        return t("{amount} available in {month}", { amount: amount(fig("available")), month: monthOfPeriod(answer.period) });
      case "availableInParent":
        return t("{amount} available in {name}", { amount: amount(fig("available")), name });
      case "balanceOf":
        return t("{name}: {amount}", { name, amount: amount(fig("balance")) });
      case "payeeChoice": {
        // `today` is what it gets now and why; each `saved` is a category its receipts were saved in.
        const now = fig("today");
        const detail = now?.detail ?? answer.figures.find((f) => f.detail)?.detail;
        const today = now?.subject ? subjectName(now.subject, names, "") : "";
        const receipts = [...new Set(answer.figures.filter((f) => f.role === "saved" && f.subject).map((f) => subjectName(f.subject, names, "")))].filter(Boolean);
        // Said only when it adds something: receipts in more than the one category it gets today.
        const saved = receipts.some((n) => n !== today) ? receipts : [];
        const first =
          detail === "savedDefault"
            ? t("Today {payee} gets {category} (its saved default).", { payee: name, category: today })
            : detail === "history"
              ? t("Today {payee} gets {category} (from its receipts).", { payee: name, category: today })
              : t("{payee} has no category yet.", { payee: name });
        return saved.length > 0 ? `${first} ${t("Its receipts were saved in {categories}.", { categories: list(saved) })}` : first;
      }
      case "refunds": {
        // The engine counts credits by transaction; a split credit has a `refund` row per line.
        const count = fig("count")?.count ?? answer.figures.filter((f) => f.role === "refund").length;
        return tn(count, "{count} refund in {period}", "{count} refunds in {period}", { period: answer.period ? periodText(answer.period) : "" });
      }
      case "billsDue": {
        // The engine counts the bills on its `total` figure (contract.md section 3).
        const count = fig("total")?.count ?? fig("count")?.count ?? 0;
        return tn(count, "{count} bill due, {total} in all", "{count} bills due, {total} in all", { total: amount(fig("total")) });
      }
      case "shortBills": {
        const count = fig("count")?.count ?? 0;
        return tn(count, "{count} bill is short", "{count} bills are short");
      }
      case "noShortBills":
        // Only from a complete source (the engine's rule); a partial one never reads as all clear.
        return answer.partial ? t("Some bills couldn't be checked.") : t("No short bills in this period.");
      // The due date is on the engine's `due` figure.
      case "linkedEntry": {
        const due = (fig("due") ?? fig("date"))?.date;
        return t("{date}: linked entry", { date: due ? formatDate(due) : "" });
      }
      case "noLinkedEntry": {
        const due = (fig("due") ?? fig("date"))?.date;
        return t("No linked entry found for {date}", { date: due ? formatDate(due) : "" });
      }
      case "loanPayoff": {
        const f = answer.figures.find((x) => x.date);
        const count = answer.figures.find((x) => x.count !== undefined)?.count ?? 0;
        return tn(count, "Paid off in {month}, {count} payment left", "Paid off in {month}, {count} payments left", {
          month: f?.date ? monthName(f.date.slice(0, 7)) : "",
        });
      }
      case "planlessLoan":
        return t("No payoff plan: the monthly requirement isn't known.");
      case "loanOwed":
        // The totals over every loan come first; `required` and the rest are each loan's own.
        return t("{required} due this month, {arrears} overdue, {extra} optional extra", {
          required: amount(fig("totalRequired") ?? fig("required")),
          arrears: amount(fig("totalArrears") ?? fig("arrears")),
          extra: amount(fig("totalExtra") ?? fig("extra")),
        });
      case "holdingValue": {
        const value = fig("value");
        return t("{name}: {amount} on {date}", { name, amount: amount(value), date: value?.date ? formatDate(value.date) : "" });
      }
      case "attention":
        return answer.figures
          .map((f) => {
            const label = t(ATTENTION_LABELS[f.role as AttentionKind] ?? msg("Needs attention"));
            const part = f.count === undefined ? label : t("{label}: {count}", { label, count: f.count });
            return f.detail && f.detail !== "complete" ? `${part} ${t("(incomplete)")}` : part;
          })
          .join(" · ");
      default:
        return hit.title;
    }
  };
  return (
    <span className="search-answer-sentence">
      {sentence()}
      {answer.partial && answer.summary !== "noShortBills" && <span className="search-partial"> {t("(some figures may be missing)")}</span>}
    </span>
  );
}

/** A choices row's prompt: who it asks about. */
export function choicesPrompt(hit: SearchHit) {
  return hit.title || t("Choose one");
}

export function answerPeriod(answer: Answer) {
  return answer.period ? periodText(answer.period) : "";
}
