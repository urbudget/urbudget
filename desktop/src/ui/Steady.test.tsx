import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { SLOW_MS, Steady, forgetPages, useMeanwhile } from "./page";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const pressed = vi.fn();
/** A figure that's in, or on its way: a page as it goes from one month to the next. */
const part = (figure: string | null, of = "spending") => (
  <Steady waiting={figure === null} of={of} room={<i>its room</i>}>
    {figure !== null && <button onClick={() => pressed(figure)}>{figure}</button>}
  </Steady>
);

it("goes from one figure to the next in one step, with nothing between them", () => {
  const view = render(part("1,250.00"));
  view.rerender(part(null));
  // The last one stands in, still, and can't be used for what it no longer is.
  const last = screen.getByRole("button", { name: "1,250.00" });
  expect(last.parentElement!.getAttribute("aria-busy")).toBe("true");
  fireEvent.click(last);
  expect(pressed).not.toHaveBeenCalled();
  act(() => void vi.advanceTimersByTime(SLOW_MS - 50));
  view.rerender(part("980.00"));
  // The same element with the new figure in it: nothing was taken away and put back.
  expect(screen.getByRole("button", { name: "980.00" })).toBe(last);
  expect(last.parentElement!.hasAttribute("aria-busy")).toBe(false);
  fireEvent.click(last);
  expect(pressed).toHaveBeenCalledWith("980.00");
});

it("keeps the last figure however long the next one takes, dimmed once that's slow, and never folds up", () => {
  const view = render(part("1,250.00"));
  view.rerender(part(null));
  const held = screen.getByText("1,250.00").parentElement!;
  expect(held.className).toBe("held steady");
  act(() => void vi.advanceTimersByTime(20 * SLOW_MS));
  expect(screen.getByText("1,250.00")).toBeTruthy();
  expect(screen.queryByText("its room")).toBeNull();
  expect(held.className).toBe("held steady slow");
  // Nothing typed or pressed reaches what's being replaced; the keyboard can still move on from it.
  expect(fireEvent.keyDown(screen.getByText("1,250.00"), { key: "Tab" })).toBe(true);
  view.rerender(part("980.00"));
  expect(held.className).toBe("held");
});

it("shows the room of what's coming when there's nothing to keep, or only another kind of page for longer than goes unnoticed", () => {
  const view = render(part(null));
  expect(screen.getByText("its room")).toBeTruthy();
  view.rerender(part("1,250.00"));
  view.rerender(part(null, "net worth"));
  act(() => void vi.advanceTimersByTime(SLOW_MS - 50));
  expect(screen.getByText("1,250.00")).toBeTruthy();
  act(() => void vi.advanceTimersByTime(100));
  expect(screen.queryByText("1,250.00")).toBeNull();
  expect(screen.getByText("its room")).toBeTruthy();
});

it("never keeps another budget's", () => {
  const view = render(part("1,250.00"));
  act(() => forgetPages());
  view.rerender(part(null));
  expect(screen.queryByText("1,250.00")).toBeNull();
  expect(screen.getByText("its room")).toBeTruthy();
});

it("keeps what's previewed while more is typed, until the next is in, it fails, or nothing is asked", () => {
  const reading = { data: undefined, error: undefined };
  const { result, rerender } = renderHook(({ page, within }) => useMeanwhile<string>(page, within), {
    initialProps: { page: { data: "for 50" as string | undefined, error: undefined as string | undefined }, within: "on" },
  });
  rerender({ page: reading, within: "on" });
  expect(result.current).toBe("for 50");
  rerender({ page: { data: "for 500", error: undefined }, within: "on" });
  expect(result.current).toBe("for 500");
  rerender({ page: { ...reading, error: "It couldn't be read." }, within: "on" });
  expect(result.current).toBeUndefined();
  rerender({ page: reading, within: "off" });
  expect(result.current).toBeUndefined();
});
