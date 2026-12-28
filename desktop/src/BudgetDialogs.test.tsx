import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { ManageBudgetsDialog, NewBudgetDialog } from "./BudgetDialogs";
import { api, libraryCall } from "./bridge";
import { demoBudget } from "./demo.fixture";
import { ToastProvider } from "./ui";

vi.mock("./bridge", async () => {
  const { templatesFixture } = await import("./budgetTemplates.fixture");
  return { libraryCall: vi.fn(), api: { createBudget: vi.fn(), listBudgets: vi.fn(), libraryAction: vi.fn(), emptyTrash: vi.fn(), budgetTemplates: vi.fn(async () => templatesFixture()) } };
});
afterEach(() => { cleanup(); vi.clearAllMocks(); });

it("can open another budget without offering a summary-dependent new budget action", async () => {
  vi.mocked(api.listBudgets).mockResolvedValue([{ id: "other", name: "Other budget", currency: "USD", path: "/other.sqlite3", current: false, missing: false, lastOpened: null }]);
  const open = vi.fn().mockResolvedValue(undefined);
  const close = vi.fn();
  render(<ManageBudgetsDialog open={open} close={close} />);
  fireEvent.click(await screen.findByRole("button", { name: "Open" }));
  await waitFor(() => expect(open).toHaveBeenCalledWith("other"));
  expect(screen.queryByRole("button", { name: "New budget…" })).toBeNull();
  expect(close).toHaveBeenCalled();
});

it("asks for the previous secret only for the local copy and clears it on cancel", async () => {
  vi.mocked(api.listBudgets).mockResolvedValue([{ id: "withdrawn-copy", accountId: "member", scope: "local",
    lifecycle: "recovery", previousKey: true, name: "Recovered local changes", currency: "", path: "",
    current: false, missing: false, lastOpened: null }]);
  const action = vi.mocked(api.libraryAction).mockRejectedValueOnce(new Error("Wrong passphrase"));
  render(<ManageBudgetsDialog open={vi.fn()} close={vi.fn()} />);
  const button = () => screen.findByRole("button", { name: "Recover as a copy" });
  const field = () => screen.getByLabelText(/Enter the previous sync passphrase/);
  fireEvent.click(await button());
  expect(action).not.toHaveBeenCalled();
  fireEvent.change(field(), { target: { value: "cancelled" } });
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  fireEvent.click(await button());
  expect((field() as HTMLInputElement).value).toBe("");
  fireEvent.change(field(), { target: { value: "old phrase" } });
  fireEvent.click(await button());
  await waitFor(() => expect(action).toHaveBeenCalledWith("recover", "withdrawn-copy", "old phrase"));
  await waitFor(() => expect((field() as HTMLInputElement).value).toBe(""));
});

it("opens the already-created budget on retry after switching failed", async () => {
  vi.mocked(api.createBudget).mockResolvedValue("created-budget");
  const open = vi.fn().mockRejectedValueOnce(new Error("Save the current budget first")).mockResolvedValue(undefined);
  const close = vi.fn();
  render(<NewBudgetDialog current={{ budget: demoBudget(), freshStart: vi.fn() }} open={open} close={close} />);
  fireEvent.change(screen.getByRole("textbox", { name: "Budget name" }), { target: { value: "New plan" } });
  fireEvent.click(screen.getByRole("button", { name: "Create budget" }));
  await screen.findByText(/Save the current budget first/);
  fireEvent.click(screen.getByRole("button", { name: /Create budget|Open created budget/ }));
  await waitFor(() => expect(close).toHaveBeenCalled());
  expect(api.createBudget).toHaveBeenCalledTimes(1);
  expect(open).toHaveBeenNthCalledWith(1, "created-budget");
  expect(open).toHaveBeenNthCalledWith(2, "created-budget");
});

it("makes a new budget from the template chosen, in the names the engine gave", async () => {
  vi.mocked(api.createBudget).mockResolvedValue("student-budget");
  const open = vi.fn().mockResolvedValue(undefined);
  render(<NewBudgetDialog open={open} close={vi.fn()} />);
  fireEvent.change(screen.getByRole("textbox", { name: "Budget name" }), { target: { value: "Uni" } });
  const select = await screen.findByRole("combobox", { name: "Categories" });
  expect(screen.queryByRole("option", { name: "No categories" })).toBeNull();
  fireEvent.change(select, { target: { value: "student" } });
  expect(screen.getByText("School, Living, Fun, Savings · 11 categories")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Create budget" }));
  await waitFor(() => expect(open).toHaveBeenCalledWith("student-budget"));
  const made = vi.mocked(api.createBudget).mock.calls[0][0];
  expect(made.groupOrder).toEqual(["School", "Living", "Fun", "Savings"]);
  expect(made.categories.map((c) => c.name)).toContain("Tuition");
});

it("makes a fresh start through the engine, in the open budget's currency and formats", async () => {
  const freshStart = vi.fn(async () => "fresh-budget");
  const open = vi.fn(async () => {});
  render(<NewBudgetDialog current={{ budget: demoBudget(), freshStart }} open={open} close={vi.fn()} />);
  fireEvent.change(screen.getByRole("textbox", { name: "Budget name" }), { target: { value: " Fresh plan " } });
  fireEvent.click(screen.getByRole("radio", { name: /Start over from/ }));
  // It keeps the open budget's currency and formats: nothing to choose there.
  expect(screen.queryByRole("combobox", { name: "Currency" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Create budget" }));
  await waitFor(() => expect(open).toHaveBeenCalledWith("fresh-budget"));
  expect(freshStart).toHaveBeenCalledWith("Fresh plan", false);
  expect(api.createBudget).not.toHaveBeenCalled();
});

it("keeps a fresh start on this device when asked", async () => {
  const freshStart = vi.fn(async () => "fresh-budget");
  const open = vi.fn(async () => {});
  render(<NewBudgetDialog current={{ budget: demoBudget(), freshStart }} open={open} close={vi.fn()} />);
  fireEvent.change(screen.getByRole("textbox", { name: "Budget name" }), { target: { value: "Fresh plan" } });
  fireEvent.click(screen.getByRole("radio", { name: /Start over from/ }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Keep this budget only on this device" }));
  fireEvent.click(screen.getByRole("button", { name: "Create budget" }));
  await waitFor(() => expect(open).toHaveBeenCalledWith("fresh-budget"));
  expect(freshStart).toHaveBeenCalledWith("Fresh plan", true);
});

it("leaves a cancelled deletion to sync without offering a restore or review", async () => {
  const entry = {id: "changed", name: "Changed budget", currency: "USD", path: "/changed.sqlite3", current: false, missing: false, lastOpened: null, lifecycle: "trashed", status: "waiting", scope: "account"} as const;
  vi.mocked(api.listBudgets).mockResolvedValue([entry]);
  render(<ManageBudgetsDialog open={vi.fn()} close={vi.fn()} />);
  expect(await screen.findByText("Waiting to sync")).toBeTruthy();
  expect(screen.queryByRole("button", {name: /review|restore/i})).toBeNull();
  expect(api.libraryAction).not.toHaveBeenCalled();
});
it("makes the budget itself and leaves the walkthrough to the budget's own page", async () => {
  localStorage.clear();
  const open = vi.fn(async () => {});
  render(<NewBudgetDialog open={open} close={vi.fn()} />);
  // Three ways to start with no budget open, the template first; the walkthrough isn't one of them.
  expect(screen.getAllByRole("radio").map((r) => (r as HTMLInputElement).value)).toEqual(["template", "blank"]);
  expect((screen.getByRole("radio", { name: /Categories from a template/ }) as HTMLInputElement).checked).toBe(true);
  expect(screen.queryByRole("radio", { name: /step by step/ })).toBeNull();
  expect(screen.queryByRole("button", { name: "Continue setup" })).toBeNull();
  fireEvent.change(screen.getByRole("textbox", { name: "Budget name" }), { target: { value: "Business" } });
  fireEvent.click(screen.getByRole("button", { name: "Create budget" }));
  await waitFor(() => expect(open).toHaveBeenCalledOnce());
  // No mark is written for it: it's taken in when it opens, by what it still needs (SetupCard).
  expect(Object.keys(localStorage).filter((key) => key.startsWith("lb:setup:"))).toEqual([]);
});

it("starts from the device's currency and formats when no budget is open", () => {
  const languages = vi.spyOn(navigator, "languages", "get").mockReturnValue(["en-US"]);
  render(<NewBudgetDialog open={vi.fn()} close={vi.fn()} />);
  expect((screen.getByRole("combobox", { name: "Currency" }) as HTMLInputElement).value).toContain("USD");
  expect((screen.getByLabelText("Date format") as HTMLSelectElement).value).toBe("mdy");
  languages.mockRestore();
});

it("marks a fresh start as set up, so it's never offered the walkthrough", async () => {
  localStorage.clear();
  const budget = demoBudget();
  render(<NewBudgetDialog current={{ budget, freshStart: vi.fn(async () => "fresh-id") }} open={vi.fn(async () => {})} close={vi.fn()} />);
  // With a budget open the dialog keeps its currency and formats.
  expect((screen.getByRole("combobox", { name: "Currency" }) as HTMLInputElement).value).toContain(budget.currency);
  fireEvent.change(screen.getByRole("textbox", { name: "Budget name" }), { target: { value: "Fresh plan" } });
  fireEvent.click(screen.getByRole("radio", { name: /Start over from/ }));
  fireEvent.click(screen.getByRole("button", { name: "Create budget" }));
  await waitFor(() => expect(localStorage.getItem("lb:setup:fresh-id")).toBe(JSON.stringify({ card: false })));
});

it("opens the exact recovered copy even when another budget has its name", async () => {
  const source = { id:"protected", name:"Family", currency:"USD", path:"", current:false, missing:false,
    lastOpened:null, lifecycle:"recovery" as const, scope:"local" as const };
  const recovered = { ...source, lifecycle:"active" as const, id:"copy-2", recoveryCopy:true };
  const other = { ...recovered, id:"copy-1" };
  vi.mocked(api.listBudgets).mockResolvedValue([source, other]);
  vi.mocked(libraryCall).mockResolvedValue([]);
  vi.mocked(api.libraryAction).mockResolvedValue({ active:null, recoveredId:recovered.id,
    library:{ activeId:null, version:"next", entries:[other, recovered] } });
  const open = vi.fn().mockResolvedValue(undefined);
  render(<ManageBudgetsDialog open={open} close={vi.fn()} />);
  fireEvent.click(await screen.findByRole("button", {name:"Recover as a copy"}));
  fireEvent.click(await screen.findByRole("button", {name:"Open recovered copy"}));
  expect(libraryCall).toHaveBeenCalledWith("editor_recovery", {budgetId:"copy-2"});
  expect(open).toHaveBeenCalledExactlyOnceWith("copy-2");
});

it("reviews only the chosen copy and allows cancelling a draft discard", async () => {
  const copy = {id:"kept", name:"Family", path:"/copy", currency:"USD", current:false,
    lastOpened:null, missing:false, recoveryCopy:true, copyLabel:"Recovered copy 2", lifecycle:"active" as const};
  vi.mocked(api.listBudgets).mockResolvedValue([copy]);
  const draft = {editorId:"e", epoch:"3", budgetId:"kept", review:{canResume:true, summary:"Coffee -0.08 USD", revision:"rev"}};
  vi.mocked(libraryCall).mockResolvedValueOnce([draft, {...draft, budgetId:"other", review:{summary:"Other account"}}]);
  render(<ManageBudgetsDialog open={vi.fn()} close={vi.fn()} />);
  fireEvent.click(await screen.findByRole("button", {name:"Recover unfinished edits"}));
  await screen.findByText("Coffee -0.08 USD");
  expect(screen.queryByText("Other account")).toBeNull();
  fireEvent.click(screen.getByRole("button", {name:"Discard these edits"}));
  fireEvent.click(screen.getByRole("button", {name:"Cancel"}));
  expect(libraryCall).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getByRole("button", {name:"Save purchase in private copy"}));
  await waitFor(() => expect(libraryCall).toHaveBeenCalledWith("editor_resume",
    {budgetId:"kept", id:"e", epoch:"3", revision:"rev"}));
});

it("deletes a budget in Trash for good once asked, and empties what Trash holds on this device", async () => {
  const row = (id: string, more: object) => ({ id, name: id, currency: "USD", path: `/${id}.sqlite3`, current: false, missing: false, lastOpened: null, group: "trash" as const, groupTitle: "Trash", lifecycle: "trashed" as const, scope: "local" as const, ...more });
  const rows = [
    { ...row("Everyday", {}), group: "mine" as const, groupTitle: "Mine", lifecycle: "active" as const },
    row("Old", {}), row("Older", {}), row("Shared away", { scope: "account" }),
  ];
  vi.mocked(api.listBudgets).mockResolvedValue(rows);
  vi.mocked(api.libraryAction).mockResolvedValue({ library: { entries: rows.filter((r) => r.id !== "Old") } as never, active: null });
  vi.mocked(api.emptyTrash).mockResolvedValue({ library: { entries: rows.slice(0, 1) } as never, active: null, deleted: 1, failed: [] });
  render(<ToastProvider><ManageBudgetsDialog open={vi.fn()} close={vi.fn()} /></ToastProvider>);
  // One in the account stays until its deletion has synced: it isn't offered there, nor on a live one.
  expect(await screen.findAllByRole("button", { name: "Delete permanently" })).toHaveLength(2);
  fireEvent.click(screen.getAllByRole("button", { name: "Delete permanently" })[0]);
  expect(screen.getByText("Delete Old permanently?")).toBeTruthy();
  expect(screen.getByText("It's deleted from this device with its backups and assistant chats. This can't be undone.")).toBeTruthy();
  expect(api.libraryAction).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Delete permanently" }));
  await waitFor(() => expect(api.libraryAction).toHaveBeenCalledWith("purge", "Old"));
  fireEvent.click(await screen.findByRole("button", { name: "Empty Trash" }));
  expect(screen.getByText("1 budget is deleted from this device with its backups and assistant chats. This can't be undone.")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(api.emptyTrash).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Empty Trash" }));
  fireEvent.click(screen.getByRole("button", { name: "Empty Trash" }));
  expect(await screen.findByText("1 budget deleted")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Empty Trash" })).toBeNull();
});
