// Small pieces search shares with the rest of the window (Request 57): asking for search from a
// page's own field or help, and bringing a destination's control into view once its page is there.
import type { Scope } from "./contract";
import { ANCHORS } from "./routes";

/** What a page asks search to open with: a local field's text, or Help's "Search Learn". */
export type SearchRequestDetail = {
  /** Copied from the local field; the field keeps its own text and state for Back. */
  text?: string;
  scope?: Scope;
  /** Help's page: its lessons and words come first in Learn. */
  helpPage?: "budget" | "transactions" | "accounts" | "reports";
  /** The control to give the keyboard back to on close. */
  invoker?: HTMLElement | null;
};
const EVENT = "lb:search:open";
/** Opens global search (SearchHost listens). Nothing is kept: the text lives only in the dialog. */
export function requestSearch(detail: SearchRequestDetail = {}) {
  window.dispatchEvent(new CustomEvent<SearchRequestDetail>(EVENT, { detail }));
}
export function onSearchRequest(listener: (detail: SearchRequestDetail) => void) {
  const handler = (e: Event) => listener((e as CustomEvent<SearchRequestDetail>).detail ?? {});
  window.addEventListener(EVENT, handler);
  return () => window.removeEventListener(EVENT, handler);
}

/** A schedule (and its date) to bring into view the next time the Scheduled list opens. */
let scheduleFocus: { scheduleId: string; dueDate?: string } | null = null;
/** Search's way to a schedule: the list opens at it, highlighted a moment, nothing selected or entered. */
export function requestScheduleFocus(request: { scheduleId: string; dueDate?: string } | null) {
  scheduleFocus = request;
}
/** The Scheduled list takes the request as it opens (SchedulesModal). */
export function takeScheduleFocus() {
  const request = scheduleFocus;
  scheduleFocus = null;
  return request;
}

const selectorOf = (anchor: string) => {
  if (ANCHORS[anchor]) return ANCHORS[anchor];
  const [head, rest] = [anchor.split(":")[0], anchor.slice(anchor.indexOf(":") + 1)];
  if (head === "group" && rest) return `[data-group="${CSS.escape(rest)}"]`;
  return `[data-search-anchor="${CSS.escape(anchor)}"]`;
};

/**
 * Brings an anchor into view once it's on the page (a page may still be opening): scrolled to,
 * focused if it can be, and marked a moment. `schedules[:id[:date]]` opens the register's
 * Scheduled list at that schedule; nothing is entered, skipped or selected. Gives up after `wait` ms.
 */
export function focusAnchor(anchor: string, wait = 1500): Promise<boolean> {
  const started = Date.now();
  let target = anchor;
  if (anchor.startsWith("schedules")) {
    const [, scheduleId, dueDate] = anchor.split(":");
    if (scheduleId) requestScheduleFocus({ scheduleId, ...(dueDate ? { dueDate } : {}) });
    target = "schedules";
  }
  return new Promise((resolve) => {
    const look = () => {
      const found = document.querySelector<HTMLElement>(selectorOf(target));
      // A wrapper with no box of its own (`.search-anchor`, display: contents) can't be scrolled
      // to or outlined: the setting it wraps stands for it.
      const el = found && getComputedStyle(found).display === "contents" ? ((found.firstElementChild as HTMLElement | null) ?? found) : found;
      if (el) {
        if (target === "schedules") el.click();
        else {
          const folded = el.closest("details");
          if (folded && !folded.open) folded.open = true;
          el.scrollIntoView?.({ block: "center" });
          const focusable = el.matches("button, a, input, select, textarea, [tabindex]") ? el : el.querySelector<HTMLElement>("button, a, input, select, textarea, [tabindex]");
          focusable?.focus({ preventScroll: true });
          el.classList.add("search-highlight");
          setTimeout(() => el.classList.remove("search-highlight"), 2400);
        }
        return resolve(true);
      }
      if (Date.now() - started > wait) {
        requestScheduleFocus(null);
        return resolve(false);
      }
      setTimeout(look, 50);
    };
    // After the page's own render.
    setTimeout(look, 0);
  });
}
