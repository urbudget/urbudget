import { produce } from "immer";
import { describe, expect, it } from "vitest";
import cases from "../../shared/fixtures/patch-cases.json";
import { apply, diff, type Patch } from "./patch";
import type { Budget, Transaction } from "./types";

const tx = (id: string, amount = -100): Transaction => ({
  id,
  date: "2026-10-01",
  accountId: "cash",
  payee: "Shop",
  memo: "",
  amount,
  status: "uncleared",
  splits: [{ categoryId: "food", amount }],
  transferAccountId: null,
  transferStatus: null,
});
const base: Budget = {
  schemaVersion: 2,
  name: "Home",
  currency: "SAR",
  accounts: [{ id: "cash", name: "Cash", kind: "cash", openingBalance: 0, archived: false }],
  categories: [
    { id: "food", name: "Food", group: "Living", target: 0 },
    { id: "rent", name: "Rent", group: "Bills", target: 0 },
  ],
  transactions: Array.from({ length: 30 }, (_, i) => tx(`t${i}`)),
  assignments: [{ month: "2026-10", categoryId: "food", amount: 100 }],
  ynabMonths: [{ month: "2026-10-01", note: "" }],
  moneyMoves: [],
};
const roundtrip = (before: Budget, after: Budget) => {
  const patch = diff(before, after);
  const applied = apply(before, JSON.parse(JSON.stringify(patch ?? {})));
  expect(JSON.parse(JSON.stringify(applied))).toEqual(JSON.parse(JSON.stringify(after)));
  return patch;
};

describe("budget patches", () => {
  it("are empty for the same budget", () => {
    expect(diff(base, base)).toBeNull();
    expect(diff(base, produce(base, () => {}))).toBeNull();
  });
  it("carry only the records an edit touched", () => {
    const after = produce(base, (d) => {
      d.transactions[3].memo = "Edited";
      d.transactions = d.transactions.filter((t) => t.id !== "t9");
      d.transactions.push(tx("new"));
      d.name = "Renamed";
    });
    const patch = roundtrip(base, after)!;
    expect(patch.transactions!.upsert.map((t) => t.id)).toEqual(["t3", "new"]);
    expect(patch.transactions!.delete).toEqual(["t9"]);
    expect(patch.transactions!.order).toBeUndefined();
    expect(patch.accounts).toBeUndefined();
    expect(patch.name).toBe("Renamed");
  });
  it("send the full order when records move", () => {
    const after = produce(base, (d) => {
      d.categories.reverse();
    });
    expect(roundtrip(base, after)!.categories!.order).toEqual(["rent", "food"]);
  });
  it("round-trip assignments and extras", () => {
    const after = produce(base, (d) => {
      d.assignments[0].amount = 250;
      d.assignments.push({ month: "2026-11", categoryId: "rent", amount: 5 });
      d.ynabMonths![0].note = "Hi";
      delete d.moneyMoves;
    });
    const patch = roundtrip(base, after)!;
    expect(patch.assignments!.upsert).toHaveLength(2);
    expect(patch.extras!.delete).toEqual(["moneyMoves"]);
    const removed = produce(after, (d) => {
      d.assignments = d.assignments.filter((a) => a.month !== "2026-11");
    });
    expect(roundtrip(after, removed)!.assignments!.delete).toEqual([
      { month: "2026-11", categoryId: "rent" },
    ]);
  });
  it("replaces an assignment even when only extension fields change", () => {
    const prior = { ...base.assignments[0], futureField: { value: 1 } };
    const updated = { ...base.assignments[0], addedField: ["new"] };
    const before = { ...base, assignments: [prior] };
    const after = { ...base, assignments: [updated] };
    expect(roundtrip(before, after)?.assignments?.upsert).toEqual([updated]);
    expect(roundtrip(after, before)?.assignments?.upsert).toEqual([prior]);
  });
  it("keeps existing positions on updates and appends in the same edit", () => {
    const after = produce(base, (d) => {
      d.transactions[14].memo = "revised";
      d.transactions.push(tx("a"), tx("b"));
    });
    expect(roundtrip(base, after)?.transactions?.upsert.map(row => row.id)).toEqual(["t14", "a", "b"]);
    const moved = produce(after, d => { d.transactions.unshift(tx("first")); });
    expect(roundtrip(after, moved)?.transactions?.order?.[0]).toBe("first");
  });
  it("uses the last write and the first insertion position for repeated upserts", () => {
    const transactions = { delete: ["t1"], upsert: [tx("t1"), tx("b"), tx("t1", -999), tx("t0", -500)] };
    const next = apply(base, { transactions });
    expect(next.transactions.slice(-2)).toEqual([tx("t1", -999), tx("b")]);
    expect(next.transactions[0].amount).toBe(-500);
    expect(next.transactions[1]).toBe(base.transactions[2]);
    expect(base.transactions[0].amount).toBe(-100);
  });
  it("reuse untouched records when applied", () => {
    const patch = diff(base, produce(base, (d) => void (d.transactions[0].memo = "x")))!;
    const applied = apply(base, patch);
    expect(applied.transactions[1]).toBe(base.transactions[1]);
    expect(applied.accounts).toBe(base.accounts);
  });
  it("never lower the schema", () => {
    const adopted = { ...base, schemaVersion: 3 };
    expect(diff(base, adopted)?.schemaVersion).toBe(3);
    // Undoing a change that adopted it keeps the newer schema.
    expect(diff(adopted, { ...base, name: "Renamed" })).toEqual({ name: "Renamed" });
    expect(apply(adopted, { schemaVersion: 2, name: "Renamed" }).schemaVersion).toBe(3);
  });
  it("match the cases every client shares", () => {
    const shared = cases as unknown as {
      name: string;
      before: Budget;
      patch: Patch;
      after: Budget;
    }[];
    for (const { name, before, patch, after } of shared) {
      expect(apply(before, patch), name).toEqual(after);
    }
  });
});
