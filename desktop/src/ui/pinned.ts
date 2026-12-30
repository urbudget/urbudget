import { useCallback, useLayoutEffect, useRef } from "react";

/**
 * For a page that scrolls as one, with a block at its top that stays put (the summary and
 * toolbar) while the rows scroll under it. Attach `ref` to that block, a direct child of the
 * scroll area: the area gets `--pinned` set to the block's height, so a table header can stick
 * just below it, and `height` holds it for code that scrolls rows into view.
 *
 * `of` is what the page is of (an account): another one's block is measured as it's drawn, so the
 * rows under it are never placed by the last one's height.
 */
export function usePinned(of: string) {
  const height = useRef(0);
  const measure = useRef(() => {});
  useLayoutEffect(() => measure.current(), [of]);
  const ref = useCallback((el: HTMLElement | null) => {
    if (!el) return;
    const update = (measure.current = () => {
      height.current = el.offsetHeight;
      el.parentElement?.style.setProperty("--pinned", `${height.current}px`);
    });
    update();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(update);
    observer?.observe(el);
    return () => {
      observer?.disconnect();
      measure.current = () => {};
    };
  }, []);
  return { ref, height };
}

/**
 * For a page that scrolls as one with bars that stay at its top while the rest passes under them
 * (the budget's Unassigned, its toolbar). Attach `ref` to the scroll area; each bar inside it has
 * `data-bar`, and CSS says which of them are sticky at the page's present size, so a small window
 * can keep fewer. Each sticky one gets its place under those before it (`--bar-top`), and the
 * area gets `--pinned`, their heights together, for a table header to stick just below.
 *
 * While it scrolls the area has `data-scrolling`, so rows passing under a pointer that isn't moving
 * don't each light up as if it had come to them.
 */
export function usePinnedBars() {
  return useCallback((area: HTMLElement | null) => {
    if (!area) return;
    const bars = [...area.querySelectorAll<HTMLElement>("[data-bar]")];
    const update = () => {
      let top = 0;
      for (const bar of bars) {
        if (getComputedStyle(bar).position !== "sticky") continue;
        bar.style.setProperty("--bar-top", `${top}px`);
        top += bar.offsetHeight;
      }
      area.style.setProperty("--pinned", `${top}px`);
    };
    update();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(update);
    for (const el of [area, ...bars]) observer?.observe(el);
    let settled = 0;
    const settle = () => {
      clearTimeout(settled);
      delete area.dataset.scrolling;
    };
    const scrolling = () => {
      clearTimeout(settled);
      area.dataset.scrolling = "";
      settled = window.setTimeout(settle, 160);
    };
    area.addEventListener("scroll", scrolling, { passive: true });
    // A pointer that moves is pointing at something, even as the page glides to a stop. (A browser
    // also sends a move of nothing, for what has come under a still one.)
    const pointing = (e: PointerEvent) => {
      if (e.movementX || e.movementY) settle();
    };
    area.addEventListener("pointermove", pointing, { passive: true });
    return () => {
      observer?.disconnect();
      clearTimeout(settled);
      area.removeEventListener("scroll", scrolling);
      area.removeEventListener("pointermove", pointing);
    };
  }, []);
}
