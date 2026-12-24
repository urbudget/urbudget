// The income expected each month, changed from the Budget calendar (IncomeEditor.tsx), and a
// category's recent months against its target (Recent.tsx).
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { configureFormat } from "../format";
import { setAmountsHidden } from "../privacy";
import type { Budget } from "../types";
import { IncomeEditor, incomeActions, incomeChangesWith, incomeIn } from "./IncomeEditor";
import { Recent, usualTarget } from "./Recent";

const budget = (extra: Partial<Budget> = {}) => ({ categories: [], accounts: [], transactions: [], assignments: [], ...extra }) as unknown as Budget;

beforeEach(() => configureFormat({ currency: "USD" }));
afterEach(() => {
  cleanup();
  document.body.replaceChildren();
  setAmountsHidden(false);
});

describe("income by month", () => {
  // 3,000 a month; nothing in March; 3,500 from May.
  const b = budget({ expectedIncome: 300000, expectedIncomeChanges: [{ from: "2027-05", amount: 350000 }, { from: "2027-03", amount: 0 }, { from: "2027-04", amount: 300000 }] });

  it("expects the latest change from that month or before, else the budget's figure", () => {
    expect(["2027-02", "2027-03", "2027-04", "2027-05", "2028-01"].map((m) => incomeIn(b, m))).toEqual([300000, 0, 300000, 350000, 350000]);
    expect(incomeIn(budget(), "2027-01")).toBeNull();
  });

  it("takes a change for one month away with the change that puts it back, and no other", () => {
    expect(incomeChangesWith(b, "2027-03")).toEqual(["2027-03", "2027-04"]);
    expect(incomeChangesWith(b, "2027-05")).toEqual(["2027-05"]);
    expect(incomeChangesWith(b, "2027-06")).toEqual([]);
  });

  it("changes one month by putting back what the month after expected, unless a change starts then", () => {
    expect(incomeActions(b, "2027-01", "2026-12", 400000, true)).toEqual([
      { type: "setExpectedIncome", from: "2027-01", amount: 400000 },
      { type: "setExpectedIncome", from: "2027-02", amount: 300000 },
    ]);
    expect(incomeActions(b, "2027-02", "2026-12", 400000, true)).toEqual([{ type: "setExpectedIncome", from: "2027-02", amount: 400000 }]);
    expect(incomeActions(b, "2027-01", "2026-12", 400000, false)).toEqual([{ type: "setExpectedIncome", from: "2027-01", amount: 400000 }]);
    // The current month's is the budget's own figure.
    expect(incomeActions(b, "2026-12", "2026-12", 320000, true)).toEqual([{ type: "setExpectedIncome", amount: 320000 }]);
  });

  it("saves a later month's income for that month only, or removes its change with the one that puts it back", async () => {
    const anchor = document.body.appendChild(document.createElement("button"));
    const onSave = vi.fn(async () => {});
    const onClose = vi.fn();
    const { unmount } = render(<IncomeEditor budget={b} month="2027-01" current="2026-12" anchor={anchor} onSave={onSave} onClose={onClose} />);
    expect(screen.getByRole("radio", { name: "Only Jan 2027" }).getAttribute("aria-checked")).toBe("true");
    fireEvent.change(screen.getByRole("textbox", { name: "Income expected in January 2027" }), { target: { value: "4000" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledWith([
      { type: "setExpectedIncome", from: "2027-01", amount: 400000 },
      { type: "setExpectedIncome", from: "2027-02", amount: 300000 },
    ]));
    expect(onClose).toHaveBeenCalled();
    unmount();
    const { unmount: close } = render(<IncomeEditor budget={b} month="2027-05" current="2026-12" anchor={anchor} onSave={onSave} onClose={onClose} />);
    expect(screen.getByRole("radio", { name: "From May 2027 on" }).getAttribute("aria-checked")).toBe("true");
    close();
    // A change for one month opens as one, and its Remove takes the change that puts it back too.
    render(<IncomeEditor budget={b} month="2027-03" current="2026-12" anchor={anchor} onSave={onSave} onClose={onClose} />);
    expect(screen.getByRole("radio", { name: "Only Mar 2027" }).getAttribute("aria-checked")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: "Remove this month's change" }));
    await waitFor(() => expect(onSave).toHaveBeenLastCalledWith([
      { type: "setExpectedIncome", from: "2027-03", amount: null },
      { type: "setExpectedIncome", from: "2027-04", amount: null },
    ]));
  });

  it("says what the engine refused and stays open", async () => {
    const anchor = document.body.appendChild(document.createElement("button"));
    const onClose = vi.fn();
    render(<IncomeEditor budget={b} month="2026-12" current="2026-12" anchor={anchor} onSave={async () => { throw new Error("Invalid expected income."); }} onClose={onClose} />);
    fireEvent.change(screen.getByRole("textbox", { name: "Expected income" }), { target: { value: "10" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect((await screen.findByRole("alert")).textContent).toBe("Invalid expected income.");
    expect(onClose).not.toHaveBeenCalled();
  });
});

describe("recent months", () => {
  const usual = {
    categoryId: "food",
    months: [
      { month: "2026-09", target: 20000, spent: 18000 },
      { month: "2026-10", target: 20000, spent: 25000 },
      { month: "2026-11", target: 20000, spent: 24050 },
    ],
    amount: 22350,
    overRunning: 2,
  };

  it("says what it usually spends, how long it's run over, and offers to raise the target to it", () => {
    const onRaise = vi.fn();
    const { container } = render(<Recent usual={usual} target={20000} onRaise={onRaise} />);
    expect(screen.getByText("$223.50")).toBeTruthy();
    expect(screen.getByRole("status").textContent).toBe("Over its target 2 months running");
    expect(container.querySelectorAll("li.over").length).toBe(2);
    fireEvent.click(screen.getByRole("button", { name: "Raise the target to $224.00" }));
    expect(onRaise).toHaveBeenCalledWith(22400);
    expect(usualTarget(22301)).toBe(22400);
  });

  it("offers no raise when the target already asks as much, and says last month when it's one", () => {
    render(<Recent usual={{ ...usual, overRunning: 1 }} target={22400} onRaise={() => {}} />);
    expect(screen.queryByRole("button")).toBeNull();
    expect(screen.getByRole("status").textContent).toBe("Over its target last month");
  });

  it("hides its figures and bars with amounts hidden, keeping which months ran over", () => {
    setAmountsHidden(true);
    const { container } = render(<Recent usual={usual} target={20000} />);
    expect(container.textContent).not.toContain("223.50");
    expect(container.querySelectorAll(".plan-recent-bar").length).toBe(0);
    expect(container.querySelectorAll("li.over").length).toBe(2);
  });
});

it("removes the same income entry from either end, even when changes alternate", () => {
  const b = budget({ expectedIncome: 500000, expectedIncomeChanges: [
    { from: "2027-08", amount: 600000 }, { from: "2027-06", amount: 600000 }, { from: "2027-07", amount: 500000 },
  ] });
  expect(incomeChangesWith(b, "2027-07")).toEqual(["2027-06", "2027-07"]);
  expect(incomeChangesWith(b, "2027-08")).toEqual(["2027-08"]);
});
