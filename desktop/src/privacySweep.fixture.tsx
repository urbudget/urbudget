// Hide amounts (F16), brief 10's sweep of the December surfaces (Requests 35, 36): what the
// privacySweep.*.test.tsx files share. Each surface is drawn with two distinctive synthetic
// figures, and nothing a person sees or hears may carry either while amounts are hidden.
import { act } from "@testing-library/react";
import type { ReactNode } from "react";
import { expect } from "vitest";
import { configureFormat } from "./format";
import { resetPrivacyForTests, setAmountsHidden } from "./privacy";
import { useAmountsHidden } from "./ui/privacy";

/** 7,341.29 and 86.17, in cents: figures no fixture, date or count uses by chance. */
export const BIG = 734129;
export const SMALL = 8617;

/**
 * Either figure as any client formats it: grouped or not ("7,341.29", "7341.29", "7 341,29",
 * "7.341,29"), in a field to edit ("7341.29") or shown ("$86.17").
 */
const FIGURE = /7[,.'\s  ]?341[.,]29|86[.,]17/;

/**
 * Everything on the page a person can see or a screen reader can say: the text (the sr-only
 * text and option labels with it), every accessible name and description written as an
 * attribute (aria-label, title, aria-description, placeholder, aria-valuetext, alt), and what
 * each field holds. Names that come from aria-labelledby are text on the page, so they're in it.
 */
export function exposed(root: ParentNode = document.body): string {
  const parts = [root.textContent ?? ""];
  for (const el of root.querySelectorAll("*")) {
    for (const name of ["aria-label", "title", "aria-description", "placeholder", "aria-valuetext", "alt"]) {
      const value = el.getAttribute(name);
      if (value) parts.push(value);
    }
    if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement) parts.push(el.value);
  }
  return parts.join("\n");
}

/** Neither figure anywhere a person or a screen reader meets it. */
export function expectNoFigures(root: ParentNode = document.body) {
  const all = exposed(root);
  const found = all.match(FIGURE);
  expect(found?.[0], found ? `"${found[0]}" in: …${all.slice(Math.max(0, found.index! - 80), found.index! + 80)}…` : undefined).toBeUndefined();
}

/** The figure (or an editable form of it) is there: what a reveal, or showing amounts, brings back. */
export function expectFigure(cents: number, root: ParentNode = document.body) {
  const whole = Math.floor(Math.abs(cents) / 100);
  const fraction = String(Math.abs(cents) % 100).padStart(2, "0");
  const grouped = whole.toLocaleString("en-US");
  expect(exposed(root)).toMatch(new RegExp(`(${grouped}|${whole})\\.${fraction}`));
}

export const hideAmounts = (on: boolean) => act(() => setAmountsHidden(on));

/**
 * The window around a surface, as App is: it draws everything again when the setting changes
 * (App subscribes with useAmountsHidden), so a mounted surface follows it without reopening.
 */
export function Window({ children }: { children: () => ReactNode }) {
  useAmountsHidden();
  return <>{children()}</>;
}

/** Each test's window: amounts in US dollars, the setting off and nothing revealed. */
export function freshPrivacy() {
  localStorage.clear();
  resetPrivacyForTests();
  configureFormat({ currency: "USD" });
}
/** What a test leaves: the setting off, and the format other tests expect. */
export function resetPrivacy() {
  setAmountsHidden(false);
  localStorage.clear();
  resetPrivacyForTests();
  configureFormat({ currency: "SAR" });
}
