import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { requestChanges } from "../src/request-rules.mjs";
import { app } from "../src/index";
import { testEnv, type TestEnv } from "./fakes";

// The test environment is local development, where the admin API is open as dev@localhost and
// changes must come from a localhost page.
let env: TestEnv;
beforeEach(async () => {
  env = await testEnv();
  vi.stubGlobal("fetch", vi.fn(() => { throw new Error("Requests never call another service."); }));
});
afterEach(() => vi.unstubAllGlobals());

const ORIGIN = { Origin: "http://localhost" };
const call = (path: string, init: RequestInit = {}) => app.request(`/api/v1/admin/requests${path}`, init, env);
const send = (method: string, path: string, body: unknown, headers: Record<string, string> = ORIGIN) =>
  call(path, { method, headers: { "Content-Type": "application/json", ...headers }, body: JSON.stringify(body) });
const json = async <T = Record<string, any>>(response: Response | Promise<Response>) => (await (await response).json()) as T;

const vitoria = {
  source: "email",
  name: "Vitória",
  contact: " Vitoria@Example.com ",
  appVersion: "iOS 1.0.8",
  words: "Is it possible to set a day for the monthly ones?",
  askedAt: "2026-12-05T22:43:00Z",
};

async function add(body: Record<string, unknown>) {
  const response = await send("POST", "", body);
  expect(response.status).toBe(201);
  return (await json(response)).request as { id: number };
}

describe("requests", () => {
  it("adds a request with who asked, and lists open ones most-asked first", async () => {
    const day = await add({ title: "Pick a due day for monthly targets", platforms: "ios, desktop,android", ask: vitoria });
    const bar = await add({ title: "Apply button squashed with 5+ categories", kind: "problem", platforms: ["android"], ask: { source: "us" } });
    await send("POST", `/${bar.id}/asks`, { source: "google_play", words: "Button is tiny" });
    await send("POST", `/${bar.id}/asks`, { source: "app_store" });
    await add({ title: "Old idea", status: "declined" });

    const list = await json(call(""));
    expect(list.requests.map((r: { id: number }) => r.id)).toEqual([bar.id, day.id]);
    expect(list.requests[0]).toMatchObject({ kind: "problem", platforms: "android", status: "new", asks: 3, untold: 0 });
    expect(list.requests[1]).toMatchObject({ kind: "feature", platforms: "desktop,android,ios", asks: 1, untold: 1 });
    expect(list.counts).toEqual({ open: 2, shipped: 0, declined: 1, all: 3 });
    expect((await json(call("?view=declined"))).requests.map((r: { title: string }) => r.title)).toEqual(["Old idea"]);
    expect((await json(call("?kind=problem"))).requests).toHaveLength(1);

    const one = await json(call(`/${day.id}`));
    expect(one.request).toMatchObject({ title: "Pick a due day for monthly targets", details: "", shippedIn: "" });
    expect(one.asks).toEqual([
      {
        id: expect.any(Number),
        askedAt: "2026-12-05T22:43:00.000Z",
        source: "email",
        name: "Vitória",
        contact: "vitoria@example.com",
        appVersion: "iOS 1.0.8",
        words: "Is it possible to set a day for the monthly ones?",
        toldAt: null,
      },
    ]);
  });

  it("finds requests by their words, taking % and _ literally", async () => {
    const day = await add({ title: "Pick a due day", ask: vitoria });
    await add({ title: "100% done_ish", details: "Something else" });
    expect((await json(call("?q=monthly%20ones"))).requests.map((r: { id: number }) => r.id)).toEqual([day.id]);
    expect((await json(call("?q=%25"))).requests.map((r: { title: string }) => r.title)).toEqual(["100% done_ish"]);
    // As a wildcard, d_e would match "due".
    expect((await json(call("?q=d_e"))).requests).toHaveLength(0);
  });

  it("ships a request, counts who to tell, and marks them told", async () => {
    const day = await add({ title: "Pick a due day", ask: vitoria });
    await send("POST", `/${day.id}/asks`, { source: "us" });
    const shipped = await send("PATCH", `/${day.id}`, { status: "shipped", shippedIn: "iOS 1.0.9" });
    expect(shipped.status).toBe(200);
    expect((await json(shipped)).request).toMatchObject({ status: "shipped", shippedIn: "iOS 1.0.9" });

    const list = await json(call("?view=shipped"));
    expect(list.toTell).toBe(1);
    expect(list.requests[0]).toMatchObject({ asks: 2, untold: 1 });
    expect((await json(call(""))).requests).toHaveLength(0);

    const ask = (await json(call(`/${day.id}`))).asks.find((a: { contact: string }) => a.contact);
    expect((await send("PATCH", `/${day.id}/asks/${ask.id}`, { told: true })).status).toBe(200);
    expect((await json(call(`/${day.id}`))).asks.find((a: { id: number }) => a.id === ask.id).toldAt).toEqual(expect.any(String));
    expect((await json(call("?view=shipped"))).toTell).toBe(0);
  });

  it("removes one ask, or a whole request with its asks", async () => {
    const day = await add({ title: "Pick a due day", ask: vitoria });
    const [ask] = (await json(call(`/${day.id}`))).asks;
    expect((await send("DELETE", `/${day.id + 1}/asks/${ask.id}`, {})).status).toBe(404);
    expect((await send("DELETE", `/${day.id}/asks/${ask.id}`, {})).status).toBe(200);
    expect((await json(call(`/${day.id}`))).asks).toEqual([]);

    await send("POST", `/${day.id}/asks`, vitoria);
    expect((await send("DELETE", `/${day.id}`, {})).status).toBe(200);
    expect((await call(`/${day.id}`)).status).toBe(404);
    expect(env.DB.sqlite.prepare("SELECT COUNT(*) AS n FROM request_asks").get()).toEqual({ n: 0 });
  });

  it("logs each change by id, never the requester's words or address", async () => {
    const day = await add({ title: "Pick a due day", ask: vitoria });
    // As the admin page saves: every field, though only two differ.
    await send("PATCH", `/${day.id}`, { title: "Pick a due day", kind: "feature", platforms: [], status: "planned", shippedIn: "", details: "Engine supports goal_day" });
    // Saving again with nothing different changes and logs nothing.
    expect((await send("PATCH", `/${day.id}`, { title: "Pick a due day", status: "planned" })).status).toBe(200);
    const [ask] = (await json(call(`/${day.id}`))).asks;
    await send("PATCH", `/${day.id}/asks/${ask.id}`, { told: true });
    const entries = env.DB.sqlite.prepare("SELECT admin, action, detail FROM admin_log ORDER BY id").all();
    expect(entries).toEqual([
      { admin: "dev@localhost", action: "add_request", detail: `#${day.id}` },
      { admin: "dev@localhost", action: "update_request", detail: `#${day.id}: details, status planned` },
      { admin: "dev@localhost", action: "told_request_ask", detail: `#${day.id}, ask ${ask.id}` },
    ]);
    expect(JSON.stringify(entries)).not.toMatch(/vitoria|monthly ones/i);
  });

  it("takes today's date from east of UTC, where it's still yesterday in UTC", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-12-05T23:00:00Z")); // 02:00 on the 6th in Riyadh
    try {
      const day = await add({ title: "Pick a due day", ask: { source: "email", askedAt: "2026-12-06" } });
      expect((await json(call(`/${day.id}`))).asks[0].askedAt).toBe("2026-12-05T23:00:00.000Z");
    } finally {
      vi.useRealTimers();
    }
  });

  it("refuses bad input with a message a person can act on", async () => {
    const bad = async (body: unknown, code: string, method = "POST", path = "") => {
      const response = await send(method, path, body);
      expect(response.status).toBe(400);
      expect(await json(response)).toMatchObject({ error: code });
    };
    await bad({}, "missing_title");
    await bad({ title: "  " }, "missing_title");
    await bad({ title: "x".repeat(201) }, "invalid_title");
    await bad({ title: "Ok", kind: "bug" }, "invalid_kind");
    await bad({ title: "Ok", platforms: "ios,windows" }, "invalid_platforms");
    await bad({ title: "Ok", ask: { name: "No source" } }, "missing_source");
    await bad({ title: "Ok", ask: { source: "email", contact: "not an email" } }, "invalid_contact");
    await bad({ title: "Ok", ask: { source: "email", askedAt: "2999-01-01" } }, "invalid_askedAt");
    const day = await add({ title: "Ok", ask: { source: "us" } });
    await bad({}, "nothing_to_change", "PATCH", `/${day.id}`);
    await bad({ status: "done" }, "invalid_status", "PATCH", `/${day.id}`);
    const [ask] = (await json(call(`/${day.id}`))).asks;
    await bad({ told: "yes" }, "invalid_told", "PATCH", `/${day.id}/asks/${ask.id}`);
    expect((await send("PATCH", `/${day.id}/asks/${ask.id + 1}`, { told: true })).status).toBe(404);
    expect((await call("/abc")).status).toBe(404);
    expect((await call("?view=everything")).status).toBe(400);
    // Nothing half-made from the refusals.
    expect(env.DB.sqlite.prepare("SELECT COUNT(*) AS n FROM requests").get()).toEqual({ n: 1 });
  });

  it("needs an admin, and changes only from the admin page itself", async () => {
    expect((await send("POST", "", { title: "From elsewhere" }, { Origin: "https://evil.example" })).status).toBe(403);
    env.DEV_LOGIN_CODES = undefined;
    expect((await call("")).status).toBe(403);
    expect((await send("POST", "", { title: "Anyone" })).status).toBe(403);
    expect(env.DB.sqlite.prepare("SELECT COUNT(*) AS n FROM requests").get()).toEqual({ n: 0 });
  });
});

it("shares the no-op rule between the admin page and CLI, including shipped versions", () => {
  const current = { status: "shipped", shippedIn: "2.1" };
  expect(requestChanges(current, current)).toEqual([]);
  expect(requestChanges({ ...current, title: "Updated" }, current)).toEqual([["title", "Updated"]]);
});
