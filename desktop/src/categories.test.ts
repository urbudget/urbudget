import { describe, expect, it } from "vitest";
import fixture from "../../shared/fixtures/subcategories.json";
import expected from "../../shared/fixtures/subcategories-expected.json";
import { subcategoryIndex, subcategoryNameKey, type SubcategoryResolution } from "./categories";
import { apply, diff } from "./patch";
import type { Budget, Subcategory } from "./types";

// The same examples the Rust engine, iOS and Android read (subcategories.rs, Request 35).
const lines = fixture.lines.budget as unknown as Budget;

const described = (r: SubcategoryResolution, path: (s: Subcategory) => [string, string]) =>
  r.kind === "plain"
    ? { resolution: "plain" }
    : r.kind === "valid"
      ? { resolution: "valid", subcategoryId: r.subcategory.id, archived: !!r.subcategory.archived, path: path(r.subcategory) }
      : { resolution: "unavailable", reason: r.reason };

describe("subcategories", () => {
  it("compare names as the engine does", () => {
    expect(fixture.names.map(subcategoryNameKey)).toEqual(expected.nameKeys);
  });

  it("read stored choices as the shared fixture expects", () => {
    const index = subcategoryIndex(lines);
    for (const want of expected.lines.resolutions) {
      const t = lines.transactions.find((x) => x.id === want.transaction)!;
      const line = t.splits[want.line];
      expect(index.eligible(t, line), want.transaction).toBe(want.eligible);
      const { transaction: _t, line: _l, eligible: _e, ...rest } = want;
      expect(described(index.resolve(t, line), index.path), want.transaction).toEqual(rest);
    }
    for (const want of expected.lines.categories) {
      expect(index.canHaveChildren(want.categoryId), want.categoryId).toBe(want.canHaveChildren);
      expect(
        index.children(want.categoryId).map((s) => ({
          id: s.id, name: s.name, archived: !!s.archived, ordinal: index.ordinal(s), path: index.path(s),
        })),
      ).toEqual(want.children);
    }
    for (const want of expected.lines.defaults) {
      const list = (want.list === "payees" ? lines.payees : lines.payeeRules) ?? [];
      const record = list.find((r) => r.id === want.id)!;
      const { list: _list, id: _id, ...rest } = want;
      const got = described(index.resolveDefault(record), index.path);
      const { archived: _a, path: _p, ...summary } = got as Record<string, unknown>;
      expect(summary).toEqual(rest);
    }
    expect(index.named("dining", " SNACKS")?.id).toBe("sc-snacks-a");
    // Indexed once per revision.
    expect(subcategoryIndex(lines)).toBe(index);
  });

  it("read a budget without any as before", () => {
    const legacy = { ...lines, subcategories: undefined, transactions: [], payees: [], payeeRules: [] } as Budget;
    const index = subcategoryIndex(legacy);
    expect(index.list).toEqual([]);
    expect(index.children("food")).toEqual([]);
    expect(index.resolve({ accountId: "cash", transferAccountId: null }, { categoryId: "food" })).toEqual({ kind: "plain" });
  });

  it("travel through patches with every unknown field kept", () => {
    const before = lines;
    const after: Budget = {
      ...before,
      subcategories: [...(before.subcategories ?? []), { id: "sc-new", categoryId: "food", name: "New" }],
      transactions: before.transactions.map((t) =>
        t.id === "r-plain" ? { ...t, splits: [{ ...t.splits[0], subcategoryId: "sc-groceries" }] } : t,
      ),
    };
    const patch = diff(before, after)!;
    expect(Object.keys(patch.extras?.set ?? {})).toEqual(["subcategories"]);
    const applied = apply(before, JSON.parse(JSON.stringify(patch)));
    expect(JSON.parse(JSON.stringify(applied))).toEqual(JSON.parse(JSON.stringify(after)));
    expect(JSON.stringify(applied)).toContain("futureDefinitionField");
    expect(JSON.stringify(applied)).toContain("futureLineField");
  });
});
