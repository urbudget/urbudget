import { describe, expect, it } from "vitest";
import fixture from "../../shared/fixtures/search-register.json";
import { members, type RegisterQuery } from "./registerReads";
import { matchRegister, registerStandIn } from "./testEngine";
import type { Budget } from "./types";

const budget = fixture.budget as unknown as Budget;

// The matcher's own cases are the engine's tests (search::matcher, search::checks, attention); these
// check that the register's reads carry a query to it and its answer back.
describe("the register's reads in tests are the engine's", () => {
  for (const c of fixture.cases)
    it(c.name, () => {
      const m = matchRegister(budget, c.query as RegisterQuery, c.account, fixture.today);
      expect({ count: m.count, receivingRows: m.receivingRows, hits: m.hits.map((h) => h.id), schedules: m.schedules.map((h) => h.id) }).toEqual({
        count: c.expect.count,
        receivingRows: c.expect.receivingRows,
        hits: c.expect.hits.map((h) => h.id),
        schedules: c.expect.schedules.map((h) => h.id),
      });
    });

  it("prepares, queries and releases", async () => {
    const reads = registerStandIn();
    const prepared = await reads.prepare(budget);
    expect(prepared.ids).toEqual(["other", "small", "mixed", "credit", "legs", "dinner", "hotel", "payback"]);
    expect(await reads.prepare(budget), "once while it's open").toBe(prepared);
    const apples = await reads.query(prepared.handle, { text: "apples", terms: [] }, "", fixture.today);
    // As search::register::tests::prepare_query_and_release has it.
    expect(apples.members).toBe("BA==");
    expect(apples.lines).toEqual({ "2": [0] });
    expect(members(apples.members)).toEqual([2]);
    const reserve = await reads.query(prepared.handle, { text: "Reserve", terms: [] }, "savings", fixture.today);
    expect([reserve.count, reserve.receivingRows, reserve.lines]).toEqual([1, 1, { "4": [1] }]);
    reads.release(prepared.handle);
    await expect(reads.query(prepared.handle, { text: "", terms: [] }, "", fixture.today)).rejects.toMatchObject({ code: "REGISTER_NO_INDEX" });
    expect(reads.prepared).toBe(1);
  });

  it("reads a bitset", () => {
    expect(members(btoa(String.fromCharCode(0b101, 0, 0b10000000)))).toEqual([0, 2, 23]);
    expect(members("")).toEqual([]);
  });
});
