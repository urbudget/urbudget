import { useEffect, useRef } from "react";
import { os } from "../platform";

// Back, as a browser has it, for a page opened from another: Alt+Left, ⌘[ on a Mac, and a mouse's
// back button go to the page it was opened from. A page that has somewhere to go back to says so
// with useBack; the latest one given is the one Back takes. A dialog open over the page, or the
// keyboard in a text field, keeps the keys to itself.

const actions: { run: () => void }[] = [];

/** Whether a key press is Back: Alt+Left anywhere, ⌘[ on a Mac. */
export const isBackKey = (e: Pick<KeyboardEvent, "key" | "altKey" | "metaKey" | "ctrlKey" | "shiftKey">) =>
  !e.shiftKey &&
  ((e.altKey && !e.metaKey && !e.ctrlKey && e.key === "ArrowLeft") || (os === "macos" && e.metaKey && !e.altKey && !e.ctrlKey && e.key === "["));

/** Back's shortcut as this system writes it, for a control's tooltip. */
export const backShortcut = () => (os === "macos" ? "⌘[" : "Alt+Left");

const typing = (el: Element | null) =>
  !!el && (el.matches("input, textarea, select, [contenteditable=''], [contenteditable=true]") || !!el.closest("[contenteditable=true]"));
/** A dialog is open in view: Back is its Escape's to handle, not the page's under it. */
const dialogOpen = () => [...document.querySelectorAll(".modal")].some((m) => !m.closest("[hidden]"));

function back(): boolean {
  const top = actions[actions.length - 1];
  if (!top || dialogOpen()) return false;
  top.run();
  return true;
}

function onKey(e: KeyboardEvent) {
  const target = e.target instanceof Element ? e.target : null;
  if (e.defaultPrevented || !isBackKey(e) || typing(target) || typing(document.activeElement)) return;
  if (back()) e.preventDefault();
}
// The mouse's back button is button 3; a webview may go back through its own history on it.
function onMouse(e: MouseEvent) {
  if (e.button !== 3) return;
  e.preventDefault();
  if (e.type === "mouseup") back();
}

/**
 * While `action` is given, Back calls it. Pass null when there's nowhere to go back to (or the
 * page is out of sight). The handler can change from render to render; only its presence matters.
 */
export function useBack(action: (() => void) | null) {
  const latest = useRef(action);
  latest.current = action;
  const on = !!action;
  useEffect(() => {
    if (!on) return;
    const entry = { run: () => latest.current?.() };
    actions.push(entry);
    if (actions.length === 1) {
      window.addEventListener("keydown", onKey);
      window.addEventListener("mousedown", onMouse);
      window.addEventListener("mouseup", onMouse);
    }
    return () => {
      actions.splice(actions.indexOf(entry), 1);
      if (!actions.length) {
        window.removeEventListener("keydown", onKey);
        window.removeEventListener("mousedown", onMouse);
        window.removeEventListener("mouseup", onMouse);
      }
    };
  }, [on]);
}
