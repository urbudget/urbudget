import { afterEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import type { Budget, Transaction } from "./types";

vi.mock("./bridge", () => ({
  api: {
    action: vi.fn(async (b: Budget) => b),
    upsertTransaction: vi.fn(async (b: Budget, t: Transaction) => ({ ...b, transactions: [...b.transactions.filter((x) => x.id !== t.id), t] })),
    previewSchedules: vi.fn(async (b: Budget) => b),
  },
}));
import { api } from "./bridge";
import fixture from "../../shared/fixtures/subcategories.json";
import { Register } from "./Register";
import { ToastProvider } from "./ui";
import { subcategoryPath } from "./categories";

// Request 35 in the register: a line shows its path, and bulk categorizing sends the child.
afterEach(cleanup);
const budget = () => {
  const b = structuredClone(fixture.budget) as unknown as Budget;
  b.transactions = [...(fixture.cases.A3.transactions as unknown as Transaction[]), ...(fixture.cases.A4.transactions as unknown as Transaction[])];
  return b;
};
function setup(b = budget()) {
  function Harness() {
    const [current, set] = useState(b);
    return (
      <Register
        budget={current}
        accountId="all"
        edit={() => {}}
        transform={async (fn) => set(await fn(current))}
        onEdit={() => {}}
        undo={() => {}}
      />
    );
  }
  render(
    <ToastProvider>
      <Harness />
    </ToastProvider>,
  );
}

it("names each line by its path, and the category's own spending by the category", () => {
  setup();
  const category = (payee: string) =>
    screen
      .getAllByRole("row")
      .filter((r) => r.querySelector("[data-field=Payee]")?.textContent === payee)
      .map((r) => r.querySelector("[data-field=Category]")?.textContent);
  expect(category("Market")).toContain(subcategoryPath("Food & Drinks", "Groceries"));
  expect(category("Corner Cafe")).toContain(subcategoryPath("Food & Drinks", "Coffee"));
  const plain = screen.getAllByRole("row").find((r) => r.textContent?.includes("Food & Drinks") && !r.textContent.includes("›") && r.hasAttribute("aria-selected"));
  expect(plain).toBeTruthy();
});

it("bulk categorizing with a child sends it with its category", async () => {
  const b = budget();
  b.transactions = b.transactions.filter((t) => t.id.startsWith("a3-"));
  setup(b);
  fireEvent.click(screen.getByLabelText(/^Select Market /));
  fireEvent.click(screen.getByRole("button", { name: "Categorize" }));
  const field = screen.getByRole("combobox", { name: "Category for selected" });
  fireEvent.change(field, { target: { value: "lunch" } });
  fireEvent.click(screen.getAllByRole("option", { name: new RegExp(`^${subcategoryPath("Dining Out", "Lunch")}`) })[0]);
  await waitFor(() => expect(api.action).toHaveBeenCalled());
  expect(vi.mocked(api.action).mock.calls.at(-1)![1]).toMatchObject({
    type: "bulk",
    ids: ["a3-groceries"],
    operation: "category",
    value: "dining",
    subcategoryId: "sc-lunch",
  });
});
