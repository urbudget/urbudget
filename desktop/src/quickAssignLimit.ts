import { useState } from "react";
import type { Summary } from "./types";

/** One Quick assign option's effect (quick_assign.rs `OptionEffect`): what it adds to the month's
 * Assigned in all, how many categories it changes, its increases and its decreases. */
export type AutoAssignEffect = { net: number; count: number; assigns: number; returns: number };
/** One Quick assign option in figures (quick_assign.rs `AutoAssignPreview`). */
export type AutoAssignPreview = AutoAssignEffect & {
  month: string;
  mode: string;
  asOfMonth: string;
  asOfDate?: string;
  limitToAvailable: boolean;
  /** Each category whose Assigned it changes, in the budget's order: `id`, `before` and `after` are the action's `expectedChanges`. */
  changes: { id: string; before: number; after: number; availableBefore: number; availableAfter: number }[];
  /** Unassigned as Budget shows it, before and after (negative after when it over-assigns). */
  unassignedBefore: number;
  unassignedAfter: number;
  /** What a confirmation checks (`expectedFunding`). */
  futureReadyToAssign: number;
  futureShortfalls: Summary["futureShortfalls"];
  capacity: number;
  /** Categories overspent after it (Available below zero), hidden ones too. */
  overspentAfter: number;
};
/** Selected Underfunded in figures (quick_assign.rs `UnderfundedPreview`). */
export type UnderfundedPreview = {
  month: string;
  asOfMonth: string;
  limitToAvailable: boolean;
  changes: { id: string; before: number; after: number }[];
  /** What it adds to the categories' Assigned. */
  assigned: number;
  neededBefore: number;
  /** What the selected categories still need afterwards. */
  remainingNeed: number;
  unassignedBefore: number;
  unassignedAfter: number;
  /** What can be assigned safely: Unassigned less what later months' assignments still need. */
  capacity: number;
  /** What of Unassigned stays for later months' assignments. */
  protected: number;
};

/**
 * Selected Underfunded's "Only use available money", remembered per budget on this computer, and
 * only when the person asks to (F08). Without it a selection takes its full shortfall, as before.
 * It never applies to Quick assign for the whole budget, which is always limited.
 */
const key = (budgetId: string) => `lb:quickAssign:onlyAvailable:${budgetId}`;

export function rememberedLimit(budgetId: string): boolean | null {
  try {
    const saved = localStorage.getItem(key(budgetId));
    return saved === "1" ? true : saved === "0" ? false : null;
  } catch {
    return null;
  }
}
export function rememberLimit(budgetId: string, value: boolean | null) {
  try {
    if (value === null) localStorage.removeItem(key(budgetId));
    else localStorage.setItem(key(budgetId), value ? "1" : "0");
  } catch {
    // Not remembered: the next selection starts from the default again.
  }
}

/**
 * The limit for a selection: a choice made for this selection, else the budget's remembered one,
 * else off. The choice lasts until the selection, month or budget changes, or it's applied.
 */
export function useSelectionLimit(budgetId: string, scope: string) {
  const [remembered, setRemembered] = useState(() => ({ budgetId, value: rememberedLimit(budgetId) }));
  const [chosen, setChosen] = useState<{ scope: string; value: boolean } | null>(null);
  let saved = remembered.value;
  if (remembered.budgetId !== budgetId) {
    saved = rememberedLimit(budgetId);
    setRemembered({ budgetId, value: saved });
  }
  const scoped = `${budgetId}\n${scope}`;
  const limit = chosen && chosen.scope === scoped ? chosen.value : (saved ?? false);
  return {
    limit,
    remembered: saved,
    choose: (value: boolean) => setChosen({ scope: scoped, value }),
    /** Keeps `value` for this budget's selections, or forgets the remembered one (null). */
    remember: (value: boolean | null) => {
      rememberLimit(budgetId, value);
      setRemembered({ budgetId, value });
      setChosen(null);
    },
    /** The choice was applied: the next one starts from what's remembered. */
    done: () => setChosen(null),
  };
}
