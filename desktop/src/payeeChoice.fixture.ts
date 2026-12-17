import { leftUnassigned, isStartingBalance } from "./accounting";
import { placeholder } from "./bankNames";
import { BUDGET_CONTEXT, UNASSIGNED, normalizePayee, type Direction, type PayeeChoice, type PayeeChoices } from "./payeeChoice";
import type { Budget, Transaction } from "./types";

/**
 * The engine's `payeeChoices` (crates/urbudget-core/src/payee_choice.rs) as the editors' tests stand
 * it in, so a test can use any budget it makes up. Test-only: the app always asks the engine.
 * payeeChoice.test.ts checks it gives the engine's own answer for shared/fixtures/payee-choices.json.
 */
export function engineChoices(b: Budget): PayeeChoices {
  const ordinary = new Set(b.categories.filter((c) => !c.paymentAccountId && !placeholder(b, c.id)).map((c) => c.id));
  const onBudget = new Set(b.accounts.filter((a) => a.kind !== "tracking" && a.onBudget !== false).map((a) => a.id));
  const postings = new Map<string, { i: number; t: Transaction }[]>();
  b.transactions.forEach((t, i) => {
    if (t.transferAccountId || !t.amount || !onBudget.has(t.accountId) || isStartingBalance(t)) return;
    if (t.splits.length !== 1 || t.splits[0].transferAccountId) return;
    const key = normalizePayee(t.payee);
    if (key) postings.set(key, [...(postings.get(key) ?? []), { i, t }]);
  });
  type Pick = { id: string; income: boolean };
  const pick = (t: Transaction): Pick | null => {
    const only = t.splits[0];
    if (only.categoryId) return ordinary.has(only.categoryId) ? { id: only.categoryId, income: false } : null;
    if (t.amount > 0) return { id: UNASSIGNED, income: true };
    return leftUnassigned(t, only) ? { id: UNASSIGNED, income: false } : null;
  };
  const fits = (p: Pick, d: Direction) => p.id !== UNASSIGNED || d === "inflow" || !p.income;
  const budget: Record<Direction, Record<string, PayeeChoice>> = { outflow: {}, inflow: {} };
  for (const [key, list] of postings) {
    list.sort((a, c) =>
      a.t.date !== c.t.date
        ? a.t.date < c.t.date ? 1 : -1
        : (a.t.createdAt ?? "") !== (c.t.createdAt ?? "")
          ? (a.t.createdAt ?? "") < (c.t.createdAt ?? "") ? 1 : -1
          : c.i - a.i,
    );
    for (const d of ["outflow", "inflow"] as Direction[]) {
      const picks = list.map(({ t }) => pick(t)).filter((p): p is Pick => !!p && fits(p, d));
      if (!picks.length) continue;
      budget[d][key] = { source: "history", categoryId: picks[0].id, settled: picks.slice(0, 10).every((p) => p.id === picks[0].id) };
    }
  }
  const children = ((b as { subcategories?: { id: string; categoryId: string; archived?: boolean }[] }).subcategories ?? []);
  const defaulted = new Set<string>();
  for (const p of (b.payees ?? []) as (NonNullable<Budget["payees"]>[number] & { subcategoryId?: string; deleted?: boolean; transfer_account_id?: string | null })[]) {
    if (!p.name?.trim() || p.deleted || p.transfer_account_id || p.name.startsWith("Transfer : ")) continue;
    const key = normalizePayee(p.name);
    const category = p.categoryId;
    if (!key || !category) continue;
    let directions: Direction[] = ["outflow", "inflow"];
    let child: string | undefined;
    let unavailable = false;
    if (category === UNASSIGNED) directions = ["inflow"];
    else if (ordinary.has(category)) {
      const wanted = p.subcategoryId || undefined;
      const found = children.filter((c) => c.id === wanted);
      child = found.length === 1 && found[0].categoryId === category && !found[0].archived ? wanted : undefined;
      unavailable = !!wanted && !child;
    } else continue;
    for (const d of directions) {
      if (defaulted.has(`${d}|${key}`)) continue;
      defaulted.add(`${d}|${key}`);
      budget[d][key] = {
        source: "default",
        categoryId: category,
        ...(child ? { subcategoryId: child } : {}),
        settled: true,
        ...(unavailable ? { childUnavailable: true } : {}),
      };
    }
  }
  return { version: 1, contexts: { [BUDGET_CONTEXT]: budget } };
}
