import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import fixture from "../../shared/fixtures/subcategories.json";
import expected from "../../shared/fixtures/subcategories-expected.json";
import {
  childToSave,
  isolate,
  lineCategoryName,
  subcategoryIndex,
  subcategoryMatches,
  subcategoryName,
  subcategoryPath,
  type SubcategorySelector,
} from "./categories";
import { CategoryPicker } from "./ui";
import { TransactionEditor } from "./TransactionRow";
import { ScheduleDialog, TransactionForm } from "./forms";
import { BulkBar } from "./RegisterToolbar";
import { SubcategoryManager } from "./SubcategoryManager";
import { api } from "./bridge";
import { onGuideOpen, type GuideOpen } from "./guideState";
import { produce } from "immer";
import { setHidden } from "./budgetEdits";
import { setPref } from "./prefs";
import type { Budget, Schedule, Transaction } from "./types";

// Request 35 (A2, A8, A16, A20, A26) in the desktop's editors, on the shared subcategory budget
// (shared/fixtures/subcategories.json): Food & Drinks has Groceries, Coffee and an archived Old
// label; Dining Out has Lunch.
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});
const budget = (): Budget => {
  const b = structuredClone(fixture.budget) as unknown as Budget;
  b.payees = [
    { id: "p-cafe", name: "Corner Cafe", categoryId: "food", subcategoryId: "sc-coffee" },
    { id: "p-old", name: "Old Cafe", categoryId: "food", subcategoryId: "sc-old" },
  ];
  return b;
};
const lines = fixture.lines.budget as unknown as Budget;
const coffee = subcategoryPath("Food & Drinks", "Coffee");
/** An option by the start of its name: a search adds its group after it. */
const opt = (name: string) => new RegExp(`^${name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`);
const tx = (over: Partial<Transaction> = {}): Transaction => ({
  id: "t1",
  date: "2026-10-05",
  accountId: "cash",
  payee: "Corner Cafe",
  memo: "",
  amount: -4000,
  status: "uncleared",
  splits: [{ categoryId: "food", subcategoryId: "sc-coffee", amount: -4000 }],
  transferAccountId: null,
  transferStatus: null,
  ...over,
});

describe("display and matching helpers", () => {
  it("isolate each name of a path, so either direction reads it whole", () => {
    expect(subcategoryPath("Food & Drinks", "Coffee")).toBe(`${isolate("Food & Drinks")} › ${isolate("Coffee")}`);
    expect(isolate("قهوة")).toBe("⁨قهوة⁩");
  });

  it("start a path with a right-to-left mark in Arabic, so it reads parent first from the right (A6-F1)", () => {
    // The template has no letters outside the isolates: a view that takes its direction from
    // its text would otherwise lay the path out left to right, child first when read in Arabic.
    expect(subcategoryPath("Food & Drinks", "Coffee").startsWith("\u200f")).toBe(false);
    setPref("language", "ar");
    try {
      const path = subcategoryPath("الطعام", "قهوة");
      expect(path.startsWith("\u200f")).toBe(true);
      expect(path.replace(/[\u2066-\u2069\u200f]/g, "")).toBe("الطعام › قهوة");
    } finally {
      setPref("language", "system");
    }
  });

  it("name a line by its path while its child holds, archived too, else by its category", () => {
    const names = new Map(lines.categories.map((c) => [c.id, c.name]));
    for (const want of expected.lines.resolutions) {
      const t = lines.transactions.find((x) => x.id === want.transaction)!;
      const line = t.splits[want.line];
      const shown = lineCategoryName(lines, t, line, names);
      if (want.resolution === "valid") expect(shown, want.transaction).toBe(subcategoryPath(want.path![0], want.path![1]));
      else expect(shown, want.transaction).toBe(line.categoryId ? names.get(line.categoryId) : undefined);
    }
  });

  it("tell apart children of one category with the same name by their place", () => {
    const index = subcategoryIndex(lines);
    expect(index.children("dining").map((s) => subcategoryName(index, s))).toEqual(["Snacks (2)", "snacks  (1)"]);
    expect(index.children("food").map((s) => subcategoryName(index, s))).toEqual(["Groceries", "Coffee", "Old label"]);
  });

  it("select A4's lines as the engine's selectors do (brief 08's filters use this)", () => {
    const b = { ...budget(), transactions: fixture.cases.A4.transactions } as unknown as Budget;
    // The fixture writes Rust's selector (`detail`: all, plain or child); the desktop's one
    // selector leaves it out for all, and says `none` or the child's `id` (brief 03 wave 3).
    const short = (s: { detail?: string; subcategoryId?: string }): SubcategorySelector | undefined =>
      s.detail === "plain" ? { mode: "none" } : s.detail === "child" ? { mode: "id", id: s.subcategoryId ?? "" } : undefined;
    for (const want of expected.cases.A4.selectors) {
      const selector = want.selector as { categoryId: string; detail?: string; subcategoryId?: string };
      const found = b.transactions.flatMap((t) =>
        t.splits.flatMap((s, i) => (subcategoryMatches(b, t, s, selector.categoryId, short(selector)) ? [`${t.id}:${i}`] : [])),
      );
      expect(found, JSON.stringify(want.selector)).toEqual(want.lines);
    }
  });

  it("save a child only where it holds; keep a saved one as it was; a suggestion only while active", () => {
    const b = budget();
    const cash = { accountId: "cash", transferAccountId: null };
    expect(childToSave(b, cash, { categoryId: "food", subcategoryId: "sc-coffee" })).toBe("sc-coffee");
    // Another category's child, or none to have: nothing.
    expect(childToSave(b, cash, { categoryId: "dining", subcategoryId: "sc-coffee" })).toBeNull();
    expect(childToSave(b, cash, { categoryId: "card-payment", subcategoryId: "sc-coffee" })).toBeNull();
    // Archived: a payee's suggestion isn't written; the line's own stays until changed.
    expect(childToSave(b, cash, { categoryId: "food", subcategoryId: "sc-old" }, undefined, { activeOnly: true })).toBeNull();
    expect(childToSave(b, cash, { categoryId: "food", subcategoryId: "sc-old" }, { categoryId: "food", subcategoryId: "sc-old" })).toBe("sc-old");
    expect(childToSave(b, cash, { categoryId: "food", subcategoryId: "sc-gone" }, { categoryId: "food", subcategoryId: "sc-gone" })).toBe("sc-gone");
    expect(childToSave(b, cash, { categoryId: "food", subcategoryId: "sc-gone" }, { categoryId: "dining", subcategoryId: "sc-gone" })).toBeNull();
  });
});

describe("the category picker", () => {
  function picker(value: string | null, child: string | null = null, eligible = true) {
    const onChange = vi.fn();
    const onCreate = vi.fn();
    render(
      <CategoryPicker
        budget={budget()}
        value={value}
        onChange={vi.fn()}
        onCreate={onCreate}
        subcategories={{ value: child, eligible, onChange }}
        label="Category"
      />,
    );
    return { onChange, onCreate, field: screen.getByRole("combobox", { name: "Category" }) };
  }

  it("keeps the category a choice of its own and lists its active children once it's opened", () => {
    const { field, onChange } = picker(null);
    fireEvent.click(field);
    const food = screen.getByRole("option", { name: /^Food & Drinks/ });
    expect(food.textContent).toContain("2 subcategories");
    expect(screen.queryByRole("option", { name: opt(coffee) })).toBeNull();
    // Its own button opens it…
    const show = screen.getByRole("button", { name: "Show subcategories of Food & Drinks" });
    expect(show.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(show);
    expect(screen.getByRole("button", { name: "Hide subcategories of Food & Drinks" }).getAttribute("aria-expanded")).toBe("true");
    // …announcing each child by its whole path; the archived one isn't offered.
    expect(screen.getByRole("option", { name: opt(coffee) })).toBeTruthy();
    expect(screen.getByRole("option", { name: opt(subcategoryPath("Food & Drinks", "Groceries")) })).toBeTruthy();
    expect(screen.queryByRole("option", { name: /Old label/ })).toBeNull();
    fireEvent.click(screen.getByRole("option", { name: opt(coffee) }));
    expect(onChange).toHaveBeenLastCalledWith("food", "sc-coffee");
  });

  it("opens and closes a category's list with the arrow keys", () => {
    const { field } = picker(null);
    fireEvent.click(field);
    // Highlight Food & Drinks, then open it.
    const options = () => screen.getAllByRole("option");
    const at = options().findIndex((o) => /^Food & Drinks/.test(o.textContent ?? ""));
    for (let n = 0; n < at; n++) fireEvent.keyDown(field, { key: "ArrowDown" });
    fireEvent.keyDown(field, { key: "ArrowRight" });
    expect(screen.getByRole("option", { name: opt(coffee) })).toBeTruthy();
    // Still on the category: ← closes it again.
    expect(field.getAttribute("aria-activedescendant")).toBe(options()[at].id);
    fireEvent.keyDown(field, { key: "ArrowLeft" });
    expect(screen.queryByRole("option", { name: opt(coffee) })).toBeNull();
  });

  it("finds a child by its name or its path in one step, and still offers to create a category of that name", () => {
    const { field, onChange, onCreate } = picker(null);
    fireEvent.change(field, { target: { value: "coff" } });
    expect(screen.getByRole("option", { name: opt(coffee) })).toBeTruthy();
    fireEvent.change(field, { target: { value: "food & drinks › gro" } });
    expect(screen.getByRole("option", { name: opt(subcategoryPath("Food & Drinks", "Groceries")) })).toBeTruthy();
    fireEvent.change(field, { target: { value: "Lunch" } });
    expect(screen.getByRole("option", { name: opt(subcategoryPath("Dining Out", "Lunch")) })).toBeTruthy();
    // An exact child name is no category: creating one stays on offer.
    fireEvent.click(screen.getByRole("option", { name: /Create category/ }));
    expect(onCreate).toHaveBeenCalledWith("Lunch");
    expect(onChange).not.toHaveBeenCalled();
  });

  it("keeps the amounts in one column and the closed chevron unmirrored for the stylesheet to mirror (A6-F16, A6-F18)", () => {
    const { field } = picker(null);
    fireEvent.click(field);
    // Every row keeps room for the button that opens a category; a highlighted row is highlighted whole.
    expect(screen.getByRole("listbox").classList.contains("expands")).toBe(true);
    // One icon in either direction: right to left, the stylesheet mirrors chevron-right, so a
    // chevron-left there would be mirrored back to point right.
    const show = screen.getByRole("button", { name: "Show subcategories of Food & Drinks" });
    expect(show.querySelector(".lucide-chevron-right")).toBeTruthy();
    expect(show.querySelector(".lucide-chevron-left")).toBeNull();
    // A search lists rows without the buttons, so none keeps room for one.
    fireEvent.change(field, { target: { value: "coff" } });
    expect(screen.getByRole("listbox").classList.contains("expands")).toBe(false);
  });

  it("picking the category alone clears the child", () => {
    const { field, onChange } = picker("food", "sc-coffee");
    expect(field).toHaveProperty("value", coffee);
    // The whole path is the field's tooltip, for a field too narrow to show the child (A6-F17).
    expect(field.getAttribute("title")).toBe(coffee);
    fireEvent.change(field, { target: { value: "Food" } });
    fireEvent.click(screen.getByRole("option", { name: /^Food & Drinks/ }));
    expect(onChange).toHaveBeenLastCalledWith("food", null);
  });

  it("shows a saved archived child as chosen and archived, never offering it to another line", () => {
    const { field } = picker("food", "sc-old");
    expect(field).toHaveProperty("value", subcategoryPath("Food & Drinks", "Old label"));
    expect(field.getAttribute("title")).toContain("Archived");
    cleanup();
    const other = picker("food", "sc-coffee");
    fireEvent.change(other.field, { target: { value: "old" } });
    expect(screen.queryByRole("option", { name: /Old label/ })).toBeNull();
  });

  it("marks a saved child that no longer holds, with Clear", () => {
    const { onChange } = picker("dining", "sc-coffee");
    expect(screen.getByText("Subcategory unavailable")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Clear" }));
    expect(onChange).toHaveBeenLastCalledWith("dining", null);
  });

  it("offers no children where the line can't carry one", () => {
    const { field } = picker(null, null, false);
    fireEvent.change(field, { target: { value: "coff" } });
    expect(screen.queryByRole("option", { name: opt(coffee) })).toBeNull();
    expect(screen.queryByRole("button", { name: /Show subcategories/ })).toBeNull();
  });
});

/** Searched and chosen by pointer: the first option whose name starts so (a category comes
 * before its children). */
const pick = (field: HTMLElement, typed: string, option: string | RegExp) => {
  fireEvent.change(field, { target: { value: typed } });
  fireEvent.click(screen.getAllByRole("option", { name: typeof option === "string" ? opt(option) : option })[0]);
};

describe("the register's editor", () => {
  function inline(b = budget(), initial?: Transaction, accountId = "cash") {
    const onSave = vi.fn(async (_t: Transaction) => {});
    render(<TransactionEditor budget={b} accountId={accountId} initial={initial} onSave={onSave} onCancel={() => {}} onMore={vi.fn()} />);
    return { onSave, payee: screen.getByRole("combobox", { name: "Payee" }), category: () => screen.getByRole("combobox", { name: "Category" }) };
  }
  const save = async (onSave: ReturnType<typeof vi.fn>, another = false) => {
    fireEvent.click(screen.getByRole("button", { name: another ? "Save & add another" : "Save" }));
    await waitFor(() => expect(onSave).toHaveBeenCalled());
    return onSave.mock.calls.at(-1)![0] as Transaction;
  };

  it("writes the child chosen with its category, and a different category clears it", async () => {
    const { onSave, category } = inline();
    pick(category(), "coff", coffee);
    expect(category()).toHaveProperty("value", coffee);
    fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "40" } });
    expect((await save(onSave, true)).splits).toEqual([{ categoryId: "food", subcategoryId: "sc-coffee", amount: -4000 }]);
    // Save & add another starts the next one with neither.
    expect(category()).toHaveProperty("value", "");
    pick(category(), "coff", coffee);
    pick(category(), "Dining", /^Dining Out/);
    fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "9" } });
    expect((await save(onSave)).splits).toEqual([{ categoryId: "dining", amount: -900 }]);
  });

  it("writes a payee's suggested child while it's active, and a child chosen by hand survives a payee edit", async () => {
    const first = inline();
    pick(first.payee, "Corner", "Corner Cafe");
    await waitFor(() => expect(first.category()).toHaveProperty("value", coffee));
    fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "4" } });
    expect((await save(first.onSave)).splits[0]).toMatchObject({ categoryId: "food", subcategoryId: "sc-coffee" });
    cleanup();
    // Old Cafe's default is archived: its category comes, its child doesn't.
    const second = inline();
    pick(second.payee, "Old", "Old Cafe");
    await waitFor(() => expect(second.category()).toHaveProperty("value", "Food & Drinks"));
    cleanup();
    // B04: Groceries chosen by hand stays when the payee changes to one with a default.
    const third = inline();
    pick(third.category(), "groc", subcategoryPath("Food & Drinks", "Groceries"));
    pick(third.payee, "Corner", "Corner Cafe");
    expect(third.category()).toHaveProperty("value", subcategoryPath("Food & Drinks", "Groceries"));
    fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "4" } });
    expect((await save(third.onSave)).splits[0]).toMatchObject({ categoryId: "food", subcategoryId: "sc-groceries" });
  });

  it("A16: changing only the child is a change of its own, and keeps every other field of the line", async () => {
    const initial = tx({ splits: [{ id: "line-1", categoryId: "food", subcategoryId: "sc-coffee", amount: -4000, bankId: "b-1" } as never] });
    const { onSave, category } = inline(budget(), initial);
    expect(category()).toHaveProperty("value", coffee);
    pick(category(), "groc", subcategoryPath("Food & Drinks", "Groceries"));
    const saved = await save(onSave);
    expect(saved.splits).toEqual([{ id: "line-1", categoryId: "food", subcategoryId: "sc-groceries", amount: -4000, bankId: "b-1" }]);
    expect({ ...saved, splits: [] }).toMatchObject({ ...initial, splits: [] });
  });

  it("keeps a saved archived child as it is, and a split's remaining line keeps its own on collapse", async () => {
    const archived = inline(budget(), tx({ splits: [{ categoryId: "food", subcategoryId: "sc-old", amount: -4000 }] }));
    fireEvent.change(screen.getByLabelText("Memo"), { target: { value: "receipt" } });
    expect((await save(archived.onSave)).splits[0]).toMatchObject({ subcategoryId: "sc-old" });
    cleanup();
    const split = tx({
      amount: -5000,
      splits: [
        { id: "a", categoryId: "food", subcategoryId: "sc-groceries", amount: -4000 },
        { id: "b", categoryId: "food", subcategoryId: "sc-coffee", amount: -1000 },
      ],
    });
    const { onSave, category } = inline(budget(), split);
    fireEvent.click(screen.getByRole("button", { name: "Remove line 1" }));
    expect(category()).toHaveProperty("value", coffee);
    fireEvent.change(screen.getByLabelText("Outflow"), { target: { value: "10" } });
    expect((await save(onSave)).splits).toEqual([{ id: "b", categoryId: "food", subcategoryId: "sc-coffee", amount: -1000 }]);
  });

  it("offers no child on a tracking account's lines", () => {
    const b = budget();
    b.accounts.push({ id: "house", name: "House", kind: "tracking", openingBalance: 0, archived: false } as never);
    const { category } = inline(b, undefined, "cash");
    fireEvent.change(category(), { target: { value: "coff" } });
    expect(screen.getByRole("option", { name: opt(coffee) })).toBeTruthy();
    expect(subcategoryIndex(b).carries({ accountId: "house", transferAccountId: null })).toBe(false);
    expect(subcategoryIndex(b).carries({ accountId: "cash", transferAccountId: "house" })).toBe(true);
    expect(subcategoryIndex(b).carries({ accountId: "cash", transferAccountId: "card" })).toBe(false);
  });
});

describe("the full form and schedules", () => {
  it("writes split lines' children, and a split line's category change clears its own", async () => {
    const save = vi.fn();
    render(<TransactionForm budget={budget()} isNew close={() => {}} save={save} />);
    fireEvent.change(screen.getByLabelText("Amount (USD)"), { target: { value: "50" } });
    pick(screen.getByRole("combobox", { name: "Category 1" }), "groc", subcategoryPath("Food & Drinks", "Groceries"));
    fireEvent.click(screen.getByRole("button", { name: "Split transaction" }));
    fireEvent.change(screen.getByLabelText("Split amount 1"), { target: { value: "40" } });
    fireEvent.change(screen.getByLabelText("Split amount 2"), { target: { value: "10" } });
    pick(screen.getByRole("combobox", { name: "Category 2" }), "lun", subcategoryPath("Dining Out", "Lunch"));
    pick(screen.getByRole("combobox", { name: "Category 2" }), "coff", coffee);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Add transaction" })));
    expect(save).toHaveBeenCalled();
    const saved = save.mock.calls[0][0] as Transaction;
    expect(saved.splits.map((s) => [s.categoryId, s.subcategoryId ?? null, s.amount])).toEqual([
      ["food", "sc-groceries", -4000],
      ["food", "sc-coffee", -1000],
    ]);
  });

  it("A20: a schedule's label-only edit saves the child alone; another category leaves none", async () => {
    const schedule: Schedule = {
      id: "s1",
      frequency: "monthly",
      nextDate: "2026-11-05",
      anchorDate: "2026-11-05",
      paused: false,
      transaction: tx({ id: "s1-t" }),
    } as Schedule;
    const saved = vi.fn();
    render(<ScheduleDialog budget={budget()} schedule={schedule} save={saved} close={() => {}} />);
    const field = screen.getByRole("combobox", { name: "Category 1" });
    expect(field).toHaveProperty("value", coffee);
    pick(field, "groc", subcategoryPath("Food & Drinks", "Groceries"));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Save schedule" })));
    expect(saved).toHaveBeenCalledTimes(1);
    const label = (saved.mock.calls[0][0] as Schedule).transaction;
    expect(label.splits.map((s) => [s.categoryId, s.subcategoryId, s.amount])).toEqual([["food", "sc-groceries", -4000]]);
    expect({ ...label, splits: [] }).toMatchObject({ ...schedule.transaction, date: schedule.nextDate, splits: [] });
    cleanup();
    const again = vi.fn();
    render(<ScheduleDialog budget={budget()} schedule={schedule} save={again} close={() => {}} />);
    pick(screen.getByRole("combobox", { name: "Category 1" }), "Dining", /^Dining Out/);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Save schedule" })));
    const moved = (again.mock.calls[0][0] as Schedule).transaction.splits;
    expect(moved.map((s) => [s.categoryId, s.subcategoryId ?? null, s.amount])).toEqual([["dining", null, -4000]]);
  });
});

// A10's client paths (brief 03 wave 3): a saved line's category cleared or changed leaves no
// child behind, never a crossed pair; hiding the parent (A14's hiding re-tested) keeps every
// line's pair and its path, and an edit of such a line keeps it.
describe("A10 on the desktop's editors: clear, change parent and hide", () => {
  const saved = tx({ id: "saved", splits: [{ categoryId: "food", subcategoryId: "sc-coffee", amount: -4000 }] });
  const withSaved = () => ({ ...budget(), transactions: [saved] });
  const clear = (field: HTMLElement) => {
    fireEvent.change(field, { target: { value: "" } });
    fireEvent.blur(field);
  };
  function inline(b: Budget) {
    const onSave = vi.fn(async (_t: Transaction) => {});
    render(<TransactionEditor budget={b} accountId="cash" initial={saved} onSave={onSave} onCancel={() => {}} onMore={vi.fn()} />);
    return { onSave, category: () => screen.getByRole("combobox", { name: "Category" }) };
  }
  const saveRow = async (onSave: ReturnType<typeof vi.fn>) => {
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSave).toHaveBeenCalled());
    return onSave.mock.calls.at(-1)![0] as Transaction;
  };

  it("clearing a saved line's category in the row drops its child", async () => {
    const { onSave, category } = inline(withSaved());
    expect(category()).toHaveProperty("value", coffee);
    clear(category());
    const line = (await saveRow(onSave)).splits[0];
    expect(line).toMatchObject({ categoryId: null, amount: -4000 });
    expect(line).not.toHaveProperty("subcategoryId");
  });

  it("another parent in the row or the form leaves no child, never the old one under it", async () => {
    let row = inline(withSaved());
    pick(row.category(), "Dining", /^Dining Out/);
    expect((await saveRow(row.onSave)).splits).toEqual([{ categoryId: "dining", amount: -4000 }]);
    cleanup();
    // Another parent's child, chosen in one step: that child, never Coffee under Dining.
    row = inline(withSaved());
    pick(row.category(), "lun", subcategoryPath("Dining Out", "Lunch"));
    expect((await saveRow(row.onSave)).splits).toEqual([{ categoryId: "dining", subcategoryId: "sc-lunch", amount: -4000 }]);
    cleanup();
    const save = vi.fn();
    render(<TransactionForm budget={withSaved()} initial={saved} close={() => {}} save={save} />);
    pick(screen.getByRole("combobox", { name: "Category 1" }), "Dining", /^Dining Out/);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Update transaction" })));
    const line = (save.mock.calls[0][0] as Transaction).splits[0];
    expect(line).toMatchObject({ categoryId: "dining" });
    expect(line.subcategoryId ?? null).toBeNull();
  });

  it("hiding the parent keeps every line's pair and path; editing such a line keeps its child", async () => {
    const before = withSaved();
    const hidden = produce(before, (d) => setHidden(d, ["food"], true));
    expect(hidden.categories.find((c) => c.id === "food")!.hidden).toBe(true);
    // A flag only: history, definitions and money stay as they were.
    expect(hidden.transactions).toEqual(before.transactions);
    expect(hidden.subcategories).toEqual(before.subcategories);
    expect(hidden.assignments).toEqual(before.assignments);
    expect(lineCategoryName(hidden, saved, saved.splits[0])).toBe(coffee);
    const { onSave, category } = inline(hidden);
    expect(category()).toHaveProperty("value", coffee);
    fireEvent.change(screen.getByLabelText("Memo"), { target: { value: "kept" } });
    expect((await saveRow(onSave)).splits[0]).toMatchObject({ categoryId: "food", subcategoryId: "sc-coffee" });
  });
});

describe("bulk categorizing", () => {
  it("sends the child with its category, only when every entry chosen can take one", () => {
    const onRun = vi.fn();
    const props = { budget: budget(), count: 2, needsApproval: false, onRun, onDelete: () => {}, onClear: () => {} };
    render(<BulkBar {...props} subcategories />);
    fireEvent.click(screen.getByRole("button", { name: "Categorize" }));
    pick(screen.getByRole("combobox", { name: "Category for selected" }), "coff", coffee);
    expect(onRun).toHaveBeenLastCalledWith("category", "food", expect.any(String), "sc-coffee");
    cleanup();
    render(<BulkBar {...props} />);
    fireEvent.click(screen.getByRole("button", { name: "Categorize" }));
    fireEvent.change(screen.getByRole("combobox", { name: "Category for selected" }), { target: { value: "coff" } });
    expect(screen.queryByRole("option", { name: opt(coffee) })).toBeNull();
  });
});

describe("managing a category's subcategories", () => {
  function manager(b = budget(), category = "food") {
    const actions: Record<string, unknown>[] = [];
    let fail: string | null = null;
    vi.spyOn(api, "action").mockImplementation(async (budget, action) => {
      actions.push(action as Record<string, unknown>);
      if (fail) throw new Error(fail);
      return budget;
    });
    const transform = vi.fn(async (fn: (b: Budget) => Promise<Budget>) => void (await fn(b)));
    const onSaved = vi.fn();
    render(<SubcategoryManager budget={b} category={b.categories.find((c) => c.id === category)!} transform={transform} onSaved={onSaved} />);
    return { actions, onSaved, failWith: (message: string | null) => (fail = message) };
  }

  it("lists active children in their order and archived ones behind a disclosure", () => {
    manager();
    const active = screen.getByRole("list", { name: "Subcategories of Food & Drinks" });
    expect(within(active).getAllByRole("listitem").map((li) => li.textContent)).toEqual(["Groceries", "Coffee"]);
    expect(screen.getByText("1 archived")).toBeTruthy();
    const archived = screen.getByRole("list", { name: "Archived subcategories of Food & Drinks", hidden: true });
    expect(within(archived).getByRole("button", { name: "Restore Old label", hidden: true })).toBeTruthy();
    expect(screen.getByText(/Every subcategory spends from Food & Drinks/)).toBeTruthy();
  });

  it("adds one with an id kept for a retry, renames, archives and restores", async () => {
    const { actions, onSaved, failWith } = manager();
    const field = screen.getByRole("textbox", { name: "New subcategory of Food & Drinks" });
    fireEvent.change(field, { target: { value: "  Snacks " } });
    failWith("Couldn't save");
    await act(async () => fireEvent.submit(field.closest("form")!));
    expect(screen.getByRole("alert").textContent).toContain("Couldn't save");
    failWith(null);
    await act(async () => fireEvent.submit(field.closest("form")!));
    expect(actions[0]).toMatchObject({ type: "createSubcategory", categoryId: "food", name: "Snacks" });
    expect(String(actions[0].id)).toMatch(/^sc-./);
    // The retry is the same subcategory, not a second one.
    expect(actions[1].id).toBe(actions[0].id);
    expect(field).toHaveProperty("value", "");
    expect(onSaved).toHaveBeenCalledWith("Added Snacks to Food & Drinks.");

    fireEvent.click(screen.getByRole("button", { name: "Rename Coffee" }));
    const rename = screen.getByRole("textbox", { name: "Rename Coffee" });
    fireEvent.change(rename, { target: { value: "Cafés" } });
    await act(async () => fireEvent.submit(rename.closest("form")!));
    expect(actions[2]).toEqual({ type: "renameSubcategory", id: "sc-coffee", name: "Cafés" });

    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Archive Groceries" })));
    expect(actions[3]).toEqual({ type: "setSubcategoryArchived", id: "sc-groceries", archived: true });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Restore Old label", hidden: true })));
    expect(actions[4]).toEqual({ type: "setSubcategoryArchived", id: "sc-old", archived: false });
  });

  it("opens Learn's subcategories lesson from Learn more", () => {
    manager();
    const opened: GuideOpen[] = [];
    const stop = onGuideOpen((detail) => opened.push(detail));
    fireEvent.click(screen.getByRole("button", { name: "Learn more" }));
    stop();
    expect(opened).toEqual([{ open: "learn", lesson: "subcategories", glossary: false }]);
  });

  it("shows nothing for a category that can't have any", () => {
    manager(budget(), "card-payment");
    expect(screen.queryByRole("heading", { name: "Subcategories" })).toBeNull();
  });
});
