// The box the months slide in (useMonthsBox): it measures its table, not the style element the
// Budget calendar keeps first in it; gives the stylesheet the names column's width; marks a slide;
// and brings a month cut in half under the names back to their edge when the months change width.
import { act, cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useMonthsBox } from "./monthsBox";

function Box() {
  const [ref, tall] = useMonthsBox();
  return (
    <div ref={ref} className="calendar-scroll" data-testid="box" data-tall={String(tall)}>
      <style />
      <table>
        <thead>
          <tr>
            <th className="plan-name" />
            <th>Jan</th>
            <th>Feb</th>
          </tr>
        </thead>
      </table>
    </div>
  );
}

describe("the months' box", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("scrolls a list taller than itself, measuring the table rather than its first child", () => {
    const seen: (() => void)[] = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(private check: () => void) {}
        observe() {
          seen.push(this.check);
        }
        disconnect() {}
      },
    );
    vi.spyOn(HTMLTableElement.prototype, "getBoundingClientRect").mockReturnValue({ height: 900 } as DOMRect);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(300);
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(185);
    const { getByTestId } = render(<Box />);
    act(() => seen.forEach((check) => check()));
    const box = getByTestId("box");
    expect(box.dataset.tall).toBe("true");
    expect(box.style.getPropertyValue("--names")).toBe("185px");
  });

  it("brings the month nearest the names' edge back to it when the months change width", () => {
    const seen: (() => void)[] = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(private check: () => void) {}
        observe() {
          seen.push(this.check);
        }
        disconnect() {}
      },
    );
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(185);
    // Jan starts 28px under the names (which end at 185), Feb 49px past them.
    vi.spyOn(HTMLTableCellElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      return { left: this.textContent === "Jan" ? 157 : this.textContent === "Feb" ? 234 : 0, width: 77 } as DOMRect;
    });
    const { getByTestId } = render(<Box />);
    const box = getByTestId("box");
    const scrollBy = vi.fn();
    box.scrollBy = scrollBy;
    // Not slid: nothing to bring back.
    act(() => seen.forEach((check) => check()));
    expect(scrollBy).not.toHaveBeenCalled();
    box.scrollLeft = 182;
    act(() => seen[0]());
    expect(scrollBy).toHaveBeenCalledWith({ left: -28, behavior: "smooth" });
  });

  it("marks a slide either way, and its return", () => {
    const { getByTestId } = render(<Box />);
    const box = getByTestId("box");
    expect(box.hasAttribute("data-slid")).toBe(false);
    for (const [left, slid] of [[80, true], [0, false], [-80, true], [-1, false]] as const) {
      box.scrollLeft = left;
      box.dispatchEvent(new Event("scroll"));
      expect(box.hasAttribute("data-slid")).toBe(slid);
    }
  });
});
