/// <reference types="vite/client" />
// S11 on the desktop (Search UrBudget, Request 57): every place a destination's handler brings
// into view is somewhere on a page. An anchor is a selector in ANCHORS or a `data-search-anchor`
// some page sets; without one, focusAnchor gives up and the person lands on the page with nothing
// focused or marked. A gap listed below would have no desktop control to point at yet: each one is
// an open S11 failure, and this test fails when one is closed (take it off the list) or a new one
// appears. None today: the four the desktop had no control for are the phones' only, and movement
// history, snoozing and forecast treatment come only with a category here (requiredOn.desktop;
// reports/checks-engine.md, S11).
import { expect, it } from "vitest";
import fixture from "../../../shared/fixtures/search-destinations.json";
import { ANCHORS, HANDLERS, route, type SearchNav } from "./routes";

const KNOWN_GAPS: Record<string, string> = {};

type Spec = { id: string; platforms: string[]; required: string[]; requiredOn?: { desktop?: string[] } };
const destinations = (fixture as { destinations: Spec[] }).destinations.filter((d) => d.platforms.includes("desktop"));
// What the engine sends the desktop with: the registry's required arguments and the desktop's own.
const required = new Map(destinations.map((d) => [d.id, [...d.required, ...(d.requiredOn?.desktop ?? [])]]));

const sources = Object.entries(import.meta.glob("../**/*.tsx", { query: "?raw", import: "default", eager: true }) as Record<string, string>)
  .filter(([file]) => !/\.test\.|\/search\/routes/.test(file))
  .map(([, text]) => text)
  .join("\n");

/** Each handler's anchor, as it calls the window with the fixture's sample arguments, and with only what it requires. */
function anchorsOf(args: Record<string, unknown>): string[] {
  const found: string[] = [];
  let key = "";
  const nav = new Proxy({} as Record<string, unknown>, {
    get(_t, name: string) {
      if (name === "hasBudget") return true;
      if (name === "accounts") return () => [{ id: "checking", name: "Checking" }];
      if (name === "helpPage") return () => "budget";
      if (name === "savedView" || name === "attention") return () => true;
      return (...a: unknown[]) => {
        const option = a.find((x) => !!x && typeof x === "object" && "anchor" in (x as object)) as { anchor?: string } | undefined;
        const anchor =
          option?.anchor ??
          (name === "settings" && a[1] ? `settings.${a[1]}` : name === "learnPage" && a[0] ? `learn.${a[0]}` : name === "page" ? (a[1] as string) : name === "register" ? (a[2] as string) : undefined);
        // An action that opens its own control (a popover, a selection) needs no anchor.
        const acts = !!(option as { action?: unknown } | undefined)?.action;
        if (anchor && !acts) found.push(`${key} -> ${anchor}`);
      };
    },
  }) as unknown as SearchNav;
  for (const k of Object.keys(HANDLERS)) {
    // Only as the engine sends it: with the arguments its registry entry requires.
    if ((required.get(k) ?? []).some((name) => !(name in args))) continue;
    key = k;
    const result = route({ key: k, args } as never, nav);
    if (result.kind === "pickAccount") result.then("checking");
  }
  return found;
}

const resolves = (entry: string) => {
  const anchor = entry.split(" -> ")[1];
  if (ANCHORS[anchor]) return true;
  const head = anchor.split(":")[0];
  if (head === "group") return sources.includes("data-group={name}");
  if (head === "schedules") return true; // the Scheduled list's own button (ANCHORS.schedules), at that schedule
  return sources.includes(`data-search-anchor="${anchor}"`) || (anchor.includes(":") && sources.includes(`data-search-anchor={\`${anchor.slice(0, anchor.indexOf(":") + 1)}`));
};

it("brings every destination's anchor into view, apart from the listed gaps", () => {
  const sample = { accountId: "checking", categoryId: "food", group: "Everyday", month: "2026-12", transactionId: "mixed", scheduleId: "electric", dueDate: "2026-12-17", symbol: "VTI", learnKind: "term", learnId: "available" };
  const entries = [...new Set([...anchorsOf(sample), ...anchorsOf({})])];
  expect(entries.length).toBeGreaterThan(40);
  const missing = entries.filter((e) => !resolves(e)).sort();
  expect(missing).toEqual(Object.keys(KNOWN_GAPS).sort());
  // The fixture's desktop keys are the ones checked.
  expect(destinations.every((d) => HANDLERS[d.id])).toBe(true);
});

it("points ANCHORS only at classes and attributes the pages set", () => {
  for (const [anchor, selector] of Object.entries(ANCHORS)) {
    for (const cls of selector.match(/\.[a-z][\w-]*/g) ?? []) expect(sources, `${anchor}: ${cls}`).toMatch(new RegExp(`["\` ]${cls.slice(1)}["\` ]`));
    for (const attr of selector.match(/\[([\w-]+)/g) ?? []) if (attr !== "[role") expect(sources, `${anchor}: ${attr}`).toContain(`${attr.slice(1)}=`);
  }
});

it("lands snoozing on the category's Snooze button and forecast treatment on its target editor's field (window follow-up 1)", () => {
  // Their handlers select the category or open its target editor (an action) and name what to bring into view.
  for (const key of ["budget.snooze", "budget.forecastTreatment"]) {
    let anchor: string | undefined;
    const nav = new Proxy({} as Record<string, unknown>, {
      get: (_t, name: string) => (name === "budget" ? (o: { anchor?: string }) => void (anchor = o.anchor) : () => undefined),
    }) as unknown as SearchNav;
    route({ key, args: { categoryId: "rent", month: "2026-12" } } as never, nav);
    expect(anchor, key).toBeTruthy();
    expect(sources, `${key} -> ${anchor}`).toContain(`data-search-anchor="${anchor}"`);
  }
});
