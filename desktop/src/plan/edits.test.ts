// The planner's drafts leave what the engine's own plan edits leave (crates/urbudget-core/src/plan/
// edits.rs, which the phones use): shared/fixtures/plan-edits.json, written by the engine.
import { expect, it } from "vitest";
import fixture from "../../../shared/fixtures/plan-edits.json";
import type { Category } from "../types";
import { changeEntries, changesWith, drafted, raise, setTarget, snoozeEntries, type Draft } from "./model";

type Edit = { type: string; from: string; through?: string | null; amount?: number; extra?: number; savesFor?: number; on?: boolean };

const draftsOf = (c: Category, e: Edit): Draft[] => {
  if (e.type === "remove") return changesWith(c, fixture.current, e.from).map((remove) => ({ categoryId: c.id, remove }));
  if (e.type === "snooze") return [{ categoryId: c.id, snooze: { from: e.from, through: e.through!, on: e.on! } }];
  if (e.type === "target") return setTarget(c, e.from, e.through ?? null, e.amount!, fixture.current);
  const drafts = raise(c, e.from, e.through ?? null, e.extra!);
  // As CategoryPlan's `bought`: the first says what they save for.
  return e.savesFor === undefined ? drafts : drafts.map((d, i) => (i === 0 && "set" in d ? { ...d, set: { ...d.set, purchase: { amount: e.savesFor!, month: e.through! } } } : d));
};

it.each(fixture.cases.map((c) => [c.name, c] as const))("%s", (_, c) => {
  const saved = { id: "food", name: "Food", group: "Everyday", target: c.target, goal: c.goal ?? undefined, targetChanges: c.changes, targetSnoozes: "snoozes" in c ? c.snoozes : undefined } as unknown as Category;
  const drafts = (c.edits as Edit[]).reduce<Draft[]>((made, e) => [...made, ...draftsOf(drafted(saved, made), e)], []);
  const after = drafted(saved, drafts);
  const purchases = new Map(drafts.flatMap((d) => ("set" in d && d.set.purchase ? [[d.set.from, d.set.purchase] as const] : [])));
  expect((after.targetChanges ?? []).map((x) => ({ from: x.from, target: x.target, ...(purchases.has(x.from) ? { purchase: purchases.get(x.from) } : {}) }))).toEqual(c.result.changes);
  expect(changeEntries(after, fixture.current).map((e) => ({ from: e.from, through: e.through, froms: e.froms, amount: e.change.target }))).toEqual(c.result.entries);
  expect(snoozeEntries(after, saved, fixture.current)).toEqual("snoozes" in c.result ? c.result.snoozes : []);
});

it("pairs a return to the original target despite embedded start and amount metadata", () => {
  const c = { id: "c", name: "Category", group: "Bills", target: 100, goal: { goal_type: "MF", goal_target: 100 }, targetChanges: [
    { from: "2027-06", target: 200 }, { from: "2027-07", target: 100, goal: { goal_type: "MF", goal_creation_month: "2027-07-01" } },
  ] } as Category;
  expect(changesWith(c, "2027-05", "2027-07")).toEqual(["2027-06", "2027-07"]);
});
