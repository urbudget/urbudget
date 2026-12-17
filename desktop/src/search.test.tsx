import { afterEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { parseAmountTerm, suggest, termLabel, type Term } from "./search";
import { matchRegister } from "./registerQuery.fixture";
import type { Budget, Split, Transaction } from "./types";
import { SearchBox } from "./SearchBox";
import { demoBudget } from "./demo";

afterEach(cleanup);

// What chips match is the shared matcher's (registerReads.ts); its stand-in gives Rust's answers.
const tx = (id: string, payee: string, amount: number, over: Partial<Transaction> = {}, split: Partial<Split> = {}): Transaction => ({
  id, date: "2026-10-05", accountId: "checking", payee, memo: "", amount, status: "uncleared", transferAccountId: null, transferStatus: null,
  splits: [{ categoryId: "groceries", amount, ...split }], ...over,
});
const chipBudget = (transactions: Transaction[]): Budget => ({
  ...demoBudget(),
  accounts: [{ id: "checking", name: "Checking", kind: "cash", openingBalance: 0 } as Budget["accounts"][number]],
  transactions,
  schedules: [],
});
const matching = (b: Budget, terms: Term[]) => matchRegister(b, { text: "", terms }, "", "2026-12-17").hits.map((h) => h.id);

it("ORs chips on the same field and ANDs different fields", () => {
  const terms: Term[] = [
    { field: "payee", value: "Market" },
    { field: "payee", value: "Café" },
    { field: "amount", op: ">=", value: 2000 },
  ];
  const b = chipBudget([
    tx("market", "The neighborhood market", -2875),
    tx("cafe", "Little café", -2600),
    tx("small-cafe", "Little café", -1500),
    tx("home", "Home", -500000),
  ]);
  expect(matching(b, terms)).toEqual(["market", "cafe"]);
});

it("matches categories by id, Unassigned, flags, status and approval", () => {
  const b = chipBudget([
    tx("rent", "Landlord", -90000, { status: "cleared", flag: "red" }, { categoryId: "rent" }),
    // Money in with no category is Unassigned's; spending with none needs a category instead.
    tx("pay", "Employer", 250000, { approved: false }, { categoryId: null }),
    tx("loose", "Kiosk", -500, {}, { categoryId: null }),
  ]);
  expect(matching(b, [{ field: "category", id: "rent", value: "Rent" }])).toEqual(["rent"]);
  expect(matching(b, [{ field: "category", id: "__rta", value: "Unassigned" }])).toEqual(["pay"]);
  expect(matching(b, [{ field: "flag", value: "any" }])).toEqual(["rent"]);
  expect(matching(b, [{ field: "flag", value: "none" }])).toEqual(["pay", "loose"]);
  expect(matching(b, [{ field: "status", value: "unreconciled" }])).toEqual(["rent", "pay", "loose"]);
  expect(matching(b, [{ field: "approval", value: "needed" }])).toEqual(["pay"]);
});

it("reads amounts and fielded queries", () => {
  // > and < leave the amount out (new in the search release); >=, <=, ≥ and ≤ include it.
  expect(parseAmountTerm(">100")).toEqual({ field: "amount", op: ">", value: 10000 });
  expect(parseAmountTerm(">=100")).toEqual({ field: "amount", op: ">=", value: 10000 });
  expect(parseAmountTerm("≥100")).toEqual({ field: "amount", op: ">=", value: 10000 });
  expect(parseAmountTerm("< 5")).toEqual({ field: "amount", op: "<", value: 500 });
  expect(parseAmountTerm("<= 12.5")).toEqual({ field: "amount", op: "<=", value: 1250 });
  expect(parseAmountTerm("25")).toEqual({ field: "amount", op: "=", value: 2500 });
  expect(parseAmountTerm("coffee")).toBeNull();
  const b = demoBudget();
  const labels = (q: string) => suggest(q, b, ["The neighborhood market", "Little café"]).map((s) => s.label);
  expect(labels(">50")).toEqual(["Amount > 50.00 SAR"]);
  expect(labels(">=50")).toEqual(["Amount ≥ 50.00 SAR"]);
  // A payee picked from the list is that payee exactly; typed words find any that has them.
  expect(labels("payee:mark")).toEqual(["Payee: The neighborhood market", "Payee contains: mark"]);
  expect(labels("cat:groc")).toEqual(["Category: Groceries"]);
  expect(labels("is:red")).toEqual(["Red flag"]);
  expect(labels("groc")[0]).toBe("“groc”");
  expect(labels("groc")).toContain("Category: Groceries");
  expect(termLabel({ field: "amount", op: "<=", value: 1250 })).toBe("Amount ≤ 12.50 SAR");
});

it("adds chips from suggestions, shows them in the bar, and removes them with Backspace", () => {
  const onTerms = vi.fn();
  function Harness() {
    const [text, setText] = useState("");
    const [terms, setTerms] = useState<Term[]>([]);
    return (
      <SearchBox
        budget={demoBudget()}
        text={text}
        terms={terms}
        onText={setText}
        onTerms={(t) => {
          onTerms(t);
          setTerms(t);
        }}
      />
    );
  }
  render(<Harness />);
  const input = screen.getByRole("combobox", { name: "Search transactions" });
  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: "market" } });
  fireEvent.click(screen.getByRole("option", { name: "Payee: The neighborhood market" }));
  fireEvent.change(input, { target: { value: "<30" } });
  fireEvent.keyDown(input, { key: "Enter" });
  // "<30" leaves 30 itself out now (strict, as everywhere in search).
  const chips = screen.getAllByText(/^(Payee: The neighborhood market|Amount < 30\.00 SAR)$/);
  expect(chips).toHaveLength(2);
  fireEvent.keyDown(input, { key: "Backspace" });
  // Picked from the list: that payee exactly.
  expect(onTerms).toHaveBeenLastCalledWith([{ field: "payee", value: "The neighborhood market", exact: true }]);
  fireEvent.click(screen.getByRole("button", { name: "Remove Payee: The neighborhood market" }));
  expect(onTerms).toHaveBeenLastCalledWith([]);
  fireEvent.change(input, { target: { value: "rent money" } });
  fireEvent.keyDown(input, { key: "Escape" });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(within(input.parentElement!).getByText("“rent money”")).toBeTruthy();
});

it("finds and labels flags by the budget's names, and still by their colors", () => {
  const b = { ...demoBudget(), flagNames: { red: "Reimburse" } };
  const label = (input: string) => suggest(input, b, []).map((s) => s.label);
  expect(label("is:reimb")).toContain("Reimburse flag");
  expect(label("is:red")).toContain("Reimburse flag");
  expect(label("is:blue")).toContain("Blue flag");
  expect(termLabel({ field: "flag", value: "red" }, b)).toBe("Reimburse flag");
  expect(termLabel({ field: "flag", value: "red" })).toBe("Red flag");
});
