import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TargetFields, type TargetFieldValues, type TargetOpening } from "./TargetFields";
import { engineRead } from "./testEngine";
import { categoryState } from "./CategoryRow";
import type { Category } from "./types";
import { demoBudget } from "./demo.fixture";
import { engineRow } from "./summary.fixture";

afterEach(cleanup);

/** What an editor opens on for a category with `goal` in October 2026, as the engine reads it (`targetFields`). */
const opening = (goal: Record<string, unknown> | null) => {
  const c: Category = { id: "c", name: "Goal", group: "Goals", target: 10000, ...(goal ? { goal } : {}) };
  return engineRead<TargetOpening>({ ...demoBudget(), categories: [c] }, "targetFields", { categoryId: "c", month: "2026-10" });
};
/** The fields an editor opens on `goal` in October 2026, as the engine reads them, and those fields with `values` changed. */
const opened = async (goal: Record<string, unknown> | null, values: Partial<TargetFieldValues> = {}) => ({ ...(await opening(goal)).fields, ...values });
/** TargetFields over `fields` (as opened, unless given), with what its changes and snooze send. */
function fieldsOf(fields: TargetFieldValues, more: Partial<Parameters<typeof TargetFields>[0]> = {}) {
  const onChange = vi.fn();
  const onSnooze = vi.fn();
  const view = render(<TargetFields fields={fields} opened={fields} onChange={onChange} snoozed={false} onSnooze={onSnooze} {...more} />);
  return { onChange, onSnooze, view };
}

// The goal saved from these fields is the engine's (target_changes/form.rs, shared/fixtures/target-form.json).
describe("target fields and monthly progress", () => {
  it("starts the timing afresh when another cadence is chosen", async () => {
    const { onChange } = fieldsOf(await opened({ goal_type: "NEED", goal_cadence: 13, goal_cadence_frequency: 3, goal_target_date: "2026-12-31" }));
    fireEvent.change(screen.getByLabelText("Target cadence"), { target: { value: "2" } });
    expect(onChange.mock.calls[0][0]).toMatchObject({ cadence: 2, interval: 1, monthDay: 0 });
  });
  it("picks a monthly target's due day, the last day unless one is chosen", async () => {
    const monthly = await opened({ goal_type: "NEED", goal_cadence: 1, goal_cadence_frequency: 1 });
    const { onChange, view } = fieldsOf(monthly);
    const day = screen.getByLabelText("Target due day") as HTMLSelectElement;
    expect(day.value).toBe("0");
    expect(screen.getByRole("option", { name: "Last day of the month" })).toBeTruthy();
    fireEvent.change(day, { target: { value: "15" } });
    expect(onChange.mock.calls[0][0]).toMatchObject({ monthDay: 15 });
    const props = { opened: monthly, onChange, snoozed: false, onSnooze: vi.fn() };
    view.rerender(<TargetFields fields={{ ...monthly, monthDay: 31 }} {...props} />);
    expect((screen.getByLabelText("Target due day") as HTMLSelectElement).value).toBe("31");
    expect(screen.getByText("In shorter months, it's due on the last day.")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Target due day"), { target: { value: "0" } });
    expect(onChange.mock.calls[1][0].monthDay).toBe(0);
    // Only a plain monthly target has one: every other month, weekly or yearly ones are due by a date or weekday.
    for (const other of [{ ...monthly, interval: 2 }, { ...monthly, cadence: 2 }, { ...monthly, cadence: 13 }, { ...monthly, behaviour: "TBD" as const }]) {
      view.rerender(<TargetFields fields={other} {...props} />);
      expect(screen.queryByLabelText("Target due day")).toBeNull();
    }
  });
  it("shows a due day, not a date, for an interval of 0, as the engine reads it", async () => {
    fieldsOf(await opened({ goal_type: "NEED", goal_cadence: 1, goal_cadence_frequency: 0, goal_day: 12 }));
    expect((screen.getByLabelText("Target due day") as HTMLSelectElement).value).toBe("12");
    expect(screen.queryByLabelText("Target due date")).toBeNull();
  });
  it("keeps the timing when only switching refill behavior, and starts it afresh for another kind", async () => {
    const yearly = await opened({ goal_type: "NEED", goal_cadence: 13, goal_target_date: "2027-01-31" });
    const { onChange, view } = fieldsOf(yearly);
    fireEvent.change(screen.getByLabelText("Target behavior"), { target: { value: "refill" } });
    expect(onChange.mock.calls[0][0]).toEqual({ ...yearly, behaviour: "refill" });
    view.unmount();
    const balance = await opened({ goal_type: "TB" });
    const next = fieldsOf(balance);
    fireEvent.change(screen.getByLabelText("Target behavior"), { target: { value: "set" } });
    expect(next.onChange.mock.calls[0][0]).toEqual({ ...balance, behaviour: "set", cadence: 1, interval: 1, monthDay: 0 });
  });
  it("offers an imported kind only to a target that has it", async () => {
    fieldsOf(await opened({ goal_type: "MF" }));
    expect(screen.getByRole("option", { name: "Monthly funding (imported target)" })).toBeTruthy();
    expect(screen.queryByRole("option", { name: "Monthly debt payment" })).toBeNull();
  });
  // A row's status, what it still needs and what it needs eventually are the engine's (engine.rs),
  // and whether its target is snoozed in the month.
  it("keeps a snoozed target's state snoozed, with no progress", () => {
    const row = engineRow({ id: "c", assigned: 2500, available: 2500, needed: 3500, upcoming: 6000, availableIndicator: "scheduled", status: "underfunded",
      stillNeeded: 3500, hasTarget: true, snoozed: true, targetProgress: 25 });
    expect(categoryState(row)).toMatchObject({ status: "underfunded", needed: 3500, eventually: 0, snoozed: true, progress: null });
  });
});

describe("target snooze controls", () => {
  it.each(["NEED", "TB", "TBD", "MF", "DEBT"])("offers a nonpayment %s target's snooze only in the current month", async (type) => {
    const fields = await opened({ goal_type: type, goal_snoozed_at: "2026-09-01" });
    const { onSnooze, view } = fieldsOf(fields, { month: "2026-10", currentMonth: "2026-10" });
    // Snoozed in September: not this month, as the engine opens it.
    expect((await opening({ goal_type: type, goal_snoozed_at: "2026-09-01" })).snoozed).toBe(false);
    const control = screen.getByRole("checkbox", { name: "Snooze target this month" });
    expect((control as HTMLInputElement).checked).toBe(false);
    fireEvent.click(control);
    expect(onSnooze).toHaveBeenLastCalledWith(true);
    view.rerender(<TargetFields fields={fields} opened={fields} onChange={vi.fn()} snoozed onSnooze={onSnooze} month="2026-10" currentMonth="2026-10" />);
    fireEvent.click(screen.getByRole("checkbox", { name: "Snooze target this month" }));
    expect(onSnooze).toHaveBeenLastCalledWith(false);
  });

  it.each(["2026-09", "2026-11"])("has no snooze switch while editing a target in %s", async (month) => {
    fieldsOf(await opened({ goal_type: "NEED", goal_snoozed_at: "2026-09-01" }), { month, currentMonth: "2026-10" });
    expect(screen.queryByLabelText(/Snooze target/)).toBeNull();
  });

  it("does not offer snooze for a credit-card payment category", async () => {
    fieldsOf(await opened({ goal_type: "MF", goal_snoozed_at: "2026-09-01" }), { month: "2026-10", currentMonth: "2026-10", paymentCategory: true });
    expect(screen.queryByLabelText(/Snooze target/)).toBeNull();
  });
});
