import { READY_TO_ASSIGN } from "./ui";
import { evaluateAmount, money } from "./format";
import { FLAGS, flagName } from "./TransactionRow";
import type { Budget } from "./types";
import { subcategoryIndex, subcategoryPath, type SubcategorySelector } from "./categories";
import { msg, t } from "./i18n";
import type { QueryTerm } from "./registerReads";

/**
 * One search filter, shown as a chip in the register's search bar. Chips on the same field
 * widen the search (Payee: A or Payee: B); different fields narrow it. Text chips each have
 * to match somewhere.
 */
export type { SubcategorySelector };
export type Term = QueryTerm;
export type Field = Term["field"];

const STATUS: Record<string, string> = {
  uncleared: msg("Uncleared"),
  cleared: msg("Cleared"),
  reconciled: msg("Reconciled"),
  unreconciled: msg("Not reconciled"),
};
/** A chip's text. Search words (payee:, is:cleared) stay as typed; the chips speak the app's language. */
export function termLabel(term: Term, b?: Pick<Budget, "flagNames">) {
  switch (term.field) {
    case "text":
      return `“${term.value}”`;
    case "payee":
      // One payee as stored ("Payee is"), or any whose name has these words.
      return term.exact ? t("Payee: {value}", { value: term.value }) : t("Payee contains: {value}", { value: term.value });
    case "memo":
      return t("Memo: {value}", { value: term.value });
    case "category":
      if (term.subcategory)
        return t("Category: {value}", {
          value: subcategoryPath(term.value, term.subcategory.mode === "none" ? t("No subcategory") : term.detail ?? term.subcategory.id),
        });
      return t("Category: {value}", { value: term.id === READY_TO_ASSIGN ? t("Unassigned") : term.value });
    case "account":
      return t("Account: {value}", { value: term.value });
    case "amount": {
      // The sign isn't isolated, so Arabic mirrors it with the sentence. > and < leave the
      // amount out; ≥ and ≤ include it. A split amount reads one line of a receipt.
      const amount = money(term.value);
      if (term.scope === "split")
        return term.op === "="
          ? t("Split amount = {amount}", { amount })
          : term.op === ">"
            ? t("Split amount > {amount}", { amount })
            : term.op === "<"
              ? t("Split amount < {amount}", { amount })
              : term.op === ">="
                ? t("Split amount ≥ {amount}", { amount })
                : t("Split amount ≤ {amount}", { amount });
      return term.op === "="
        ? t("Amount = {amount}", { amount })
        : term.op === ">"
          ? t("Amount > {amount}", { amount })
          : term.op === "<"
            ? t("Amount < {amount}", { amount })
            : term.op === ">="
              ? t("Amount ≥ {amount}", { amount })
              : t("Amount ≤ {amount}", { amount });
    }
    case "kind":
      return term.value === "split"
        ? t("Split transactions")
        : term.value === "transfer"
          ? t("Transfers")
          : term.value === "inflow"
            ? t("Money in")
            : t("Money out");
    case "flag":
      return term.value === "any"
        ? t("Flagged")
        : term.value === "none"
          ? t("No flag")
          : t("{name} flag", { name: flagName(term.value, b) });
    case "status":
      return t(STATUS[term.value]);
    case "approval":
      return t("Needs approval");
    case "categorization":
      return t("Needs a category");
  }
}
export const sameTerm = (a: Term, b: Term) => JSON.stringify(a) === JSON.stringify(b);

/**
 * "Amount" input: "25", ">100", "<= 50", "=12.5". `>` and `<` leave the amount itself out;
 * `>=`, `<=`, `≥` and `≤` include it (a view saved before this release keeps its own bounds).
 */
export function parseAmountTerm(text: string): Term | null {
  const m = text.trim().match(/^(=|>=?|<=?|≥|≤)?\s*([\d.,+\-*/() ]+)$/);
  if (!m || !/\d/.test(m[2])) return null;
  try {
    const value = Math.abs(evaluateAmount(m[2]));
    const sign = m[1] ?? "=";
    const op = sign === "≥" || sign === ">=" ? ">=" : sign === "≤" || sign === "<=" ? "<=" : sign === ">" ? ">" : sign === "<" ? "<" : "=";
    return { field: "amount", op, value };
  } catch {
    return null;
  }
}

export type Suggestion = { term?: Term; prefix?: string; label: string; hint?: string };
const PREFIXES: [string, Field, string][] = [
  ["payee:", "payee", msg("Payee")],
  ["category:", "category", msg("Category")],
  ["account:", "account", msg("Account")],
  ["memo:", "memo", msg("Memo")],
  ["amount:", "amount", msg("Amount")],
  ["is:", "status", msg("Status, flag, approval or category")],
];
const ALIASES: Record<string, string> = { cat: "category", acct: "account", amt: "amount", flag: "is", status: "is" };
/** What "is:" offers. A named flag answers to its name and its color. */
const states = (b?: Pick<Budget, "flagNames">): { words: string; term: Term }[] => [
  { words: "uncleared", term: { field: "status", value: "uncleared" } },
  { words: "cleared", term: { field: "status", value: "cleared" } },
  { words: "reconciled", term: { field: "status", value: "reconciled" } },
  { words: "not reconciled unreconciled", term: { field: "status", value: "unreconciled" } },
  { words: "needs approval unapproved approve", term: { field: "approval", value: "needed" } },
  { words: "needs a category uncategorized", term: { field: "categorization", value: "needed" } },
  { words: "flagged any flag", term: { field: "flag", value: "any" } },
  { words: "no flag unflagged", term: { field: "flag", value: "none" } },
  { words: "split transactions splits", term: { field: "kind", value: "split" } },
  { words: "transfers", term: { field: "kind", value: "transfer" } },
  { words: "money in inflow", term: { field: "kind", value: "inflow" } },
  { words: "money out outflow", term: { field: "kind", value: "outflow" } },
  ...FLAGS.map(([value, color]) => {
    const name = flagName(value, b);
    const words = name === color ? `${color} flag` : `${name} ${color} flag`;
    return { words: words.toLowerCase(), term: { field: "flag", value } as Term };
  }),
];

/** What to offer for the text typed into the search bar. */
export function suggest(
  input: string,
  b: Pick<Budget, "categories" | "accounts" | "flagNames"> & Partial<Pick<Budget, "subcategories">>,
  payees: string[],
): Suggestion[] {
  const raw = input.trim();
  if (!raw) return PREFIXES.map(([prefix, , label]) => ({ prefix, label: `${t(label)}…`, hint: prefix }));
  const fielded = raw.match(/^([a-z]+):\s*(.*)$/i);
  const field = fielded ? (ALIASES[fielded[1].toLowerCase()] ?? fielded[1].toLowerCase()) : null;
  const q = (fielded ? fielded[2] : raw).toLowerCase();
  const has = (s: string) => s.toLowerCase().includes(q);
  const out: Suggestion[] = [];
  const add = (term: Term) => out.push({ term, label: termLabel(term, b) });
  // "> 100", "<=50", "=25": clearly an amount, so offer only that.
  if (!field && /^(=|>|<|≥|≤)/.test(raw)) {
    const amount = parseAmountTerm(raw);
    if (amount) add(amount);
    return out;
  }
  if (!field) add({ field: "text", value: raw });
  if (!field || field === "payee") {
    payees.filter(has).slice(0, field ? 12 : 5).forEach((p) => add({ field: "payee", value: p, exact: true }));
    if (field && q) add({ field: "payee", value: fielded![2] });
  }
  if (!field || field === "category") {
    if ("unassigned".includes(q) || t("Unassigned").toLowerCase().includes(q))
      add({ field: "category", value: "Unassigned", id: READY_TO_ASSIGN });
    // "is:" offers it too; here only when asked for by field, so it isn't listed twice.
    if (field && q && ("needs a category".startsWith(q) || "uncategorized".startsWith(q)))
      add({ field: "categorization", value: "needed" });
    b.categories
      .filter((c) => has(c.name))
      .slice(0, field ? 12 : 4)
      .forEach((c) => add({ field: "category", value: c.name, id: c.id }));
    // A child by its name or its path, offered with its category ("Food › Coffee").
    if (q) {
      const names = new Map(b.categories.map((c) => [c.id, c.name]));
      const index = subcategoryIndex({ categories: b.categories, accounts: b.accounts, subcategories: b.subcategories });
      index.list
        .filter((s) => index.get(s.id) === s && names.has(s.categoryId) && (has(s.name) || has(`${names.get(s.categoryId)} ${s.name}`)))
        .slice(0, field ? 12 : 4)
        .forEach((s) => add({ field: "category", value: names.get(s.categoryId)!, id: s.categoryId, subcategory: { mode: "id", id: s.id }, detail: s.name }));
    }
  }
  if (!field || field === "account")
    b.accounts
      .filter((a) => has(a.name))
      .slice(0, field ? 12 : 3)
      .forEach((a) => add({ field: "account", value: a.name, id: a.id }));
  if (q && (!field || field === "memo")) add({ field: "memo", value: fielded ? fielded[2] : raw });
  if (!field || field === "amount") {
    const amount = parseAmountTerm(fielded ? fielded[2] : raw);
    if (amount) {
      add(amount);
      if (amount.field === "amount" && amount.op === "=") {
        add({ ...amount, op: ">=" });
        add({ ...amount, op: "<=" });
        // The same amount on one line of a split.
        add({ ...amount, scope: "split" });
      }
    }
  }
  if (!field || field === "is")
    // Match the start of a word ("red" is a flag, not the end of "uncleared").
    states(b).filter((s) => !q || s.words.startsWith(q) || s.words.split(" ").some((w) => w.startsWith(q))).forEach((s) =>
      add(s.term),
    );
  return out;
}
