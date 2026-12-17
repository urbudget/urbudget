import type { Budget, Transaction } from "./types";

/**
 * Payee rules are the bank names a payee goes by: each says that a bank payee containing
 * `match` is the payee `payee` (or, with no payee, keeps the bank's name and only sets a
 * category). The rules run in Rust (payee_rules.rs), which also says what running them again
 * would change (`api.payeeRulePreview`); these match bank text the same way, for the bank-name
 * flows to suggest and check a rule before it's made.
 */
export type PayeeRule = NonNullable<Budget["payeeRules"]>[number];

/** Bank text as rules read it: lower case, with punctuation and runs of spaces as one space. */
export const normalizePayee = (text: string) =>
  text
    .toLowerCase()
    .replace(/[^\p{Alphabetic}\p{N}]+/gu, " ")
    .trim();

/** What the bank file said, for a transaction imported from one, else its payee. */
export const bankText = (t: Transaction) => (t.importedPayee?.trim() ? t.importedPayee : t.payee);

type Patterns = { rule: PayeeRule; pattern: string; length: number }[];
const patterns = (rules: PayeeRule[] = []): Patterns =>
  rules.map((rule) => {
    const pattern = normalizePayee(rule.match);
    return { rule, pattern, length: [...pattern].length };
  });
function best(list: Patterns, text: string) {
  const padded = ` ${normalizePayee(text)}`;
  let found: PayeeRule | null = null;
  let length = 0;
  for (const p of list)
    if (p.pattern && p.length > length && padded.includes(` ${p.pattern}`)) {
      found = p.rule;
      length = p.length;
    }
  return found;
}

/**
 * The rule for some bank text: of the rules whose text it contains (ignoring case and
 * punctuation, from the start of a word), the longest. Rules of the same length go in list order.
 */
export const payeeRule = (b: Pick<Budget, "payeeRules">, text: string) => best(patterns(b.payeeRules), text);

/** The category an import gives spending no rule categorized: "Uncategorized", which isn't a real choice. */
export const placeholder = (b: Pick<Budget, "categories">, id: string) =>
  id === "local-uncategorized" ||
  b.categories.some((c) => c.id === id && (c.name === "Uncategorized" || c.name === "Uncategorized Transactions"));

/** Words card processors and banks put before the merchant's name. */
const PREFIXES = new Set([
  "pos",
  "debit",
  "credit",
  "card",
  "purchase",
  "checkcard",
  "visa",
  "ach",
  "recurring",
  "pending",
  "preauth",
  "authorized",
  "sq",
  "tst",
  "sp",
  "pp",
  "paypal",
]);
const digits = (word: string) => (word.match(/\p{N}/gu) ?? []).length;

/**
 * The part of some bank text worth matching on: without the processor's prefix ("SQ *",
 * "PURCHASE AUTHORIZED ON 09/14"), and up to the first store number or date, at most three
 * words. Words in `payee` are kept, so "PAYPAL" stays in a rule for PayPal.
 */
export function suggestMatch(raw: string, payee = "") {
  const keep = new Set(normalizePayee(payee).split(" "));
  const words = normalizePayee(raw).split(" ").filter(Boolean);
  const prefix = (i: number) =>
    !keep.has(words[i]) &&
    (PREFIXES.has(words[i]) || digits(words[i]) >= 2 || (words[i] === "on" && words[i - 1] === "authorized"));
  let i = 0;
  while (i < words.length - 1 && prefix(i)) i++;
  const picked: string[] = [];
  for (const w of words.slice(i)) {
    if (digits(w) >= 2 || picked.length === 3) break;
    picked.push(w);
  }
  return picked.join(" ") || words.join(" ");
}

/**
 * A rule that makes `raw` come out as `payee` from now on, or null if the rules already do:
 * the suggested text, or the bank's whole text when an existing rule would win over that.
 */
export function ruleFor(b: Pick<Budget, "payeeRules">, raw: string, payee: string): PayeeRule | null {
  const name = payee.trim();
  if (!raw.trim() || !name || payeeRule(b, raw)?.payee.trim() === name) return null;
  for (const match of [suggestMatch(raw, name), normalizePayee(raw)]) {
    const rule: PayeeRule = { id: "", match, payee: name, categoryId: null };
    if (match && payeeRule({ payeeRules: [...(b.payeeRules ?? []), rule] }, raw) === rule) return rule;
  }
  return null;
}

/** After a transaction from a bank file is saved under a new payee, the rule that would remember it. */
export function learnFromRename(before: Budget, saved: Transaction) {
  const prev = before.transactions.find((t) => t.id === saved.id);
  const raw = prev?.importedPayee;
  if (!prev || !raw || saved.transferAccountId || prev.payee === saved.payee) return null;
  return ruleFor(before, raw, saved.payee);
}
