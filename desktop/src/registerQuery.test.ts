import { describe, expect, it } from "vitest";
import fixture from "../../shared/fixtures/search-register.json";
import { fold, matchRegister, registerStandIn } from "./registerQuery.fixture";
import { members, type RegisterQuery } from "./registerReads";
import type { Budget } from "./types";

const budget = fixture.budget as unknown as Budget;

describe("the register matcher's stand-in gives Rust's answers", () => {
  // Every case Rust checks (search::matcher::tests::the_shared_register_cases).
  for (const c of fixture.cases)
    it(c.name, () => {
      const m = matchRegister(budget, c.query as RegisterQuery, c.account, fixture.today);
      expect({
        count: m.count,
        receivingRows: m.receivingRows,
        hits: m.hits.map((h) => ({ id: h.id, lines: h.lines })),
        schedules: m.schedules.map((h) => ({ id: h.id, lines: h.lines })),
      }).toEqual(c.expect);
    });

  it("folds as search::normalize does", () => {
    expect(fold("Café Crème")).toBe("cafe creme");
    expect(fold("بَقَّالَة")).toBe(fold("بقالة"));
    expect(fold("ألوان")).toBe("الوان");
    expect(fold("Straße")).toBe("strasse");
    expect(fold("İstanbul")).toBe("istanbul");
    expect(fold("Łódź")).toBe("lodz");
    expect(fold("Ｆｕｌｌ")).toBe("full");
    expect(fold("が")).not.toBe(fold("か"));
  });

  it("answers as the engine's reads do", async () => {
    const reads = registerStandIn();
    const prepared = await reads.prepare(budget);
    expect(prepared.ids).toEqual(["other", "small", "mixed", "credit", "legs"]);
    const apples = await reads.query(prepared.handle, { text: "apples", terms: [] }, "", fixture.today);
    // As search::register::tests::prepare_query_and_release has it.
    expect(apples.members).toBe("BA==");
    expect(apples.lines).toEqual({ "2": [0] });
    expect(members(apples.members)).toEqual([2]);
    const reserve = await reads.query(prepared.handle, { text: "Reserve", terms: [] }, "savings", fixture.today);
    expect([reserve.count, reserve.receivingRows, reserve.lines]).toEqual([1, 1, { "4": [1] }]);
    reads.release(prepared.handle);
    await expect(reads.query(prepared.handle, { text: "", terms: [] }, "", fixture.today)).rejects.toThrow("REGISTER_NO_INDEX");
  });

  it("reads a bitset", () => {
    expect(members(btoa(String.fromCharCode(0b101, 0, 0b10000000)))).toEqual([0, 2, 23]);
    expect(members("")).toEqual([]);
  });
});
