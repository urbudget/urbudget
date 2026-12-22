// Category and group edits. Most are the engine's workflow actions (workflows.rs), sent through
// `transform` as steps; moving a group is applied to an immer draft inside `edit(...)`. Groups are
// the `group` string on categories, plus their place in `groupOrder` (which also keeps groups that
// have no categories yet).
import { workflow, type Step } from "./steps";
import { groupNames, orderedCategories } from "./categories";
import type { Budget } from "./types";

/** One of the engine's workflow actions (workflows.rs `apply`). */
export type WorkflowAction = Record<string, unknown>;

/**
 * The engine's `saveCategory`: a category's name, group, note or whether it's hidden, and only
 * what's given changes. A new id with a name and group is a new category, last in its group;
 * one moved to another group goes last there.
 */
export const saveCategory = (id: string, change: { name?: string; group?: string; hidden?: boolean; note?: string }): WorkflowAction =>
  ({ type: "saveCategory", id, ...change });

/** The engine's `organizeCategory`: a category into `group`, before `beforeId`, or last in the group. */
export const organizeCategory = (id: string, group: string, beforeId: string | null): WorkflowAction =>
  ({ type: "organizeCategory", id, group, ...(beforeId ? { beforeId } : {}) });

/** The engine's `renameGroup`: renamed onto an existing group, the two are one. */
export const renameGroup = (from: string, to: string): WorkflowAction => ({ type: "renameGroup", from, to });

const fullGroupOrder = (d: Budget) => (d.groupOrder = groupNames(d, { empty: true }));

/**
 * A category's Assigned for a month, as an edit in place: shown at once (`update`) and saved as the
 * engine's `assignAmount`, which logs the change as a move. Edits made within `SETTLE` (useBudget.ts)
 * of each other are one save; a later correction is a move of its own, as on the phones (workflows.rs).
 */
export const assignAmount = (month: string, categoryId: string, amount: number) => ({
  update: (d: Budget) => {
    const existing = d.assignments.find((a) => a.categoryId === categoryId && a.month === month);
    if (existing) existing.amount = amount;
    else d.assignments.push({ month, categoryId, amount });
  },
  steps: [workflow({ type: "assignAmount", month, categoryId, amount })] as Step[],
});

/** The engine's `addGroup`: an empty group, last. It refuses a blank, taken or reserved name. */
export const addGroup = (name: string): WorkflowAction => ({ type: "addGroup", name });

/** The engine's `deleteGroup`: its categories, hidden ones too, move to `moveTo` first. */
export const deleteGroup = (name: string, moveTo?: string): WorkflowAction => ({ type: "deleteGroup", name, ...(moveTo ? { moveTo } : {}) });

/** Moves a group before `before` (or to the end). */
export function moveGroup(d: Budget, name: string, before: string | null) {
  if (name === before) return;
  const order = fullGroupOrder(d).filter((g) => g !== name);
  const index = before ? order.indexOf(before) : -1;
  order.splice(index < 0 ? order.length : index, 0, name);
  d.groupOrder = order;
}

/**
 * Moving a category one place up or down among visible categories, crossing into the next group:
 * the engine's move (`organizeCategory`), or null at either end.
 */
export function stepCategory(b: Budget, categoryId: string, delta: -1 | 1): WorkflowAction | null {
  const c = b.categories.find((x) => x.id === categoryId);
  if (!c) return null;
  const groups = groupNames(b, { empty: true });
  const visible = (g: string) => orderedCategories(b).filter((x) => x.group === g && !x.hidden && x.id !== categoryId);
  const siblings = orderedCategories(b).filter((x) => x.group === c.group && !x.hidden);
  const index = siblings.findIndex((x) => x.id === categoryId);
  const next = siblings[index + delta];
  if (next) return organizeCategory(categoryId, c.group, delta < 0 ? next.id : (siblings[index + 2]?.id ?? null));
  const neighbour = groups[groups.indexOf(c.group) + delta];
  if (!neighbour) return null;
  // Into the adjacent group: last place when moving up, first place when moving down.
  return organizeCategory(categoryId, neighbour, delta < 0 ? null : (visible(neighbour)[0]?.id ?? null));
}
