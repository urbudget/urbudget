import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { produce } from "immer";
import { useState } from "react";
import type { Budget } from "./types";

vi.mock("./bridge", async () => {
  const { engineApi, withEngine } = await import("./testEngine");
  // The engine's own count of what the rules would change (payee_rules.rs), watched.
  return { desktop: false, api: withEngine({ payeeRulePreview: vi.fn(engineApi.payeeRulePreview) }) };
});
import { api } from "./bridge";
import { isolate } from "./categories";
import { demoBudget } from "./demo.fixture";
import { Payees, warmPayees } from "./PayeesPage";
import { ToastProvider, forgetPages } from "./ui";
import { settled } from "./testEngine";
import { standInTransform } from "./engineSteps.fixture";
import type { Transform } from "./useBudget";

/** The count the page showed last, as the engine read it: of every rule, or with `some` of one payee's. */
const lastPreview = async (some = false) => {
  const { calls, results } = vi.mocked(api.payeeRulePreview).mock;
  return (await results[calls.map((call) => !!call[1].ruleIds).lastIndexOf(some)].value) as { previewKey: string };
};

afterEach(cleanup);
beforeEach(() => { vi.clearAllMocks(); });

/** The page on `initial`, its edits saved by the engine (`transform.actions()` lists what they sent). */
async function harness(initial: Budget, page: (props: {
  budget: Budget;
  edit: (fn: (b: Budget) => void) => void;
  transform: Transform;
  undo: () => void;
}) => React.ReactNode) {
  let current = initial;
  let show: (b: Budget) => void = () => {};
  const undo = vi.fn();
  const transform = standInTransform(() => current, (next) => show((current = next)));
  function Harness() {
    const [budget, setBudget] = useState(initial);
    show = setBudget;
    return page({
      budget,
      undo,
      edit: (fn) => {
        current = produce(current, fn);
        setBudget(current);
      },
      transform,
    });
  }
  render(
    <ToastProvider>
      <Harness />
    </ToastProvider>,
  );
  // The payees and their details are the engine's.
  await settled();
  /** Changes the saved budget behind the page's back, as another window's edit would. */
  const elsewhere = (next: Budget) => void (current = next);
  return { budget: () => current, undo, transform, elsewhere };
}

/** The page as it opens on `budget`, before the engine has answered anything. */
const opened = (budget: Budget) => {
  forgetPages();
  const page = (b: Budget) => <ToastProvider><Payees budget={b} edit={() => {}} transform={vi.fn() as never} undo={() => {}} /></ToastProvider>;
  const { container, rerender } = render(page(budget));
  return { container, rerender: (b: Budget) => rerender(page(b)) };
};

it("opens laid out as it will be, without saying there are no payees while they're read", async () => {
  const { container } = opened(demoBudget());
  expect(screen.queryByText("No payees yet")).toBeNull();
  expect(screen.queryByText("No payees match.")).toBeNull();
  // Its tab says no count rather than 0, and the payee's form is there with nothing in it to use.
  expect(screen.getByRole("tab", { name: /^Payees/ }).textContent).not.toMatch(/\d/);
  const labels = () => [...container.querySelectorAll(".payee-detail .field > span:first-child")].map((e) => e.textContent);
  const before = labels();
  expect(before).toEqual(["Default category", "Bank names", "Rename", "Merge into another payee"]);
  expect([...container.querySelectorAll<HTMLInputElement>(".payee-detail input")].every((e) => e.disabled)).toBe(true);
  await settled();
  expect(await screen.findByRole("region", { name: /^Payee / })).toBeTruthy();
  expect(labels()).toEqual(before);
  expect(container.querySelector(".bar-room")).toBeNull();
  expect(screen.getByRole("tab", { name: /^Payees/ }).textContent).toMatch(/\d/);
});

it("says there are no payees at once in a budget with nothing in it", () => {
  opened({ ...demoBudget(), transactions: [], payees: [], schedules: [], payeeRules: [] });
  expect(screen.getByText("No payees yet")).toBeTruthy();
});

it("opens whole once it's been worked out ahead", async () => {
  forgetPages();
  const budget = demoBudget();
  const read = vi.spyOn(api, "engineRead");
  const stop = warmPayees(budget, { after: 0 });
  // The payees, then the first one's details and bank names, and what the rules would change.
  await waitFor(() => expect(read.mock.calls.map((call) => call[1])).toEqual(["payees", "payees", "payeeRuleSuggestion"]));
  await settled();
  stop();
  render(<ToastProvider><Payees budget={budget} edit={() => {}} transform={vi.fn() as never} undo={() => {}} /></ToastProvider>);
  expect(screen.getByRole("region", { name: /^Payee / })).toBeTruthy();
  expect(document.querySelector(".bar-room")).toBeNull();
  expect(read).toHaveBeenCalledTimes(3);
  read.mockRestore();
});

it("keeps the last payee whole until the next one is all in, and says when it can't be read", async () => {
  await harness(demoBudget(), (p) => <Payees {...p} />);
  const first = await screen.findByRole("region", { name: /^Payee / });
  const read = api.engineRead;
  let answer = () => {};
  const held = vi.spyOn(api, "engineRead").mockImplementation(((...asked: Parameters<typeof read>) =>
    new Promise((resolve, reject) => {
      if (asked[1] === "payees") answer = () => reject(new Error("The engine is busy."));
      else resolve(read(...asked));
    })) as typeof read);
  const name = first.getAttribute("aria-label");
  const next = screen.getAllByRole("option").find((o) => o.getAttribute("aria-selected") !== "true")!;
  fireEvent.click(next);
  expect(next.getAttribute("aria-selected")).toBe("true");
  expect(screen.getByRole("region", { name: /^Payee / }).getAttribute("aria-label")).toBe(name);
  await waitFor(() => expect(document.querySelector(".steady.slow")).not.toBeNull());
  expect(screen.getByRole("region", { name: /^Payee / }).getAttribute("aria-label")).toBe(name);
  await act(async () => answer());
  expect((await screen.findByRole("alert")).textContent).toContain("The engine is busy.");
  expect(screen.getByRole("region", { name: /^Payee / }).getAttribute("aria-label")).not.toBe(name);
  held.mockRestore();
});

it("virtualizes large payee lists while supporting keyboard navigation and search", async () => {
  const b = demoBudget();
  b.transactions = [];
  b.payees = Array.from({ length: 10000 }, (_, i) => ({ id: `p${i}`, name: `Payee ${String(i).padStart(5, "0")}` }));
  await harness(b, p => <Payees {...p} />);
  const list = screen.getByRole("listbox", { name: "Payee list" });
  expect(list.tabIndex).toBe(0);
  expect(within(list).getAllByRole("option").length).toBeLessThan(50);
  fireEvent.keyDown(list, { key: "End" });
  fireEvent.keyDown(list, { key: "Enter" });
  expect(await screen.findByRole("region", { name: "Payee Payee 09999" })).toBeTruthy();
  expect(document.getElementById(list.getAttribute("aria-activedescendant")!)).toHaveProperty("textContent", expect.stringContaining("Payee 09999"));
  fireEvent.change(screen.getByLabelText("Search payees"), { target: { value: "Payee 00002" } });
  expect(within(list).getAllByRole("option")).toHaveLength(1);
  fireEvent.keyDown(list, { key: " " });
  expect(await screen.findByRole("region", { name: "Payee Payee 00002" })).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Search payees"), { target: { value: "" } });
  fireEvent.keyDown(list, { key: "Home" });
  fireEvent.keyDown(list, { key: "ArrowDown" });
  fireEvent.keyDown(list, { key: "Enter" });
  expect(await screen.findByRole("region", { name: "Payee Payee 00001" })).toBeTruthy();
});

it("sets a payee's default category", async () => {
  const { budget, transform } = await harness(demoBudget(), (p) => <Payees {...p} />);
  fireEvent.click(screen.getByRole("option", { name: /^Electricity/ }));
  const detail = await screen.findByRole("region", { name: "Payee Electricity" });
  fireEvent.change(within(detail).getByRole("combobox", { name: "Default category" }), { target: { value: "Gift" } });
  fireEvent.click(screen.getByRole("option", { name: /^Gifts/ }));
  await waitFor(() => expect(budget().payees).toEqual([expect.objectContaining({ name: "Electricity", categoryId: "gifts" })]));
  expect(transform.actions()).toEqual([{
    type: "savePayee",
    record: { id: expect.any(String), name: "Electricity", categoryId: "gifts" },
  }]);
  expect(await screen.findByText("Electricity now defaults to Gifts.")).toBeTruthy();
});

it("merges one payee into another, saying what moves", async () => {
  const b = demoBudget();
  b.payeeRules = [{ id: "r", match: "cafe", payee: "Little café", categoryId: null }];
  const { budget, transform } = await harness(b, (p) => <Payees {...p} />);
  fireEvent.click(screen.getByRole("option", { name: /^Little café/ }));
  const detail = await screen.findByRole("region", { name: "Payee Little café" });
  await settled();
  fireEvent.change(within(detail).getByRole("combobox", { name: "Merge into" }), { target: { value: "Dinner" } });
  fireEvent.click(screen.getByRole("option", { name: "Dinner with friends" }));
  expect(within(detail).getByText("Moves 1 transaction, 1 rule from Little café to Dinner with friends.")).toBeTruthy();
  fireEvent.click(within(detail).getByRole("button", { name: "Merge" }));
  await waitFor(() => expect(transform.actions()).toEqual([{ type: "renamePayee", from: "Little café", to: "Dinner with friends" }]));
  await waitFor(() => expect(budget().transactions.filter((t) => t.payee === "Dinner with friends")).toHaveLength(2));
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
  const { budget, undo, transform } = await harness(b, (p) => <Payees {...p} />);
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
  expect(transform.actions()).toContainEqual({
    type: "savePayeeRule",
    rule: { id: expect.any(String), match: "DEWA", payee: "", categoryId: "bills", subcategoryId: null },
  });

  expect(await screen.findByText("The rules would rename or categorize 1 transaction you already have.")).toBeTruthy();
  await settled();
  const shown = await lastPreview();
  fireEvent.click(screen.getByRole("button", { name: "Apply to 1 transaction" }));
  await screen.findByText("Updated 1 transaction.");
  // The apply carries the key of the count the person saw.
  expect(transform.actions()).toContainEqual({ type: "reapplyPayeeRules", confirmedPreviewKey: shown.previewKey });
  expect(budget().transactions.find((t) => t.id === "bill")).toMatchObject({
    payee: "DEWA 0042",
    splits: [{ categoryId: "bills" }],
  });
  await waitFor(() => expect(screen.queryByRole("button", { name: /^Apply to/ })).toBeNull());

  fireEvent.click(screen.getByRole("button", { name: "Delete rule 1" }));
  await waitFor(() => expect(budget().payeeRules!.map((r) => r.match)).toEqual(["cafe", "DEWA"]));
  expect(transform.actions().at(-1)).toEqual({ type: "deletePayeeRule", id: "a" });
  fireEvent.click((await screen.findAllByRole("button", { name: "Undo" })).at(-1)!);
  expect(undo).toHaveBeenCalled();
});

it("a count gone stale is refused: read again, said in the engine's words, never a review (brief 03b)", async () => {
  const b = demoBudget();
  b.payeeRules = [{ id: "d", match: "DEWA", payee: "", categoryId: "bills" }];
  const base = b.transactions.find((t) => t.payee === "Little café")!;
  b.transactions.push({ ...base, id: "bill", payee: "DEWA 0042", importedPayee: "DEWA 0042", splits: [{ categoryId: null, amount: base.amount }] });
  const { budget, elsewhere } = await harness(b, (p) => <Payees {...p} />);
  fireEvent.click(screen.getByRole("tab", { name: /Import rules/ }));
  await screen.findByRole("button", { name: "Apply to 1 transaction" });
  await settled();
  // Another DEWA bill is saved behind the page's back: the count it shows is stale, and the engine
  // refuses it (payee_rules.rs), writing nothing.
  const saved = budget();
  elsewhere({ ...saved, transactions: [...saved.transactions, { ...saved.transactions.at(-1)!, id: "bill-2" }] });
  const reads = vi.mocked(api.payeeRulePreview).mock.calls.length;
  fireEvent.click(await screen.findByRole("button", { name: "Apply to 1 transaction" }));
  expect(await screen.findByText("The transactions these rules would change have changed. Check the new count and try again.")).toBeTruthy();
  expect(screen.queryByText(/STALE_PREVIEW/)).toBeNull();
  await waitFor(() => expect(vi.mocked(api.payeeRulePreview).mock.calls.length).toBeGreaterThan(reads));
  expect(budget().transactions.filter((t) => t.id.startsWith("bill")).map((t) => t.splits[0].categoryId)).toEqual([null, null]);
});

it("keeps a payee's bank names, learns the ones seen in bank files and applies them", async () => {
  const b = demoBudget();
  const base = b.transactions.find((t) => t.payee === "Little café")!;
  b.transactions.push(
    { ...base, id: "i1", importedPayee: "SQ *LITTLE CAFE 0042" },
    { ...base, id: "i2", payee: "SQ *LITTLE CAFE 0077", importedPayee: "SQ *LITTLE CAFE 0077" },
  );
  b.payeeRules = [{ id: "r", match: "corner", payee: "Little café", categoryId: "groceries" }];
  const { budget, transform } = await harness(b, (p) => <Payees {...p} />);
  fireEvent.click(screen.getByRole("option", { name: /^Little café/ }));
  const detail = await screen.findByRole("region", { name: "Payee Little café" });
  const names = within(detail).getByRole("list", { name: "Bank names for Little café" });
  expect(names.textContent).toContain("“corner”");
  expect(names.textContent).toContain("Groceries");

  // Bank text on its transactions that no rule names Little café yet, as the engine suggests it.
  const seen = await within(detail).findByRole("list", { name: "Seen in bank files" });
  expect(seen.textContent).toContain("SQ *LITTLE CAFE 0042");
  fireEvent.click(within(seen).getByRole("button", { name: "Add “little cafe”" }));
  await waitFor(() => expect(budget().payeeRules!.at(-1)).toMatchObject({ match: "little cafe", payee: "Little café", categoryId: null }));
  await waitFor(() => expect(within(detail).queryByRole("list", { name: "Seen in bank files" })).toBeNull());

  // The other transaction from that place still has the bank's name; apply the rule to it.
  const apply = await within(detail).findByRole("button", { name: "Apply to 1 earlier transaction" });
  await settled();
  const shown = await lastPreview(true);
  fireEvent.click(apply);
  await screen.findByText("Updated 1 transaction.");
  expect(transform.actions().at(-1)).toEqual({
    type: "reapplyPayeeRules",
    ruleIds: ["r", budget().payeeRules![1].id],
    confirmedPreviewKey: shown.previewKey,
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
  const { budget, transform } = await harness(b, (p) => <Payees {...p} />);
  // A default whose subcategory was archived needs updating; the parent alone is filled meanwhile.
  fireEvent.click(screen.getByRole("option", { name: /^Electricity/ }));
  const detail = await screen.findByRole("region", { name: "Payee Electricity" });
  expect(within(detail).getByText(/Needs updating: Old can't be chosen any more/)).toBeTruthy();
  fireEvent.change(within(detail).getByRole("combobox", { name: "Default subcategory" }), { target: { value: "sc-fruit" } });
  await waitFor(() => expect(budget().payees![0]).toMatchObject({ categoryId: "groceries", subcategoryId: "sc-fruit" }));
  expect(transform.actions()).toEqual([{ type: "savePayee", record: { id: "p", name: "Electricity", subcategoryId: "sc-fruit" } }]);

  fireEvent.click(screen.getByRole("tab", { name: /Import rules/ }));
  // The path as every other surface draws it, each name isolated (A6-F1).
  expect(screen.getByText(`${isolate("Groceries")} › ${isolate("Fruit")}`)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Edit rule 1" }));
  const form = screen.getByRole("form", { name: "Edit rule" });
  expect((within(form).getByRole("combobox", { name: "Rule subcategory" }) as HTMLSelectElement).value).toBe("sc-fruit");
  fireEvent.change(within(form).getByRole("combobox", { name: "Rule category" }), { target: { value: "Bills" } });
  fireEvent.click(screen.getByRole("option", { name: /^Bills/ }));
  fireEvent.click(within(form).getByRole("button", { name: "Save rule" }));
  // The engine keeps no subcategory as none at all.
  await waitFor(() => expect(budget().payeeRules![0]).toMatchObject({ categoryId: "bills" }));
  expect(budget().payeeRules![0].subcategoryId ?? null).toBeNull();
  expect(transform.actions().at(-1)).toMatchObject({ type: "savePayeeRule", rule: { categoryId: "bills", subcategoryId: null } });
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
  const { budget } = await harness(b, (p) => <Payees {...p} />);
  fireEvent.click(screen.getByRole("option", { name: /^Electricity/ }));
  const detail = await screen.findByRole("region", { name: "Payee Electricity" });
  await settled();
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

// A bank import's "Uncategorized" is a placeholder, not a category: a recent line in it says it
// needs a category, as the register does, never the placeholder's stored (English) name.
it("names a recent line in an import's Uncategorized placeholder as needing a category", async () => {
  const b = demoBudget();
  b.categories = [...b.categories, { id: "local-uncategorized", name: "Uncategorized", group: "Needs review", target: 0 }];
  const account = b.accounts[0].id;
  b.transactions = [
    { id: "t-fee", accountId: account, date: "2026-10-03", payee: "Bank fee", memo: "", amount: -69, status: "cleared",
      splits: [{ categoryId: "local-uncategorized", amount: -69 }], transferAccountId: null, transferStatus: null },
  ];
  await harness(b, (p) => <Payees {...p} />);
  fireEvent.click(screen.getByRole("option", { name: /^Bank fee/ }));
  const detail = await screen.findByRole("region", { name: "Payee Bank fee" });
  await settled();
  const row = within(detail).getAllByRole("row")[0];
  expect(row.textContent).toContain("Needs a category");
  expect(row.textContent).not.toContain("Uncategorized");
  // Nor is it the category the payee last used.
  expect(within(detail).getByRole("combobox", { name: "Default category" }).getAttribute("placeholder")).toBe("Last used: no category");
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
    await harness(b, (p) => <Payees {...p} />);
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

it("opens a recent transaction in its account, from anywhere on its row", async () => {
  const onOpen = vi.fn();
  const b = demoBudget();
  await harness(b, (p) => <Payees {...p} onOpen={onOpen} />);
  fireEvent.click(within(screen.getByRole("listbox", { name: "Payee list" })).getByRole("option", { name: /^Electricity/ }));
  await settled();
  const tx = b.transactions.find((x) => x.payee === "Electricity")!;
  const open = await screen.findByRole("button", { name: /^Open the transaction on/ });
  fireEvent.click(open);
  expect(onOpen).toHaveBeenCalledTimes(1);
  expect(onOpen).toHaveBeenCalledWith(expect.objectContaining({ transactionId: tx.id, accountId: tx.accountId }));
  fireEvent.click(open.closest("tr")!.querySelector("td:last-child")!);
  expect(onOpen).toHaveBeenCalledTimes(2);
});
