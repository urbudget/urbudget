import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { produce } from "immer";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Budget, Category } from "./types";
import type { ForecastTreatment } from "./forecastTreatment";

// The engine's read for a monthly 500.00 target in "Savings": Automatic counts it as set aside.
const base: ForecastTreatment = {
  categoryId: "trip", eligible: true, shape: "monthly", monthly: 50000, automatic: "setAside", automaticReason: "savingsGroup",
  effective: "setAside", contribution: 0, oneOff: 0, stale: false, offer: true, suggested: 0, everyday: 0, everydayTyped: false, historyMonths: 0,
  options: [
    { treatment: "automatic", contribution: 0, suggested: 0, delta: 0 },
    { treatment: "everyday", contribution: 50000, suggested: 50000, delta: 50000 },
    { treatment: "setAside", contribution: 0, suggested: 0, delta: 0 },
  ],
};
let reads: ForecastTreatment[] = [];
vi.mock("./bridge", () => ({
  api: {
    forecastTreatment: vi.fn(async () => reads.shift() ?? base),
    action: vi.fn(async (b: Budget, action: { categoryId: string; treatment: string }) =>
      produce(b, (d) => {
        const c = d.categories.find((x) => x.id === action.categoryId)!;
        if (action.treatment === "automatic") delete c.forecastTreatment;
        else c.forecastTreatment = action.treatment as Category["forecastTreatment"];
      }),
    ),
  },
}));
import { api } from "./bridge";
import { TargetEditor } from "./TargetEditor";
import { CategoryForm } from "./forms";
import { treatmentHelp, treatmentToSave } from "./forecastTreatment";
import { money } from "./format";
import { demoBudget } from "./demo";

beforeEach(() => {
  vi.clearAllMocks();
  reads = [];
});
afterEach(cleanup);

const trip: Category = { id: "trip", name: "Trip", group: "Savings", target: 50000, goal: { goal_type: "NEED", goal_cadence: 1, goal_cadence_frequency: 1 } };

describe("what a save does to the treatment", () => {
  it("saves a change only, resets a choice the target can't keep, and only resets a dormant one", () => {
    expect(treatmentToSave(undefined, "everyday")).toBeNull();
    expect(treatmentToSave(base, "automatic")).toBeNull();
    expect(treatmentToSave(base, "everyday")).toBe("everyday");
    expect(treatmentToSave({ ...base, saved: "everyday" }, "everyday")).toBeNull();
    expect(treatmentToSave({ ...base, saved: "everyday" }, "automatic")).toBe("automatic");
    // A target of another kind: the choice goes with the old target, whatever is picked.
    expect(treatmentToSave({ ...base, eligible: false, offer: false, saved: "everyday", stale: true }, "everyday")).toBe("automatic");
    // A repeating schedule counts instead: no new choice, but Reset works.
    const dormant = { ...base, offer: false, saved: "setAside" as const, suppressed: "schedule" as const };
    expect(treatmentToSave(dormant, "everyday")).toBeNull();
    expect(treatmentToSave(dormant, "setAside")).toBeNull();
    expect(treatmentToSave(dormant, "automatic")).toBe("automatic");
    expect(treatmentToSave({ ...base, offer: false, suppressed: "schedule" }, "everyday")).toBeNull();
  });

  it("explains Automatic, the effect of a choice, and why a choice doesn't count now", () => {
    expect(treatmentHelp(base, "automatic")).toBe("Automatic counts it as money set aside, because its group is named for saving.");
    expect(treatmentHelp(base, "everyday")).toBe(
      `Automatic counts it as money set aside, because its group is named for saving. Suggested everyday spending becomes ${money(50000)} a month.`,
    );
    expect(treatmentHelp({ ...base, automaticReason: "need" }, "automatic")).toBe("Automatic counts it as everyday spending.");
    expect(treatmentHelp({ ...base, supersededBy: "history" }, "everyday")).toContain("so this choice doesn't change it");
    expect(treatmentHelp({ ...base, supersededBy: "typed", everyday: 120000 }, "everyday")).toContain(`You typed everyday spending of ${money(120000)} a month`);
    expect(treatmentHelp({ ...base, offer: false, saved: "everyday", suppressed: "schedule" }, "everyday")).toBe(
      "Kept as Everyday spending, but not used now: a repeating schedule in this category already counts in the Forecast.",
    );
    expect(treatmentHelp({ ...base, offer: false, saved: "setAside", suppressed: "hidden" }, "setAside")).toContain("the Forecast leaves out hidden categories");
    // A planned loan pays from the category: its payment is the Forecast's one outflow there.
    expect(treatmentHelp({ ...base, offer: false, saved: "setAside", suppressed: "loan" }, "setAside")).toBe(
      "Kept as Money set aside, but not used now: a loan's payoff plan pays from this category and already counts in the Forecast.",
    );
    expect(treatmentToSave({ ...base, offer: false, saved: "setAside", suppressed: "loan" }, "everyday")).toBeNull();
  });
});

describe("the target editor's Forecast treatment (F11)", () => {
  function setup(category: Category, withTransform = true) {
    let budget = produce(demoBudget(), (d) => void d.categories.push(category));
    const transform = vi.fn(async (fn: (b: Budget) => Promise<Budget>) => void (budget = await fn(budget)));
    const edit = vi.fn((fn: (b: Budget) => void) => void (budget = produce(budget, fn)));
    const onSaved = vi.fn();
    render(
      <TargetEditor category={category} budget={budget} edit={edit} transform={withTransform ? transform : undefined}
        open onOpenChange={() => {}} onSaved={onSaved} month="2026-10" currentMonth="2026-10" />,
    );
    return { transform, edit, after: () => budget.categories.find((c) => c.id === category.id)! };
  }

  it("offers the choice with Automatic's own answer, and saves target and choice as one change", async () => {
    const { transform, edit, after } = setup(trip);
    const select = (await screen.findByRole("combobox", { name: "Forecast treatment" })) as HTMLSelectElement;
    expect([...select.options].map((o) => o.textContent)).toEqual(["Automatic: Money set aside", "Everyday spending", "Money set aside"]);
    expect(select.value).toBe("automatic");
    fireEvent.change(select, { target: { value: "everyday" } });
    expect(screen.getByText(/Suggested everyday spending becomes/)).toBeTruthy();
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(transform).toHaveBeenCalledOnce();
    expect(edit).not.toHaveBeenCalled();
    // Checked against the target as saved, then saved with it.
    expect(api.forecastTreatment).toHaveBeenLastCalledWith(expect.anything(), "trip", expect.any(String), null);
    expect(api.action).toHaveBeenCalledWith(expect.anything(), { type: "setForecastTreatment", categoryId: "trip", treatment: "everyday" });
    expect(after().forecastTreatment).toBe("everyday");
  });

  it("asks the engine about the amount being typed", async () => {
    setup(trip);
    await screen.findByRole("combobox", { name: "Forecast treatment" });
    fireEvent.change(screen.getByRole("textbox", { name: "Amount" }), { target: { value: "600" } });
    await vi.waitFor(() =>
      expect(api.forecastTreatment).toHaveBeenLastCalledWith(expect.anything(), "trip", expect.any(String), expect.objectContaining({ target: 60000 }), expect.anything()),
    );
  });

  it("keeps an unchanged target's save as it was: no engine round trip", async () => {
    const { transform, edit } = setup(trip);
    await screen.findByRole("combobox", { name: "Forecast treatment" });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(transform).not.toHaveBeenCalled();
    expect(edit).toHaveBeenCalledOnce();
  });

  it("says when a saved choice is dormant, and resets it", async () => {
    const dormant = { ...base, offer: false, saved: "setAside" as const, suppressed: "schedule" as const };
    reads = [dormant, dormant];
    const { after } = setup({ ...trip, forecastTreatment: "setAside" });
    const group = await screen.findByRole("group", { name: "Forecast treatment" });
    expect(screen.queryByRole("combobox", { name: "Forecast treatment" })).toBeNull();
    expect(group.textContent).toContain("Kept as Money set aside, but not used now");
    fireEvent.click(within(group).getByRole("button", { name: "Reset to Automatic" }));
    expect(group.textContent).toContain("Saving resets it to Automatic.");
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(api.action).toHaveBeenCalledWith(expect.anything(), { type: "setForecastTreatment", categoryId: "trip", treatment: "automatic" });
    expect(after().forecastTreatment).toBeUndefined();
  });

  it("removes a choice the new target can't have when it's saved", async () => {
    const stale = { ...base, eligible: false, offer: false, saved: "everyday" as const, stale: true };
    reads = [stale, stale, stale];
    const { after } = setup({ ...trip, forecastTreatment: "everyday" });
    const group = await screen.findByRole("group", { name: "Forecast treatment" });
    expect(group.textContent).toContain("Saving removes the Forecast treatment");
    expect(within(group).queryByRole("button")).toBeNull();
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(after().forecastTreatment).toBeUndefined();
  });

  it("shows nothing for a target the choice doesn't apply to, or where the editor can't save it", async () => {
    reads = [{ ...base, eligible: false, offer: false }];
    setup(trip);
    await vi.waitFor(() => expect(api.forecastTreatment).toHaveBeenCalled());
    await act(async () => {});
    expect(screen.queryByText("Forecast treatment")).toBeNull();
    cleanup();
    vi.clearAllMocks();
    setup(trip, false);
    expect(screen.queryByText("Forecast treatment")).toBeNull();
    expect(api.forecastTreatment).not.toHaveBeenCalled();
  });
});

describe("the category dialog's Forecast treatment (F11)", () => {
  function setup(category: Category, withTransform = true) {
    let budget = produce(demoBudget(), (d) => void d.categories.push(category));
    const transform = vi.fn(async (fn: (b: Budget) => Promise<Budget>) => void (budget = await fn(budget)));
    const save = vi.fn();
    const close = vi.fn();
    render(
      <CategoryForm initial={category} groups={[category.group]} budget={budget} transform={withTransform ? transform : undefined}
        save={save} close={close} month="2026-10" currentMonth="2026-10" />,
    );
    return { transform, save, close, after: () => budget.categories.find((c) => c.id === category.id)! };
  }

  it("offers the same choice as the target editor, and saves the category and choice as one change", async () => {
    const { transform, save, close, after } = setup(trip);
    const select = (await screen.findByRole("combobox", { name: "Forecast treatment" })) as HTMLSelectElement;
    expect([...select.options].map((o) => o.textContent)).toEqual(["Automatic: Money set aside", "Everyday spending", "Money set aside"]);
    fireEvent.change(select, { target: { value: "everyday" } });
    fireEvent.change(screen.getByRole("textbox", { name: "Category name" }), { target: { value: "Big trip" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Update category" })));
    expect(transform).toHaveBeenCalledOnce();
    expect(save).not.toHaveBeenCalled();
    expect(close).toHaveBeenCalledOnce();
    expect(api.action).toHaveBeenCalledWith(expect.anything(), { type: "setForecastTreatment", categoryId: "trip", treatment: "everyday" });
    expect(after()).toEqual(expect.objectContaining({ name: "Big trip", forecastTreatment: "everyday" }));
  });

  it("saves as before when the choice is unchanged, and says when a saved choice can't stay", async () => {
    const { transform, save } = setup(trip);
    await screen.findByRole("combobox", { name: "Forecast treatment" });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Update category" })));
    expect(transform).not.toHaveBeenCalled();
    expect(save).toHaveBeenCalledWith(expect.objectContaining({ id: "trip", target: 50000 }));
    cleanup();
    const stale = { ...base, eligible: false, offer: false, saved: "everyday" as const, stale: true };
    reads = [stale, stale, stale];
    const second = setup({ ...trip, forecastTreatment: "everyday" });
    expect((await screen.findByRole("group", { name: "Forecast treatment" })).textContent).toContain("Saving removes the Forecast treatment");
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Update category" })));
    expect(second.after().forecastTreatment).toBeUndefined();
  });

  it("asks nothing for a new category or a linked loan goal", async () => {
    render(<CategoryForm groups={["Savings"]} budget={demoBudget()} transform={vi.fn()} save={vi.fn()} close={vi.fn()} month="2026-10" currentMonth="2026-10" />);
    cleanup();
    setup({ ...trip, target: 0, goal: { goal_type: "LOAN", loanAccountIds: ["car"] } });
    expect(screen.queryByRole("textbox", { name: "Target amount" })).toBeNull();
    expect(screen.getByText(/comes from its loan payment plan/)).toBeTruthy();
    await act(async () => {});
    expect(api.forecastTreatment).not.toHaveBeenCalled();
  });
});
