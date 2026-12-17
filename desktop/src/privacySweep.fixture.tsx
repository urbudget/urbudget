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

/** Hidden from everyone, eyes and screen readers alike: `hidden`, `display: none` or `visibility: hidden` (a measuring probe). */
const unseen = (el: Element | null): boolean => {
  for (let e = el; e; e = e.parentElement) {
    const style = (e as HTMLElement).style;
    if (e.hasAttribute("hidden") || style?.display === "none" || style?.visibility === "hidden") return true;
  }
  return false;
};
/** Where an element is, for a failure's message: "div.modal[dialog] > span". */
const pathOf = (el: Element | null) => {
  const path: string[] = [];
  for (let e = el; e && e !== document.body; e = e.parentElement) {
    const role = e.getAttribute("role");
    path.unshift(`${e.tagName.toLowerCase()}${e.classList.length ? `.${[...e.classList].join(".")}` : ""}${role ? `[${role}]` : ""}`);
  }
  return path.join(" > ");
};

/**
 * Everything on the page a person can see or a screen reader can say, each part with where it
 * is: the text (the sr-only text and option labels with it), every accessible name and
 * description written as an attribute (aria-label, title, aria-description, placeholder,
 * aria-valuetext, alt), and what each field holds. Names from aria-labelledby are text on the
 * page, so they're in it. What no one can see or hear (a probe that measures text) is left out.
 */
export function exposed(root: Element = document.body): string[] {
  const parts: string[] = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode())
    if (n.textContent?.trim() && !unseen(n.parentElement)) parts.push(`${pathOf(n.parentElement)}: ${n.textContent}`);
  for (const el of root.querySelectorAll("*")) {
    if (unseen(el)) continue;
    for (const name of ["aria-label", "title", "aria-description", "placeholder", "aria-valuetext", "alt"]) {
      const value = el.getAttribute(name);
      if (value) parts.push(`${pathOf(el)} @${name}: ${value}`);
    }
    if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement) parts.push(`${pathOf(el)} @value: ${el.value}`);
  }
  return parts;
}

/** Neither figure anywhere a person or a screen reader meets it. */
export function expectNoFigures(root: Element = document.body) {
  const found = exposed(root).filter((part) => FIGURE.test(part));
  expect(found, "a figure while amounts are hidden").toEqual([]);
}

/** The figure (or an editable form of it) is there: what a reveal, or showing amounts, brings back. */
export function expectFigure(cents: number, root: Element = document.body) {
  const whole = Math.floor(Math.abs(cents) / 100);
  const fraction = String(Math.abs(cents) % 100).padStart(2, "0");
  const grouped = whole.toLocaleString("en-US");
  expect(exposed(root).join("\n")).toMatch(new RegExp(`(${grouped}|${whole})\\.${fraction}`));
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
