import { describe, expect, it } from "vitest";
import fixture from "../../shared/fixtures/search-register.json";
import needsFixture from "../../shared/fixtures/needs-category.json";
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

  // S02, as search::checks::s02_an_account_named_on_all_accounts_reads_the_legs_where_they_arrive
  // has it (engine 850ccf0a): on All accounts, a query naming an account reads a receipt on that
  // account's side too. Not in the shared fixture yet: the phones' stand-ins haven't followed.
  it("S02: an account named on All accounts reads the legs where they arrive", () => {
    const listed = (account: string, query: RegisterQuery) => {
      const m = matchRegister(budget, query, account, fixture.today);
      return { hits: m.hits.map((h) => ({ id: h.id, lines: h.lines })), receivingRows: m.receivingRows };
    };
    const text = (t: string) => listed("", { text: t, terms: [] });
    const leg = (n: number) => ({ hits: [{ id: "legs", lines: [`legs:${n}`] }], receivingRows: 0 });
    const none = { hits: [], receivingRows: 0 };
    expect(text("account:Savings Reserve")).toEqual(leg(1));
    expect(text("account:Savings Vault")).toEqual(leg(0));
    expect(text("acct:sav reserve"), "a part of the name, any case").toEqual(leg(1));
    const chip = (t: string) => listed("", { text: t, terms: [{ field: "account", value: "Savings", id: "savings" }] });
    expect(chip("Reserve")).toEqual(leg(1));
    expect(chip("Vault")).toEqual(leg(0));
    // A leg's flag and clearing are its own there too: red is the uncleared 30, blue the cleared 20.
    expect(text("account:Savings is:red")).toEqual(leg(1));
    expect(text("account:Savings is:blue is:uncleared")).toEqual(none);
    // Unchanged: the account alone (the receipt, on its own side), a word alone, another account.
    expect(text("account:Savings")).toEqual({ hits: [{ id: "legs", lines: ["legs:0", "legs:1"] }], receivingRows: 0 });
    expect(text("Reserve")).toEqual(none);
    expect(text("account:Checking Reserve")).toEqual(none);
    // The Savings register itself, as before.
    expect(listed("savings", { text: "Reserve", terms: [] })).toEqual({ hits: [{ id: "legs", lines: ["legs:1"] }], receivingRows: 1 });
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
    expect(prepared.ids).toEqual(["other", "small", "mixed", "credit", "legs", "dinner", "hotel", "payback"]);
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

describe("a Needs-a-category count's list is exactly the engine's set", () => {
  // shared/fixtures/needs-category.json is the engine's own answer (attention.rs). The count opens
  // the register on the chip, dated through the day, entered only (Register's needsCategoryOn);
  // the plain chip also finds what's dated later and schedules.
  for (const c of needsFixture.cases)
    it(c.name, () => {
      const b = c.budget as unknown as Budget;
      const m = matchRegister(b, { text: "", terms: [{ field: "categorization", value: "needed" }], dates: { preset: "custom", to: needsFixture.asOfDate } }, "", needsFixture.asOfDate);
      const byId = (list: { id: string; lines: string[] }[]) => Object.fromEntries(list.map((h) => [h.id, [...h.lines].sort()]));
      expect(byId(m.hits)).toEqual(byId(c.read.transactions.map((t) => ({ id: t.transactionId, lines: t.lines.map((l) => l.lineKey) }))));
    });

  it("the plain chip finds spending dated later, and schedules", () => {
    const tomorrow = needsFixture.cases.find((c) => c.name === "An expense missing a category dated tomorrow")!;
    const b = structuredClone(tomorrow.budget) as unknown as Budget;
    const chip = { text: "", terms: [{ field: "categorization" as const, value: "needed" as const }] };
    expect(matchRegister(b, chip, "", needsFixture.asOfDate).hits.map((h) => h.id)).toEqual(b.transactions.map((t) => t.id));
    const template = { ...b.transactions[0], id: "template" };
    b.schedules = [{ id: "monthly", nextDate: "2026-12-20", anchorDate: "2026-12-20", frequency: "monthly", paused: false, transaction: template } as unknown as NonNullable<Budget["schedules"]>[number]];
    expect(matchRegister(b, chip, "", needsFixture.asOfDate).schedules.map((h) => h.id)).toEqual(["monthly"]);
  });
});
