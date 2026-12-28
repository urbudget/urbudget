import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { usePinnedBars } from "./pinned";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

function Page() {
  return <div data-testid="area" ref={usePinnedBars()} />;
}
const scrolling = (area: HTMLElement) => area.dataset.scrolling !== undefined;
/** jsdom has no PointerEvent with a movement of its own. */
const move = (area: HTMLElement, movementY: number) => area.dispatchEvent(Object.assign(new Event("pointermove"), { movementX: 0, movementY }));

it("says the page is scrolling until it has stopped, or the pointer moves", () => {
  const area = render(<Page />).getByTestId("area");
  expect(scrolling(area)).toBe(false);
  area.dispatchEvent(new Event("scroll"));
  expect(scrolling(area)).toBe(true);
  // It goes on for as long as the scrolling does.
  act(() => void vi.advanceTimersByTime(100));
  area.dispatchEvent(new Event("scroll"));
  act(() => void vi.advanceTimersByTime(100));
  expect(scrolling(area)).toBe(true);
  act(() => void vi.advanceTimersByTime(100));
  expect(scrolling(area)).toBe(false);
  // What passes under a still pointer isn't pointed at; a pointer that moves does point.
  area.dispatchEvent(new Event("scroll"));
  move(area, 0);
  expect(scrolling(area)).toBe(true);
  move(area, 3);
  expect(scrolling(area)).toBe(false);
});
