import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { Tabs } from "./Tabs";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

it("slides its own row to the selected tab, and never the page", () => {
  const page = vi.fn();
  const had = Element.prototype.scrollIntoView;
  Element.prototype.scrollIntoView = page;
  const tabs = ["One", "Two", "Three"].map((label) => ({ id: label, label }));
  // A row 100 wide holding three tabs of 60 each.
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const i = tabs.findIndex((t) => t.id === (this as HTMLElement).dataset.tab);
    const [left, width] = i < 0 ? [0, 100] : [i * 60 - (this.parentElement?.scrollLeft ?? 0), 60];
    return { left, right: left + width, width, top: 0, bottom: 20, height: 20, x: left, y: 0, toJSON: () => null } as DOMRect;
  });
  try {
    const show = (value: string) => <Tabs label="Numbers" tabs={tabs} value={value} onChange={() => {}} />;
    const { rerender } = render(show("One"));
    const row = screen.getByRole("tablist", { name: "Numbers" });
    expect(row.scrollLeft).toBe(0);
    rerender(show("Three"));
    expect(row.scrollLeft).toBe(80);
    rerender(show("One"));
    expect(row.scrollLeft).toBe(0);
    expect(page).not.toHaveBeenCalled();
  } finally {
    Element.prototype.scrollIntoView = had;
  }
});
