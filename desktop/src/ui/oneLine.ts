import { useCallback, useLayoutEffect, useRef } from "react";

/**
 * Keeps a toolbar on one line in every language. Attach `ref` to it: it gets `data-tight`, 0 where
 * everything fits, else the first of the `steps` at which nothing falls under the first line. CSS
 * says what gives way at each. Measured before the page is drawn, so it is never seen on two lines
 * and then one; a width in the CSS can't do it, since the words' own widths differ by language.
 */
export function useOneLine(steps: number) {
  const fit = useRef(() => {});
  // Each time it's drawn: a filter or a count may have come or gone.
  useLayoutEffect(() => fit.current());
  return useCallback((el: HTMLElement | null) => {
    if (!el) return;
    const wraps = () => {
      const line = [...el.children].map((child) => child.getBoundingClientRect()).filter((box) => box.width > 0);
      return line.some((box) => box.top >= line[0].bottom);
    };
    fit.current = () => {
      for (let step = 0; step <= steps; step++) {
        el.dataset.tight = String(step);
        if (!wraps()) return;
      }
    };
    fit.current();
    let width = el.clientWidth;
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(() => {
      if (el.clientWidth === width) return;
      width = el.clientWidth;
      fit.current();
    });
    observer?.observe(el);
    return () => {
      observer?.disconnect();
      fit.current = () => {};
    };
  }, [steps]);
}
