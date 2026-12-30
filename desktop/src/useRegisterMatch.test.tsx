/**
 * The register's typing on the shared matcher (useRegisterMatch.ts; Search UrBudget, Request 57,
 * check S05): one engine call per change of the field, sent as the field changes; the last rows
 * stay until the next matches arrive; the list is worked out once per answer; and a reply to a
 * query no longer asked is never shown.
 */
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import fixture from "../../shared/fixtures/search-register.json";

// The register's renders, counted through its toolbar, which renders with it each time.
let renders = 0;
vi.mock("./RegisterToolbar", async (original) => {
  const real = await original<typeof import("./RegisterToolbar")>();
  return { ...real, RegisterToolbar: (props: Parameters<typeof real.RegisterToolbar>[0]) => (renders++, real.RegisterToolbar(props)) };
});
import { Register } from "./Register";
import { ToastProvider } from "./ui";
import { standInRegisterReads, type RegisterMatches, type RegisterReads } from "./registerReads";
import { registerStandIn } from "./testEngine";
import type { Budget } from "./types";

const sample = () => structuredClone(fixture.budget) as unknown as Budget;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date(`${fixture.today}T12:00:00`) });
  localStorage.clear();
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  standInRegisterReads(registerStandIn());
});

/** The engine's reads, each query's reply held until the test lets it go. */
function held() {
  const engine = registerStandIn({ later: true });
  const asked: { text: string; answer: () => Promise<void> }[] = [];
  const reads: RegisterReads = {
    prepare: engine.prepare,
    release: engine.release,
    query: (handle, query, account, today) =>
      new Promise<RegisterMatches>((resolve, reject) => {
        asked.push({ text: query.text, answer: () => act(() => engine.query(handle, query, account, today).then(resolve, reject)) });
      }),
  };
  standInRegisterReads(reads);
  return { asked, answer: (text: string) => asked.find((a) => a.text === text)!.answer() };
}

function setup() {
  render(
    <ToastProvider>
      <Register budget={sample()} accountId="all" edit={() => {}} transform={async () => {}} onEdit={() => {}} />
    </ToastProvider>,
  );
}
const shown = () =>
  new Set(
    screen
      .getAllByRole("row")
      .filter((r) => r.hasAttribute("aria-selected"))
      .map((r) => r.id.replace(/^reg-/, "").split(":")[0]),
  );
const count = () => document.querySelector(".register-toolbar .count")!;
const search = (text: string) => fireEvent.change(screen.getByRole("combobox", { name: "Search transactions" }), { target: { value: text } });
const everything = ["other", "small", "mixed", "credit", "legs", "dinner", "hotel", "payback"];

it("asks once per change of the field, as it changes, and shows only the reply to the query still asked", async () => {
  const engine = held();
  setup();
  search("Maple");
  await waitFor(() => expect(engine.asked.map((a) => a.text)).toEqual(["Maple"]));
  await engine.answer("Maple");
  expect(shown()).toEqual(new Set(["other", "small", "mixed"]));
  expect(count().getAttribute("aria-busy")).toBeNull();

  // Two keys before either reply: each is asked once, at once, and the last rows stay meanwhile.
  search("Harbor");
  expect(engine.asked.map((a) => a.text)).toEqual(["Maple", "Harbor"]);
  search("Lakeside");
  expect(engine.asked.map((a) => a.text)).toEqual(["Maple", "Harbor", "Lakeside"]);
  expect(shown()).toEqual(new Set(["other", "small", "mixed"]));
  expect(count().getAttribute("aria-busy")).toBe("true");

  await engine.answer("Lakeside");
  expect(shown()).toEqual(new Set(["hotel"]));
  expect(count().getAttribute("aria-busy")).toBeNull();
  // The older query's reply, arriving late, is never shown.
  await engine.answer("Harbor");
  expect(shown()).toEqual(new Set(["hotel"]));
  expect(count().textContent).toBe("1 transaction");
  expect(engine.asked).toHaveLength(3);
});

it("works the list out once per answer: the field's own render, then the answer's", async () => {
  const engine = held();
  setup();
  search("Maple");
  await waitFor(() => expect(engine.asked).toHaveLength(1));
  await engine.answer("Maple");
  await waitFor(() => expect(count().getAttribute("aria-busy")).toBeNull());

  renders = 0;
  search("Harbor");
  // The field's change: one render, with the engine already asked.
  expect(engine.asked.map((a) => a.text)).toEqual(["Maple", "Harbor"]);
  expect(renders).toBe(1);
  await engine.answer("Harbor");
  expect(shown()).toEqual(new Set(["dinner"]));
  // The answer: one more render, of the new list, and none for a deferred text.
  expect(renders).toBe(2);
});

it("clears without asking, and from an empty field keeps every row until the first matches arrive", async () => {
  const engine = held();
  setup();
  search("Maple");
  await waitFor(() => expect(engine.asked).toHaveLength(1));
  await engine.answer("Maple");
  expect(shown()).toEqual(new Set(["other", "small", "mixed"]));

  search("");
  await waitFor(() => expect(shown()).toEqual(new Set(everything)));
  expect(engine.asked).toHaveLength(1);
  expect(count().getAttribute("aria-busy")).toBeNull();

  // Not Maple's matches from before, and not an empty list: every row, until Harbor's arrive.
  search("Harbor");
  expect(engine.asked.map((a) => a.text)).toEqual(["Maple", "Harbor"]);
  expect(shown()).toEqual(new Set(everything));
  expect(count().getAttribute("aria-busy")).toBe("true");
  await engine.answer("Harbor");
  expect(shown()).toEqual(new Set(["dinner"]));
});

it("opened on filters, shows only what they find: never every row first, and never that nothing matches", async () => {
  const engine = held();
  const register = (accountId: string, initialFilter?: { payee: string }) => (
    <ToastProvider>
      <Register budget={sample()} accountId={accountId} initialFilter={initialFilter} edit={() => {}} transform={async () => {}} onEdit={() => {}} />
    </ToastProvider>
  );
  const maple = { payee: sample().transactions.find((t) => t.id === "small")!.payee! };
  const view = render(register("all", maple));
  await waitFor(() => expect(engine.asked).toHaveLength(1));
  // The engine has the budget and is finding them: no rows, no count and no "none match" yet.
  expect(shown()).toEqual(new Set());
  expect(screen.queryByText("No transactions match these filters.")).toBeNull();
  expect(count().textContent).toBe("");
  await engine.asked[0].answer();
  const found = shown();
  expect(found.has("small")).toBe(true);
  expect(found.size).toBeLessThan(everything.length);

  // Another account shows its own rows at once, not what matched on this one.
  const account = sample().transactions.find((t) => t.id === "dinner")!.accountId;
  view.rerender(register(account));
  expect(shown().has("dinner")).toBe(true);
});
