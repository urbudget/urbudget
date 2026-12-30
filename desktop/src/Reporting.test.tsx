import { afterEach, beforeEach, expect, it, vi } from "vitest";
import {
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
} from "@testing-library/react";
import { useReporting } from "./useReporting";
import type { UpdateState } from "./updates";
import { Reporting } from "./Reporting";
import { getPref, setPref } from "./prefs";

const call = vi.hoisted(() => vi.fn());
vi.mock("./engineCall", () => ({ engineCall: call }));
const labels = {
  title: "Optional reports",
  product: "Features",
  diagnostics: "Diagnostics",
  decline: "No thanks",
  view: "Show queue",
  off: "Off",
  reset: "Reset",
  delete: "Delete",
  pending: "Pending",
};
beforeEach(() => {
  setPref("usageCounts", true);
  call.mockReset();
  let view = {
    labels,
    product: false,
    diagnostics: false,
    asked: false,
    pendingDeletion: false,
    queue: [],
  };
  call.mockImplementation(async (_, p) => {
    if (p.action === "product" || p.action === "diagnostics")
      view = { ...view, asked: true, [p.action]: p.enabled };
    if (p.action === "off" || p.action === "delete")
      view = {
        ...view,
        product: false,
        diagnostics: false,
        pendingDeletion: p.action === "delete",
      };
    if (p.action === "decline") view = { ...view, asked: true };
    return view;
  });
});
afterEach(cleanup);
it("keeps consent separate and can stop all reporting", async () => {
  render(<Reporting />);
  const [features, health] = (await screen.findAllByRole(
    "switch",
  )) as HTMLInputElement[];
  expect([features.checked, health.checked]).toEqual([false, false]);
  fireEvent.click(health);
  await waitFor(() => expect(health.checked).toBe(true));
  expect(features.checked).toBe(false);
  expect(getPref("usageCounts")).toBe(true);
  fireEvent.click(screen.getByText("Off"));
  await waitFor(() => expect(health.checked).toBe(false));
  expect(getPref("usageCounts")).toBe(false);
});
it("keeps the welcome screen quiet for prior opt-outs and honors a decline", async () => {
  setPref("usageCounts", false);
  const view = render(<Reporting welcome />);
  await waitFor(() => expect(call).toHaveBeenCalled());
  expect(screen.queryByText(labels.title)).toBeNull();
  view.unmount();
  setPref("usageCounts", true);
  render(<Reporting welcome />);
  fireEvent.click(await screen.findByText("No thanks"));
  await waitFor(() => expect(screen.queryByText(labels.title)).toBeNull());
  expect(getPref("usageCounts")).toBe(true);
});
it("requires confirmation and never calls offline deletion complete", async () => {
  render(<Reporting />);
  fireEvent.click(await screen.findByText("Delete"));
  expect(call).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getAllByText("Delete").at(-1)!);
  expect(await screen.findByText("Pending")).toBeTruthy();
});

it("hides unprovisioned reporting on both screens without changing the usage count", async () => {
  call.mockResolvedValue({ hidden: true });
  const { container } = render(<><Reporting /><Reporting welcome /></>);
  await waitFor(() => expect(call).toHaveBeenCalledTimes(2));
  expect(container.childElementCount).toBe(0);
  expect(getPref("usageCounts")).toBe(true);
});

const initial: UpdateState = {
  available: null,
  ready: false,
  phase: "idle",
  progress: null,
  installStatus: null,
  current: false,
  automatic: false,
  asksPassword: false,
  channel: null,
  error: null,
};
it.each([
  ["microsoftStore", "store"],
  ["direct", "direct"],
] as const)(
  "observes %s updater transitions once without collecting errors, versions or notes",
  (channel, source) => {
    const { rerender } = renderHook(
      (state: UpdateState) => useReporting(state),
      { initialProps: initial },
    );
    expect(call).not.toHaveBeenCalled();
    const offered = {
      ...initial,
      channel,
      available: { version: "1.9.9", notes: "private release notes" },
    };
    rerender(offered);
    for (const progress of [0, 0.2, 0.7, 1])
      rerender({ ...offered, phase: "downloading", progress });
    rerender({ ...offered, ready: true });
    rerender({ ...offered, error: "private error with a path" });
    expect(call.mock.calls.map(([_, p]) => p)).toEqual([
      { action: "tick", channel: source },
      { action: "signal", name: "updateOffered" },
      { action: "signal", name: "downloading" },
      { action: "signal", name: "updateReady" },
      { action: "signal", name: "updateFailed" },
    ]);
  },
);
it("keeps the development channel idle and stops lifecycle work when a window closes", () => {
  vi.useFakeTimers();
  try {
    const { rerender, unmount } = renderHook(
      (state: UpdateState) => useReporting(state),
      { initialProps: initial },
    );
    rerender({ ...initial, channel: "development" });
    vi.advanceTimersByTime(3600000);
    expect(call).not.toHaveBeenCalled();
    rerender({ ...initial, channel: "direct", asksPassword: true });
    vi.advanceTimersByTime(3600000);
    expect(call).toHaveBeenCalledTimes(2);
    unmount();
    vi.advanceTimersByTime(3600000);
    expect(call).toHaveBeenCalledTimes(2);
  } finally {
    vi.useRealTimers();
  }
});
