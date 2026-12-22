import { useCallback, useState } from "react";

/**
 * Where the months show in a box that slides them under a pinned names column: from the names'
 * edge (on the left, or right to left on the right) to the box's other side, in the window's pixels.
 */
function monthsArea(box: HTMLElement, names: number) {
  const rtl = getComputedStyle(box).direction === "rtl";
  const b = box.getBoundingClientRect();
  const left = b.left + box.clientLeft + (rtl ? 0 : names);
  const right = b.right - box.clientLeft - (rtl ? names : 0);
  return { rtl, left, right, edge: rtl ? right : left };
}

/**
 * Slides the box holding `table` so its month `i` (0 for the first) is in view beside the names,
 * when it isn't already: a month picked on a category's chart, shown in its table too.
 */
export function showMonth(table: HTMLTableElement | null, i: number) {
  const box = table?.parentElement;
  const heads = table?.querySelectorAll<HTMLElement>("thead th");
  const head = i >= 0 ? heads?.[i + 1] : undefined;
  if (!box || !head || !heads?.[0] || typeof box.scrollBy !== "function") return;
  const { left, right } = monthsArea(box, heads[0].getBoundingClientRect().width);
  const h = head.getBoundingClientRect();
  if (h.left >= left && h.right <= right) return;
  const still = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
  box.scrollBy({ left: h.left + h.width / 2 - (left + right) / 2, behavior: still ? "auto" : "smooth" });
}

/**
 * The box the months slide sideways in, under a pinned names column (the Budget calendar, a
 * category's plan). Its ref, and whether its table is taller than the box may be (about a window's
 * height): only then does the calendar's box scroll up and down, holding the months' row at its
 * top, so a list that fits keeps no scroll bar up and down, not even a stray one a few pixels long.
 *
 * It also gives the stylesheet (planner.css) the names column's width, `--names`, so a slide
 * settles on a whole month beside the names, never one cut in half under them; and marks the box
 * `data-slid` once it has slid, for the shadow along the names' edge.
 */
export function useMonthsBox() {
  const [tall, setTall] = useState(false);
  const ref = useCallback((box: HTMLDivElement | null) => {
    // The table, not the box's first child: the calendar keeps a style element of its own first.
    const table = box?.querySelector("table");
    if (!box || !table) return;
    // The names' width before the box is first drawn, and the months from their start: with none
    // yet, the slide settles the first month on the box's own edge, under the names (right to
    // left the box opened slid by a column's width).
    const names = table.querySelector<HTMLElement>("thead .plan-name");
    if (names) box.style.setProperty("--names", `${names.offsetWidth}px`);
    box.scrollLeft = 0;
    // Right to left the box slides the other way: its scrollLeft runs below zero.
    const slid = () => box.toggleAttribute("data-slid", Math.abs(box.scrollLeft) > 1);
    box.addEventListener("scroll", slid, { passive: true });
    slid();
    // A language that reads the other way turns the box round, and it would show the months' end:
    // they start from their start again.
    let dir = getComputedStyle(box).direction;
    const turned = typeof MutationObserver === "undefined" ? null : new MutationObserver(() => {
      const now = getComputedStyle(box).direction;
      if (now === dir) return;
      dir = now;
      // Not snapping until the names' new width is in, or the slide settles a month off the start.
      box.style.scrollSnapType = "none";
      box.scrollLeft = 0;
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          if (names) box.style.setProperty("--names", `${names.offsetWidth}px`);
          box.scrollLeft = 0;
          box.style.scrollSnapType = "";
        }),
      );
    });
    turned?.observe(document.documentElement, { attributes: true, attributeFilter: ["dir"] });
    if (typeof ResizeObserver === "undefined") {
      setTall(true);
      return () => {
        turned?.disconnect();
        box.removeEventListener("scroll", slid);
      };
    }
    // Slid, the month nearest the names' edge brought back to it once the months change width (what
    // the squares show, a window made wider): the browser settles a slide on a whole month, but
    // leaves one cut in half when the months move under it.
    const settle = () => {
      if (!names || Math.abs(box.scrollLeft) <= 1) return;
      const { rtl, edge } = monthsArea(box, names.offsetWidth);
      let nearest: number | null = null;
      for (const th of table.querySelectorAll<HTMLElement>("thead th:not(.plan-name)")) {
        const r = th.getBoundingClientRect();
        const off = (rtl ? r.right : r.left) - edge;
        if (nearest === null || Math.abs(off) < Math.abs(nearest)) nearest = off;
      }
      const still = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
      if (nearest !== null && Math.abs(nearest) > 1.5) box.scrollBy?.({ left: nearest, behavior: still ? "auto" : "smooth" });
    };
    const check = () => {
      // Taller than the room inside the box: cut off at its limit. A pixel's rounding isn't.
      setTall(table.getBoundingClientRect().height > box.clientHeight + 1);
      if (names) box.style.setProperty("--names", `${names.offsetWidth}px`);
      settle();
    };
    // The box too: a window made shorter or taller changes its limit, not the table.
    const watch = new ResizeObserver(check);
    watch.observe(table);
    watch.observe(box);
    if (names) watch.observe(names);
    return () => {
      watch.disconnect();
      turned?.disconnect();
      box.removeEventListener("scroll", slid);
    };
  }, []);
  return [ref, tall] as const;
}
