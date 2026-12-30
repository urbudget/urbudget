import { cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Reveal, RevealsOf } from "./Reveal";

// A window that draws motion: elsewhere in the tests a reveal opens and folds at once.
beforeEach(() => void vi.stubGlobal("matchMedia", () => ({ matches: false })));
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const page = (month: string, open: boolean) => (
  <RevealsOf value={month}>
    <Reveal open={open}>19 overspent categories</Reveal>
  </RevealsOf>
);
const reveal = () => document.querySelector(".reveal");

it("shows another month's notices as they are, in one step, and only slides what changes within a month", () => {
  const view = render(page("2026-11", false));
  expect(reveal()).toBeNull();
  // The month before has one: there, open, in the same step as its figures.
  view.rerender(page("2026-10", true));
  expect(reveal()!.className).toContain("open");
  view.rerender(page("2026-11", false));
  expect(reveal()).toBeNull();
  // One that comes with an edit opens instead: it starts folded.
  view.rerender(page("2026-11", true));
  expect(reveal()!.className).not.toContain("open");
});
