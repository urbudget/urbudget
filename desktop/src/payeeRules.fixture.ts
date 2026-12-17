import { bankText, payeeRule } from "./bankNames";
import type { Budget, Transaction } from "./types";

/**
 * For tests only: what the engine's `reapplyPayeeRules` (payee_rules.rs) does to the transactions
 * the payee tests build, standing in for `api.payeeRulePreview` and `api.action`. The app counts
 * and applies through the engine; this covers renaming by the best rule and filling an empty
 * category on spending, nothing more.
 */
export function ruleChange(b: Budget, t: Transaction, only?: Set<string>) {
  if (t.transferAccountId) return null;
  const rule = payeeRule(b, bankText(t));
  if (!rule || (only && !only.has(rule.id))) return null;
  const payee = rule.payee.trim() || t.payee;
  const [split, ...rest] = t.splits;
  const before = split?.categoryId ?? null;
  const fill = split && !rest.length && before === null && t.amount < 0 && !split.unassigned ? rule.categoryId : null;
  const categoryId = fill ?? before;
  return payee !== t.payee || categoryId !== before ? { payee, categoryId } : null;
}

/** How many transactions the stand-in changes. */
export const ruleCount = (b: Budget, only?: Set<string>) => b.transactions.filter((t) => ruleChange(b, t, only)).length;
