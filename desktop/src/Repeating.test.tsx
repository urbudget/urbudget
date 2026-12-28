import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const found = vi.hoisted(() => ({ read: vi.fn() }));
vi.mock("./bridge", async (original) => {
  const real = await original<typeof import("./bridge")>();
  return { ...real, api: { ...real.api, engineRead: (b: unknown, method: string, params: unknown, signal: unknown) =>
    method === "repeatingPayments" ? found.read(params) : (real.api.engineRead as (...args: unknown[]) => unknown)(b, method, params, signal) } };
});
import { demoBudget } from "./demo.fixture";
import { ScheduleDialog } from "./forms";
import { formatDate, money } from "./format";
import { RepeatingPayments, scheduleOf, type RepeatingPayment } from "./Repeating";
import { forgetPages } from "./ui";

const payment = (over: Partial<RepeatingPayment>): RepeatingPayment => ({
  key: "k", payee: "Films", accountId: "checking", accountName: "Checking", categoryId: "bills", categoryName: "Bills & utilities", subcategoryId: null,
  amount: 1299, frequency: "monthly", nextDate: "2999-01-05", anchorDate: "2999-01-05", lastDate: "2998-12-05", count: 6, previousAmount: null, monthly: 1299, transactionId: "t", ...over,
});
beforeEach(() => { localStorage.clear(); forgetPages(); found.read.mockReset(); });
afterEach(cleanup);
const section = () => screen.findByRole("region", { name: "Found in your transactions" });

it("lists what repeats with no schedule, the price it was, and hides one for good with Not now", async () => {
  const all = [payment({ key: "a", previousAmount: 999 }), ...["b", "c", "d"].map((key) => payment({ key, payee: `Payee ${key}` }))];
  found.read.mockImplementation(async (p: { dismissed: string[] }) => ({ found: all.filter((x) => !p.dismissed.includes(x.key)), monthlyTotal: 0 }));
  const view = render(<RepeatingPayments budget={demoBudget()} onSchedule={vi.fn()} />);
  const rows = () => within(screen.getByRole("region", { name: "Found in your transactions" })).getAllByRole("listitem");
  await section();
  expect(rows()).toHaveLength(3);
  expect(rows()[0].textContent).toContain(`FilmsMonthly · next ${formatDate("2999-01-05")}${money(-1299)}Was ${money(-999)}`);
  fireEvent.click(screen.getByRole("button", { name: "Show all 4" }));
  expect(rows()).toHaveLength(4);
  fireEvent.click(within(rows()[0]).getByRole("button", { name: "Not now" }));
  expect(rows()[0].textContent).toContain("Payee b");
  await waitFor(() => expect(found.read).toHaveBeenLastCalledWith(expect.objectContaining({ dismissed: ["a"] })));
  // Kept for the next time the list opens.
  view.unmount();
  forgetPages();
  render(<RepeatingPayments budget={demoBudget()} onSchedule={vi.fn()} />);
  await section();
  expect(rows()).toHaveLength(3);
  expect(screen.queryByText("Films")).toBeNull();
});

it("shows only an account's own in its list, and nothing when there are none or the engine can't say", async () => {
  found.read.mockResolvedValue({ found: [payment({ key: "a" }), payment({ key: "b", accountId: "credit", payee: "Music" })], monthlyTotal: 0 });
  const view = render(<RepeatingPayments budget={demoBudget()} accountId="credit" onSchedule={vi.fn()} />);
  expect(within(await section()).getAllByRole("listitem")).toHaveLength(1);
  expect(screen.getByText("Music")).toBeTruthy();
  view.unmount();
  forgetPages();
  found.read.mockRejectedValue(new Error("Unknown method"));
  render(<RepeatingPayments budget={demoBudget()} onSchedule={vi.fn()} />);
  await waitFor(() => expect(found.read).toHaveBeenCalledTimes(2));
  expect(screen.queryByRole("region", { name: "Found in your transactions" })).toBeNull();
  expect(screen.queryByRole("alert")).toBeNull();
});

it("Schedule fills in the app's own schedule form, for the person to save", async () => {
  found.read.mockResolvedValue({ found: [payment({ frequency: "yearly", nextDate: "2999-02-28", anchorDate: "2999-01-31" })], monthlyTotal: 0 });
  const onSchedule = vi.fn();
  render(<RepeatingPayments budget={demoBudget()} onSchedule={onSchedule} />);
  fireEvent.click(within(await section()).getByRole("button", { name: "Schedule" }));
  const start = onSchedule.mock.calls[0][0];
  expect(start).toEqual({ ...scheduleOf(payment({ frequency: "yearly", nextDate: "2999-02-28", anchorDate: "2999-01-31" })), transaction: { ...scheduleOf(payment({ nextDate: "2999-02-28" })).transaction, id: expect.any(String) } });
  cleanup();
  const save = vi.fn();
  const close = vi.fn();
  render(<ScheduleDialog budget={demoBudget()} start={start} save={save} close={close} />);
  expect((screen.getByRole("combobox", { name: "Payee" }) as HTMLInputElement).value).toBe("Films");
  expect((screen.getByRole("combobox", { name: "Repeat frequency" }) as HTMLSelectElement).value).toBe("yearly");
  // Filled in, but nothing typed: it closes without asking.
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(close).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getByRole("button", { name: "Save schedule" }));
  await waitFor(() => expect(save).toHaveBeenCalled());
  expect(save.mock.calls[0][0]).toMatchObject({
    nextDate: "2999-02-28", anchorDate: "2999-01-31", frequency: "yearly", paused: false,
    transaction: { payee: "Films", accountId: "checking", amount: -1299, splits: [{ categoryId: "bills", amount: -1299 }] },
  });
});
