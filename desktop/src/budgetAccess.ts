import { createContext, useContext } from "react";
import type { BudgetListing, LibrarySnapshot } from "./bridge";

export function budgetAccess(library?: LibrarySnapshot, id?: string) {
  const row = library?.entries.find((b) => b.id === id);
  // A known private file has no grant. A stale open ID or closed file is not private.
  const unavailable = !!library && !!id && (!row || !!row.closed || library.activeId !== id);
  const readOnly = unavailable || !!row?.access && !row.access.canWrite;
  return { library, readOnly, canManage: !unavailable && (!row?.access || row.access.canManage),
    access: row?.access, hasSavedWork: !!library?.hasSavedWork };
}
export const BudgetAccess = createContext(budgetAccess());
export const useBudgetAccess = () => useContext(BudgetAccess);
export function groupedBudgets(rows: BudgetListing[]) {
  const order = ["attention", "mine", "guest", "trash"];
  return [...rows].sort((a, b) => order.indexOf(a.group ?? "mine") - order.indexOf(b.group ?? "mine"));
}
