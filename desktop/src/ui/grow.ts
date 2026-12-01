import { moving } from "./Reveal";

/** What an element's overflow was before it first grew, to put back when it's done. */
const before = new WeakMap<HTMLElement, string>();

/**
 * Eases an element that has just appeared or changed size from `from` pixels tall to its own
 * height, rather than what's below it jumping: an editor opening in a list, a line added to it.
 * One already growing carries on from where it is. Returns the element's own height, to grow from
 * next time. Nothing moves where the window asks for less motion, or can't animate (tests).
 */
export function growFrom(el: HTMLElement | null, from: number, ms = 200): number {
  if (!el) return from;
  const running = el.getAnimations?.().filter((a) => a.id === "grow") ?? [];
  const start = running.length ? el.offsetHeight : from;
  running.forEach((a) => a.cancel());
  const to = el.offsetHeight;
  if (!moving() || typeof el.animate !== "function" || Math.abs(to - start) < 2) return to;
  // Clipped while it grows, not hidden: focusing a field below the fold mustn't scroll the
  // element itself. Its own overflow is back once it's done, so a list opened in it isn't cut off.
  if (!before.has(el)) before.set(el, el.style.overflow);
  el.style.overflow = "clip";
  const run = el.animate([{ height: `${start}px` }, { height: `${to}px` }], { id: "grow", duration: ms, easing: "cubic-bezier(0.2, 0.7, 0.3, 1)" });
  const done = () => {
    // One cancelled for another that carries on (or waits to: fromNextFrame) leaves the clipping to that one.
    if (el.getAnimations().some((a) => a.id === "grow" && a !== run && (a.playState === "running" || a.playState === "paused"))) return;
    el.style.overflow = before.get(el) ?? "";
    before.delete(el);
  };
  run.onfinish = done;
  run.oncancel = done;
  return to;
}
