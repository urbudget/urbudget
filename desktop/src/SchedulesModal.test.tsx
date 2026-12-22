import { cleanup, render, renderHook, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { api } from "./bridge";
import { demoBudget } from "./demo.fixture";
import { SchedulesModal, useScheduledFigures, type SchedulesSummary } from "./SchedulesModal";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

// The engine's figures (schedules.rs `schedulesSummary`): a transfer is due in both of its accounts.
const summary: SchedulesSummary = {
  today: "2026-10-20",
  through: "2026-11-19",
  active: 3,
  paused: 0,
  due: 3,
  goingOut: 15000,
  comingIn: 5000,
  accounts: [
    { accountId: "checking", due: 2, goingOut: 15000, comingIn: 0 },
    { accountId: "savings", due: 1, goingOut: 0, comingIn: 5000 },
  ],
  incomplete: false,
};

it("one account's register counts its own occurrences due in 30 days, as the engine does", async () => {
  vi.spyOn(api, "schedulesSummary").mockResolvedValue(summary);
  const budget = demoBudget();
  const one = renderHook(() => useScheduledFigures(budget, "savings"));
  await waitFor(() => expect(one.result.current).toEqual({ goingOut: 0, comingIn: 5000, due: 1 }));
  const all = renderHook(() => useScheduledFigures(budget, "all"));
  await waitFor(() => expect(all.result.current).toEqual({ goingOut: 15000, comingIn: 5000, due: 3 }));
  const none = renderHook(() => useScheduledFigures(budget, "elsewhere"));
  await waitFor(() => expect(none.result.current).toEqual({ goingOut: 0, comingIn: 0, due: 0 }));

  const noop = () => {};
  render(<SchedulesModal title="Savings" items={[]} figures={one.result.current} showAccount={false} close={noop} onEdit={noop} onEnter={noop} onSkip={noop} onPause={noop} onDelete={noop} />);
  const due = screen.getByText("Due in 30 days").parentElement!;
  expect(due.querySelector("strong")?.textContent).toBe("1");
});
