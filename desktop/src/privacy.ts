// Hide amounts in the app (F16): a choice kept on this computer, never in the budget, its backups,
// sync or the assistant's tools. While it's on, every amount the app writes shows as one constant
// mask, whatever the figure, its length or its sign. This file is the policy without React, so
// format.ts can apply it in `money()` itself; the components that show, reveal and conceal amounts
// are in ui/privacy.tsx.
//
// Usage (see ui/privacy.tsx for the components):
//   money(1234)                    → "1,234.00 SAR", or "•••" while amounts are hidden
//   exactMoney(1234)               → always "1,234.00 SAR": exports, search, stored text, inputs
//   compactMoney(123400)           → "1.2K", or "•••" while hidden (chart axes)
//   amountsHidden()                → the setting now, read before the first frame
//   setAmountsHidden(true)         → changes the setting only: no budget edit, no save, no sync
//
// A reveal (one field, one response, one review) is local to its component and lasts until it
// closes, the window goes to the background, another budget opens or the setting changes:
// `remaskEpoch()` moves on at each, and a reveal made in an older epoch no longer counts.
import { getPref, PREFS_EVENT, setPref } from "./prefs";

/** What an amount shows while amounts are hidden: the same for every figure, length and sign. */
export const MASK = "•••";

let hidden = readHidden();
let epoch = 0;
const listeners = new Set<() => void>();
const notify = () => listeners.forEach((listener) => listener());

function readHidden() {
  try {
    return !!getPref("hideAmounts");
  } catch {
    return false;
  }
}

/** Whether amounts are hidden in this window now. Read synchronously, so the first frame obeys it. */
export const amountsHidden = () => hidden;

/** Turns hiding on or off on this computer. Changes no budget, queues no save and no upload. */
export function setAmountsHidden(value: boolean) {
  setPref("hideAmounts", value);
}

/** Moves on whenever every reveal must end: the setting changing, the window leaving, another budget. */
export const remaskEpoch = () => epoch;

/** Ends every reveal: they show the mask again. */
export function remask() {
  epoch++;
  notify();
}

/** Calls `listener` when the setting changes or reveals end. Returns the unsubscribe. */
export function subscribePrivacy(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

const hidListeners = new Set<() => void>();
/**
 * Calls `listener` each time amounts go from shown to hidden by a change made in this window (the
 * header's eye, Settings, anything that calls `setAmountsHidden`), after the window has the new
 * setting: not when another window hid them. Returns the unsubscribe.
 */
export function subscribeHid(listener: () => void) {
  hidListeners.add(listener);
  return () => {
    hidListeners.delete(listener);
  };
}

let shownBudget: string | null = null;
/**
 * Called as a budget is shown (App, before any page renders, like `keepPagesFor`): opening
 * another one ends every reveal of the last, in this same render, and tells subscribers after it.
 */
export function remaskForBudget(budgetId: string) {
  if (shownBudget !== null && shownBudget !== budgetId) {
    epoch++;
    queueMicrotask(notify);
  }
  shownBudget = budgetId;
}

if (typeof window !== "undefined") {
  window.addEventListener(PREFS_EVENT, (e) => {
    const detail = (e as CustomEvent<{ key: string; value: unknown }>).detail;
    if (detail?.key !== "hideAmounts") return;
    const hid = !hidden && !!detail.value;
    hidden = !!detail.value;
    epoch++;
    notify();
    if (hid) hidListeners.forEach((listener) => listener());
  });
  // Another window of the app changed it.
  window.addEventListener("storage", () => {
    const next = readHidden();
    if (next === hidden) return;
    hidden = next;
    epoch++;
    notify();
  });
  // A window that's left (another app in front, minimized, or a system dialog over it) hides
  // what was revealed, so window switchers and screen sharing of an inactive window show masks.
  const leave = () => {
    if (hidden) remask();
  };
  window.addEventListener("blur", leave);
  if (typeof document !== "undefined")
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) leave();
    });
}

/** What's about to leave the app with real figures in it while amounts are hidden. */
export type RealValues = "export" | "copy";
type Ask = { kind: RealValues; answer: (go: boolean) => void };
let asking: Ask | null = null;
let askHost: ((ask: Ask | null) => void) | null = null;
/**
 * Before an export or a copy: while amounts are hidden, asks whether to go on, since the file or
 * the copied text keeps the real figures. While hidden, a missing prompt cannot authorize export.
 */
export function confirmRealValues(kind: RealValues): Promise<boolean> {
  if (!hidden) return Promise.resolve(true);
  if (!askHost) return Promise.resolve(false);
  asking?.answer(false);
  return new Promise((resolve) => {
    asking = {
      kind,
      answer: (go) => {
        asking = null;
        askHost?.(null);
        resolve(go);
      },
    };
    askHost?.(asking);
  });
}
/** PrivacyPrompt's hook into `confirmRealValues`. Returns the release. */
export function hostRealValuesPrompt(show: (ask: Ask | null) => void) {
  askHost = show;
  return () => {
    if (askHost === show) askHost = null;
    asking?.answer(false);
  };
}

/** For tests: the setting as stored, and a fresh epoch. */
export function resetPrivacyForTests() {
  hidden = readHidden();
  epoch = 0;
  shownBudget = null;
}
