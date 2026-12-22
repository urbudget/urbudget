import type { Budget } from "./types";

// Payee rules are the bank names a payee goes by: each says that a bank payee containing `match`
// is the payee `payee` (or, with no payee, keeps the bank's name and only sets a category). The
// rules run in Rust (payee_rules.rs), which also says what running them again would change
// (`api.payeeRulePreview`) and which rule text a bank name could be remembered by
// (`payeeRuleSuggestion`, payees.ts).

const WORD = /[\p{Alphabetic}\p{N}]/u;

/**
 * Bank text as rules read it: lower case, with punctuation and runs of spaces as one space. As
 * workflows.rs `normalize_payee` reads it, one character at a time, so "İ" keeps its dot ("i̇")
 * and a final "Σ" reads "σ", not "ς".
 */
export const normalizePayee = (text: string) => {
  let out = "";
  for (const c of text) {
    if (WORD.test(c)) out += c.toLowerCase();
    else if (out && !out.endsWith(" ")) out += " ";
  }
  return out.endsWith(" ") ? out.slice(0, -1) : out;
};

/** The category an import gives spending no rule categorized: "Uncategorized", which isn't a real choice. */
export const placeholder = (b: Pick<Budget, "categories">, id: string) =>
  id === "local-uncategorized" ||
  b.categories.some((c) => c.id === id && (c.name === "Uncategorized" || c.name === "Uncategorized Transactions"));
