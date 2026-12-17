import { describe, expect, it, vi } from "vitest";
import { openRegisterHandoff, registerHandoff } from "./registerHandoff";

describe("search's handoff to the register", () => {
  it("focuses a receipt for inspection on the account's side", () => {
    expect(registerHandoff({ kind: "focus", args: { transactionId: "legs", accountId: "savings", lineKeys: ["legs:1"], revision: "r7" } })).toEqual({
      accountId: "savings",
      filter: { inspect: { id: "legs", lines: ["legs:1"], revision: "r7" } },
    });
    expect(registerHandoff({ kind: "focus", args: { transactionId: "mixed" } })).toEqual({
      accountId: "all",
      filter: { inspect: { id: "mixed", lines: [], revision: undefined } },
    });
  });

  it("opens a temporary view of an answer's transactions", () => {
    expect(registerHandoff({ kind: "query", args: { transactionIds: ["small", "mixed"], lineKeys: ["mixed:0"], revision: "r7" } }).filter).toEqual({
      transient: { text: "", chips: [], ids: ["small", "mixed"], lines: ["mixed:0"], revision: "r7" },
    });
  });

  it("never opens the whole register for zero ids", () => {
    // The engine leaves an empty list out of its JSON; an explicit one is the same.
    for (const args of [{}, { transactionIds: [] }, { text: "  " }])
      expect(registerHandoff({ kind: "query", args }).filter.transient?.ids).toEqual([]);
  });

  it("lets ids win over chips, so an answer never widens into a filter query", () => {
    const narrowed = registerHandoff({ kind: "query", args: { transactionIds: ["small"], filters: [{ kind: "outflow" }] } }).filter.transient;
    expect(narrowed?.ids).toEqual(["small"]);
    expect(narrowed?.chips).toEqual([{ kind: "outflow" }]);
    // No contributions, sent explicitly, stay none even with chips.
    expect(registerHandoff({ kind: "query", args: { transactionIds: [], filters: [{ kind: "outflow" }] } }).filter.transient?.ids).toEqual([]);
  });

  it("carries See all's text and chips for the register's own matching", () => {
    const open = vi.fn();
    openRegisterHandoff(
      { kind: "query", args: { text: "Market Maple", filters: [{ kind: "dateRange", from: "2026-11-01", to: "2026-11-30" }, { kind: "split" }] } },
      open,
    );
    expect(open).toHaveBeenCalledWith("all", {
      transient: {
        text: "Market Maple",
        chips: [{ kind: "dateRange", from: "2026-11-01", to: "2026-11-30" }, { kind: "split" }],
        ids: undefined,
        lines: [],
        revision: undefined,
      },
    });
  });
});
