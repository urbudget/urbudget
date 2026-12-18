import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { produce } from "immer";
import { useState } from "react";
import type { Budget } from "./types";

vi.mock("./bridge", () => ({
  desktop: false,
  api: {
    // What payee_rules.rs reads, by way of the tests' stand-in.
    payeeRulePreview: vi.fn(async (b: Budget, request: { ruleIds?: string[] }) => {
      const { ruleCount } = await import("./payeeRules.fixture");
      const count = ruleCount(b, request.ruleIds && new Set(request.ruleIds));
      return { count, renamed: 0, filled: 0, transactionIds: [], previewKey: `key-${count}` };
    }),
    action: vi.fn(async (b: Budget, a: Action) => {
      // savePayee and savePayeeRule merge a record by id; a new category drops the old child.
      const merge = <R extends { id: string; categoryId?: string | null; subcategoryId?: string | null }>(list: R[], record: R) => {
        const old = list.find((r) => r.id === record.id);
        const next = { ...old, ...record } as R;
        if (old && "categoryId" in record && record.categoryId !== old.categoryId && !("subcategoryId" in record)) delete next.subcategoryId;
        return old ? list.map((r) => (r === old ? next : r)) : [...list, next];
      };
      if (a.type === "savePayee") return { ...b, payees: merge(b.payees ?? [], a.record!) };
      if (a.type === "savePayeeRule") return { ...b, payeeRules: merge(b.payeeRules ?? [], a.rule!) };
      if (a.type === "deletePayeeRule") return { ...b, payeeRules: (b.payeeRules ?? []).filter((r) => r.id !== a.id) };
      if (a.type === "reapplyPayeeRules") {
        // What payee_rules.rs does, by way of the stand-in.
        const { ruleChange } = await import("./payeeRules.fixture");
        const only = a.ruleIds && new Set(a.ruleIds);
        return {
          ...b,
          transactions: b.transactions.map((t) => {
            const r = ruleChange(b, t, only);
            return r ? { ...t, payee: r.payee, splits: [{ ...t.splits[0], categoryId: r.categoryId }] } : t;
          }),
        };
      }
      return a.type === "renamePayee"
        ? {
            ...b,
            transactions: b.transactions.map((t) => (t.payee === a.from ? { ...t, payee: a.to } : t)),
            payees: (b.payees ?? []).map((p) => (p.name === a.from ? { ...p, name: a.to } : p)),
          }
        : b;
    }),
    previewSchedules: vi.fn(async (b: Budget) => b),
  },
}));
type Action = {
  type: string;
  from: string;
  to: string;
  id?: string;
  ruleIds?: string[];
  record?: NonNullable<Budget["payees"]>[number];
  rule?: NonNullable<Budget["payeeRules"]>[number];
};
import { api } from "./bridge";
import { isolate } from "./categories";
import { demoBudget } from "./demo";
import { Payees, payeeUsage, tidyPayees } from "./PayeesPage";
import { payeeIndex } from "./payees";
import { ToastProvider } from "./ui";

afterEach(cleanup);
beforeEach(() => { vi.clearAllMocks(); });

function harness(initial: Budget, page: (props: {
  budget: Budget;
  edit: (fn: (b: Budget) => void) => void;
  transform: (fn: (b: Budget) => Promise<Budget>) => Promise<void>;
  undo: () => void;
}) => React.ReactNode) {
  let current = initial;
  const undo = vi.fn();
  function Harness() {
    const [budget, setBudget] = useState(initial);
    return page({
      budget,
      undo,
      edit: (fn) => {
        current = produce(current, fn);
        setBudget(current);
      },
      transform: async (fn) => {
        current = await fn(current);
        setBudget(current);
      },
    });
  }
  render(
    <ToastProvider>
      <Harness />
    </ToastProvider>,
  );
  return { budget: () => current, undo };
}

it("a payee's default category beats the last one used, unless that category is gone", () => {
  const b = demoBudget();
  b.payees = [
    { id: "p1", name: "Electricity", categoryId: "gifts" },
    { id: "p2", name: "Home", categoryId: "deleted-category" },
    { id: "p3", name: "Salary", categoryId: "__rta" },
  ];
  const index = new Map(payeeIndex(b).map((p) => [p.name, p]));
  expect(index.get("Electricity")).toMatchObject({ categoryId: "gifts", fixed: true, count: 1 });
  expect(index.get("Home")).toMatchObject({ categoryId: "rent" });
  expect(index.get("Home")!.fixed).toBeUndefined();
  expect(index.get("Salary")).toMatchObject({ categoryId: null, fixed: true, count: 0 });
});

it("virtualizes large payee lists while supporting keyboard navigation and search", async () => {
  const b = demoBudget();
  b.transactions = [];
  b.payees = Array.from({ length: 10000 }, (_, i) => ({ id: `p${i}`, name: `Payee ${String(i).padStart(5, "0")}` }));
  harness(b, p => <Payees {...p} />);
  const list = screen.getByRole("listbox", { name: "Payee list" });
  expect(list.tabIndex).toBe(0);
  expect(within(list).getAllByRole("option").length).toBeLessThan(50);
  fireEvent.keyDown(list, { key: "End" });
  fireEvent.keyDown(list, { key: "Enter" });
  expect(screen.getByRole("region", { name: "Payee Payee 09999" })).toBeTruthy();
  expect(document.getElementById(list.getAttribute("aria-activedescendant")!)).toHaveProperty("textContent", expect.stringContaining("Payee 09999"));
  fireEvent.change(screen.getByLabelText("Search payees"), { target: { value: "Payee 00002" } });
  expect(within(list).getAllByRole("option")).toHaveLength(1);
  fireEvent.keyDown(list, { key: " " });
  expect(screen.getByRole("region", { name: "Payee Payee 00002" })).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Search payees"), { target: { value: "" } });
  fireEvent.keyDown(list, { key: "Home" });
  fireEvent.keyDown(list, { key: "ArrowDown" });
  fireEvent.keyDown(list, { key: "Enter" });
  expect(screen.getByRole("region", { name: "Payee Payee 00001" })).toBeTruthy();
});

it("sets a payee's default category", async () => {
  const { budget } = harness(demoBudget(), (p) => <Payees {...p} />);
  fireEvent.click(screen.getByRole("option", { name: /^Electricity/ }));
  const detail = screen.getByRole("region", { name: "Payee Electricity" });
  fireEvent.change(within(detail).getByRole("combobox", { name: "Default category" }), { target: { value: "Gift" } });
  fireEvent.click(screen.getByRole("option", { name: /^Gifts/ }));
  await waitFor(() => expect(budget().payees).toEqual([expect.objectContaining({ name: "Electricity", categoryId: "gifts" })]));
  expect(api.action).toHaveBeenCalledWith(expect.anything(), {
    type: "savePayee",
    record: { id: expect.any(String), name: "Electricity", categoryId: "gifts" },
  });
  expect(await screen.findByText("Electricity now defaults to Gifts.")).toBeTruthy();
});

it("merges one payee into another, saying what moves", async () => {
  const b = demoBudget();
  b.payeeRules = [{ id: "r", match: "cafe", payee: "Little café", categoryId: null }];
  expect(payeeUsage(b, "Little café")).toEqual({ transactions: 1, schedules: 0, rules: 1 });
  const { budget } = harness(b, (p) => <Payees {...p} />);
  fireEvent.click(screen.getByRole("option", { name: /^Little café/ }));
  const detail = screen.getByRole("region", { name: "Payee Little café" });
  fireEvent.change(within(detail).getByRole("combobox", { name: "Merge into" }), { target: { value: "Dinner" } });
  fireEvent.click(screen.getByRole("option", { name: "Dinner with friends" }));
  expect(within(detail).getByText("Moves 1 transaction, 1 rule from Little café to Dinner with friends.")).toBeTruthy();
  fireEvent.click(within(detail).getByRole("button", { name: "Merge" }));
  await waitFor(() => expect(api.action).toHaveBeenCalled());
  expect(api.action).toHaveBeenCalledWith(expect.anything(), { type: "renamePayee", from: "Little café", to: "Dinner with friends" });
  await waitFor(() => expect(budget().transactions.filter((t) => t.payee === "Dinner with friends")).toHaveLength(2));
});

it("keeps one entry per payee after a merge, preferring one with a default", () => {
  const b = demoBudget();
  b.payees = [
    { id: "a", name: "Shop" },
    { id: "b", name: "Shop", categoryId: "groceries" },
    { id: "c", name: "Other" },
  ];
  expect(tidyPayees(b, "Shop").payees!.map((p) => p.id)).toEqual(["b", "c"]);
});

it("adds and deletes import rules, and applies them to transactions already there", async () => {
  const b = demoBudget();
  b.payeeRules = [
    { id: "a", match: "market", payee: "The neighborhood market", categoryId: "groceries" },
    { id: "b", match: "cafe", payee: "Little café", categoryId: null },
  ];
  const base = b.transactions.find((t) => t.payee === "Little café")!;
  b.transactions.push({
    ...base,
    id: "bill",
    payee: "DEWA 0042",
    importedPayee: "DEWA 0042",
    splits: [{ categoryId: null, amount: base.amount }],
  });
  const { budget, undo } = harness(b, (p) => <Payees {...p} />);
  fireEvent.click(screen.getByRole("tab", { name: /Import rules/ }));
  // Order no longer matters: the longest match wins.
  expect(screen.queryByRole("button", { name: /Move rule/ })).toBeNull();
  expect(screen.queryByRole("button", { name: /^Apply to/ })).toBeNull();

  const form = screen.getByRole("form", { name: "New rule" });
  fireEvent.click(within(form).getByRole("button", { name: /Add rule/ }));
  expect(within(form).getByRole("alert").textContent).toContain("Enter the text");
  fireEvent.change(within(form).getByLabelText("When the bank payee contains"), { target: { value: "DEWA" } });
  fireEvent.click(within(form).getByRole("button", { name: /Add rule/ }));
  expect(within(form).getByRole("alert").textContent).toContain("new name, a category");
  fireEvent.change(within(form).getByRole("combobox", { name: "Rule category" }), { target: { value: "Bills" } });
  fireEvent.click(screen.getByRole("option", { name: /^Bills/ }));
  fireEvent.click(within(form).getByRole("button", { name: /Add rule/ }));
  await waitFor(() => expect(budget().payeeRules![2]).toMatchObject({ match: "DEWA", payee: "", categoryId: "bills" }));
  // Both halves of the pair go to the engine, so "no subcategory" is said, not left out.
  expect(api.action).toHaveBeenCalledWith(expect.anything(), {
    type: "savePayeeRule",
    rule: { id: expect.any(String), match: "DEWA", payee: "", categoryId: "bills", subcategoryId: null },
  });

  expect(await screen.findByText("The rules would rename or categorize 1 transaction you already have.")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Apply to 1 transaction" }));
  await screen.findByText("Updated 1 transaction.");
  // The apply carries the key of the count the person saw.
  expect(api.action).toHaveBeenCalledWith(expect.anything(), { type: "reapplyPayeeRules", confirmedPreviewKey: "key-1" });
  expect(budget().transactions.find((t) => t.id === "bill")).toMatchObject({
    payee: "DEWA 0042",
    splits: [{ categoryId: "bills" }],
  });
  await waitFor(() => expect(screen.queryByRole("button", { name: /^Apply to/ })).toBeNull());

  fireEvent.click(screen.getByRole("button", { name: "Delete rule 1" }));
  await waitFor(() => expect(budget().payeeRules!.map((r) => r.match)).toEqual(["cafe", "DEWA"]));
  expect(api.action).toHaveBeenCalledWith(expect.anything(), { type: "deletePayeeRule", id: "a" });
  fireEvent.click((await screen.findAllByRole("button", { name: "Undo" })).at(-1)!);
  expect(undo).toHaveBeenCalled();
});

it("a count gone stale is refused: read again, said in the engine's words, never a review (brief 03b)", async () => {
  const b = demoBudget();
  b.payeeRules = [{ id: "d", match: "DEWA", payee: "", categoryId: "bills" }];
  const base = b.transactions.find((t) => t.payee === "Little café")!;
  b.transactions.push({ ...base, id: "bill", payee: "DEWA 0042", importedPayee: "DEWA 0042", splits: [{ categoryId: null, amount: base.amount }] });
  const { budget } = harness(b, (p) => <Payees {...p} />);
  fireEvent.click(screen.getByRole("tab", { name: /Import rules/ }));
  await screen.findByRole("button", { name: "Apply to 1 transaction" });
  // Nothing was written, as the engine refuses it (payee_rules.rs).
  vi.mocked(api.action).mockRejectedValueOnce(
    new Error("STALE_PREVIEW: The transactions these rules would change have changed. Check the new count and try again."),
  );
  const reads = vi.mocked(api.payeeRulePreview).mock.calls.length;
  fireEvent.click(await screen.findByRole("button", { name: "Apply to 1 transaction" }));
  expect(await screen.findByText("The transactions these rules would change have changed. Check the new count and try again.")).toBeTruthy();
  expect(screen.queryByText(/STALE_PREVIEW/)).toBeNull();
  await waitFor(() => expect(vi.mocked(api.payeeRulePreview).mock.calls.length).toBeGreaterThan(reads));
  expect(budget().transactions.find((t) => t.id === "bill")!.splits[0].categoryId).toBeNull();
});

it("keeps a payee's bank names, learns the ones seen in bank files and applies them", async () => {
  const b = demoBudget();
  const base = b.transactions.find((t) => t.payee === "Little café")!;
  b.transactions.push(
    { ...base, id: "i1", importedPayee: "SQ *LITTLE CAFE 0042" },
    { ...base, id: "i2", payee: "SQ *LITTLE CAFE 0077", importedPayee: "SQ *LITTLE CAFE 0077" },
  );
  b.payeeRules = [{ id: "r", match: "corner", payee: "Little café", categoryId: "groceries" }];
  const { budget } = harness(b, (p) => <Payees {...p} />);
  fireEvent.click(screen.getByRole("option", { name: /^Little café/ }));
  const detail = screen.getByRole("region", { name: "Payee Little café" });
  const names = within(detail).getByRole("list", { name: "Bank names for Little café" });
  expect(names.textContent).toContain("“corner”");
  expect(names.textContent).toContain("Groceries");

  // Bank text on its transactions that no rule names Little café yet.
  const seen = within(detail).getByRole("list", { name: "Seen in bank files" });
  expect(seen.textContent).toContain("SQ *LITTLE CAFE 0042");
  fireEvent.click(within(seen).getByRole("button", { name: "Add “little cafe”" }));
  await waitFor(() => expect(budget().payeeRules!.at(-1)).toMatchObject({ match: "little cafe", payee: "Little café", categoryId: null }));
  expect(within(detail).queryByRole("list", { name: "Seen in bank files" })).toBeNull();

  // The other transaction from that place still has the bank's name; apply the rule to it.
  fireEvent.click(await within(detail).findByRole("button", { name: "Apply to 1 earlier transaction" }));
  await screen.findByText("Updated 1 transaction.");
  expect(api.action).toHaveBeenCalledWith(expect.anything(), {
    type: "reapplyPayeeRules",
    ruleIds: ["r", budget().payeeRules![1].id],
    confirmedPreviewKey: "key-1",
  });
  expect(budget().transactions.find((t) => t.id === "i2")!.payee).toBe("Little café");

  const add = within(detail).getByRole("form", { name: "Add a bank name" });
  fireEvent.change(within(add).getByLabelText("Bank name"), { target: { value: "Little-Cafe" } });
  fireEvent.click(within(add).getByRole("button", { name: /Add/ }));
  expect(within(detail).getByRole("alert").textContent).toBe("“Little-Cafe” is already one of Little café's bank names.");
  fireEvent.change(within(add).getByLabelText("Bank name"), { target: { value: "LTL CAFE" } });
  fireEvent.click(within(add).getByRole("button", { name: /Add/ }));
  await waitFor(() => expect(budget().payeeRules!.map((r) => r.match)).toEqual(["corner", "little cafe", "LTL CAFE"]));

  fireEvent.click(within(detail).getByRole("button", { name: "Remove bank name corner" }));
  await waitFor(() => expect(budget().payeeRules!.map((r) => r.match)).toEqual(["little cafe", "LTL CAFE"]));
});

it("saves a rule's and a payee's default subcategory with its category, and a new category drops it", async () => {
  const b = demoBudget();
  b.subcategories = [
    { id: "sc-fruit", categoryId: "groceries", name: "Fruit" },
    { id: "sc-old", categoryId: "groceries", name: "Old", archived: true },
  ];
  b.payees = [{ id: "p", name: "Electricity", categoryId: "groceries", subcategoryId: "sc-old" }];
  b.payeeRules = [{ id: "a", match: "market", payee: "The neighborhood market", categoryId: "groceries", subcategoryId: "sc-fruit" }];
  const { budget } = harness(b, (p) => <Payees {...p} />);
  // A default whose subcategory was archived needs updating; the parent alone is filled meanwhile.
  fireEvent.click(screen.getByRole("option", { name: /^Electricity/ }));
  const detail = screen.getByRole("region", { name: "Payee Electricity" });
  expect(within(detail).getByText(/Needs updating: Old can't be chosen any more/)).toBeTruthy();
  fireEvent.change(within(detail).getByRole("combobox", { name: "Default subcategory" }), { target: { value: "sc-fruit" } });
  await waitFor(() => expect(budget().payees![0]).toMatchObject({ categoryId: "groceries", subcategoryId: "sc-fruit" }));
  expect(api.action).toHaveBeenCalledWith(expect.anything(), { type: "savePayee", record: { id: "p", name: "Electricity", subcategoryId: "sc-fruit" } });

  fireEvent.click(screen.getByRole("tab", { name: /Import rules/ }));
  // The path as every other surface draws it, each name isolated (A6-F1).
  expect(screen.getByText(`${isolate("Groceries")} › ${isolate("Fruit")}`)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Edit rule 1" }));
  const form = screen.getByRole("form", { name: "Edit rule" });
  expect((within(form).getByRole("combobox", { name: "Rule subcategory" }) as HTMLSelectElement).value).toBe("sc-fruit");
  fireEvent.change(within(form).getByRole("combobox", { name: "Rule category" }), { target: { value: "Bills" } });
  fireEvent.click(screen.getByRole("option", { name: /^Bills/ }));
  fireEvent.click(within(form).getByRole("button", { name: "Save rule" }));
  await waitFor(() => expect(budget().payeeRules![0]).toMatchObject({ categoryId: "bills", subcategoryId: null }));
});

// A6-F23, A6-F24, A6-F71: the rule's field says Subcategory, as the phones do; a default whose
// child can't be chosen any more shows that child as chosen with its note, and No subcategory
// settles it; recent transactions name a line's subcategory as the register does.
it("shows a stale default subcategory as chosen, says Subcategory in a rule, and names recent lines by their path", async () => {
  const b = demoBudget();
  b.subcategories = [
    { id: "sc-fruit", categoryId: "groceries", name: "Fruit" },
    { id: "sc-old", categoryId: "groceries", name: "Old", archived: true },
  ];
  b.payees = [{ id: "p", name: "Electricity", categoryId: "groceries", subcategoryId: "sc-old" }];
  const account = b.accounts[0].id;
  b.transactions = [
    { id: "t-fruit", accountId: account, date: "2026-10-03", payee: "Electricity", memo: "", amount: -1200, status: "cleared",
      splits: [{ categoryId: "groceries", subcategoryId: "sc-fruit", amount: -1200 }], transferAccountId: null, transferStatus: null },
  ];
  b.payeeRules = [{ id: "a", match: "market", payee: "", categoryId: "groceries", subcategoryId: "sc-fruit" }];
  const { budget } = harness(b, (p) => <Payees {...p} />);
  fireEvent.click(screen.getByRole("option", { name: /^Electricity/ }));
  const detail = screen.getByRole("region", { name: "Payee Electricity" });
  const select = within(detail).getByRole("combobox", { name: "Default subcategory" }) as HTMLSelectElement;
  expect(select.value).toBe("sc-old");
  expect(select.selectedOptions[0].textContent).toBe("Old");
  expect(select.selectedOptions[0].disabled).toBe(true);
  expect(within(detail).getByText(`${isolate("Groceries")} › ${isolate("Fruit")}`)).toBeTruthy();
  fireEvent.change(select, { target: { value: "" } });
  await waitFor(() => expect(budget().payees![0].subcategoryId ?? null).toBeNull());

  fireEvent.click(screen.getByRole("tab", { name: /Import rules/ }));
  fireEvent.click(screen.getByRole("button", { name: "Edit rule 1" }));
  const form = screen.getByRole("form", { name: "Edit rule" });
  const field = within(form).getByRole("combobox", { name: "Rule subcategory" });
  expect(field.closest("label")!.querySelector("span")!.textContent).toBe("Subcategory");
});

// Requests 35, 36 (the visual re-takes): in a narrow table, a rule edited in place puts its fields
// under the table's own columns (pages.css). Its cell carries those columns' widths, a resized one
// as the person left it, and the editor's parts are the cell's grid items the stylesheet places.
it("gives a rule edited in the table the table's column widths, a resized one too", async () => {
  localStorage.setItem("lb:columns:rules", JSON.stringify({ match: 300 }));
  try {
    const b = demoBudget();
    b.subcategories = [{ id: "sc-fruit", categoryId: "groceries", name: "Fruit" }];
    b.payeeRules = [{ id: "a", match: "market", payee: "", categoryId: "groceries", subcategoryId: "sc-fruit" }];
    harness(b, (p) => <Payees {...p} />);
    fireEvent.click(screen.getByRole("tab", { name: /Import rules/ }));
    fireEvent.click(screen.getByRole("button", { name: "Edit rule 1" }));
    const form = screen.getByRole("form", { name: "Edit rule" });
    const cell = form.closest("td")!;
    expect(cell.classList.contains("rule-editing")).toBe(true);
    expect(cell.colSpan).toBe(6);
    expect(cell.style.getPropertyValue("--rule-number")).toBe("48px");
    expect(cell.style.getPropertyValue("--rule-match")).toBe("300px");
    expect(cell.style.getPropertyValue("--rule-payee")).toBe("240px");
    // The match first (under Bank payee contains), then the name and the category; the
    // subcategory and the buttons are the form's own children, which the narrow layout moves.
    const parts = [...form.children];
    expect(parts[0]).toBe(within(form).getByRole("textbox", { name: /When the bank payee contains/ }).closest("label"));
    expect(parts.some((part) => part.classList.contains("child-select"))).toBe(true);
    expect(parts.some((part) => part.classList.contains("rule-editor-actions"))).toBe(true);
    // The New rule form above the table isn't in a cell: it keeps its own layout.
    expect(screen.getByRole("form", { name: "New rule" }).closest("td")).toBeNull();
  } finally {
    localStorage.removeItem("lb:columns:rules");
  }
});
