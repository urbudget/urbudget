import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { Household } from "./Household";
import { engineCall } from "./engineCall";
import { ToastProvider, forgetPages } from "./ui";

vi.mock("./engineCall", async importOriginal => ({ ...await importOriginal<typeof import("./engineCall")>(), engineCall: vi.fn() }));
const call = vi.mocked(engineCall);
const email = "me@example.test";
const changed = vi.fn(async () => {});
const view = (unlocked = true) => <ToastProvider><Household email={email} unlocked={unlocked} changed={changed} /></ToastProvider>;
const press = async (name: string | RegExp) => fireEvent.click(await screen.findByRole("button", { name }));
const inDialog = (name: string) => fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name }));
const sent = (action: string) => call.mock.calls.filter(([method, p]) => method === "sync_membership" && p?.action === action).map(([, p]) => p);
afterEach(() => { cleanup(); vi.resetAllMocks(); forgetPages(); });

/** The engine: `panel()` is what the list says now, `replies` what each action answers. */
function engine(panel: () => object, replies: Record<string, object | (() => object)> = {}) {
  call.mockImplementation(async (method: string, params?: Record<string, unknown>) => {
    if (method === "sync_household") return panel() as never;
    const reply = replies[String(params?.action)] ?? {};
    return (typeof reply === "function" ? reply() : reply) as never;
  });
}
const act = (label: string, request: object, more: object = {}) => ({ label, request, ...more });
const invites = [
  act("Viewer", { action: "invite", uid: "u", mine: "g", roster: 6, role: "viewer" }, { detail: "Can see everything." }),
  act("Editor", { action: "invite", uid: "u", mine: "g", roster: 6, role: "editor" }, { detail: "Can change everything." }),
];
const lina = {
  title: "lina@example.test", role: "editor", info: "Editor", about: "Can change everything.",
  actions: [
    act("Viewer", { action: "role", role: "viewer", grant: "l", roster: 6 }, { detail: "Can see everything." }),
    act("Remove access", { action: "remove", grant: "l", roster: 6 }, { confirm: "Remove lina@example.test?", detail: "They lose access.", destructive: true }),
  ],
};
const noor = {
  title: "noor@example.test", role: "viewer", info: "Viewer", tag: "Invited", note: "The invitation works until Dec 29.",
  actions: [act("Show invitation", { action: "code", grant: "n", email: "noor@example.test" }), act("Withdraw invitation", { action: "remove", grant: "n" }, { confirm: "Withdraw it?", destructive: true })],
};
const family = { uid: "u", id: "b", title: "Family", shared: true, role: "owner", info: "Owner", summary: "Shared with 1 person", actions: invites, people: [lina, noor] };
const issued = { invitation: "urbudget://join/1/x", message: "Join me: urbudget://join/1/x", notice: "Send it privately.", person: "them@example.test", qr: { size: 1, modules: "1" } };

it("invites with the chosen role, and puts the invitation away on lock", async () => {
  engine(() => ({ rows: [family], join: "Invitation", setup: "" }), { invite: issued });
  const page = render(view());
  await press("Invite someone");
  fireEvent.change(screen.getByLabelText(/Their email/), { target: { value: " them@example.test " } });
  fireEvent.click(screen.getByRole("radio", { name: /Editor/ }));
  inDialog("Create invitation");
  await screen.findByText("Send it privately.");
  expect(sent("invite")).toEqual([{ ...invites[1].request, forEmail: email, email: "them@example.test" }]);
  expect((screen.getByLabelText("Invitation") as HTMLTextAreaElement).value).toBe(issued.message);
  expect(screen.getByRole("img", { name: "QR code of the invitation" })).toBeTruthy();
  engine(() => ({ rows: [], setup: "" }));
  page.rerender(view(false));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.queryByText("Family")).toBeNull();
});

it("changes a role at once, asks before removing someone, and shows an invitation again", async () => {
  engine(() => ({ rows: [family], setup: "" }), { code: { ...issued, person: "noor@example.test" } });
  render(view());
  await press("lina@example.test: Editor. Change role");
  fireEvent.click(await screen.findByRole("menuitem", { name: /Viewer/ }));
  await waitFor(() => expect(sent("role")).toEqual([{ ...lina.actions[0].request, forEmail: email }]));
  await waitFor(() => expect(changed).toHaveBeenCalledWith(true));

  await waitFor(() => expect((screen.getByRole("button", { name: "More for lina@example.test" }) as HTMLButtonElement).disabled).toBe(false));
  await press("More for lina@example.test");
  fireEvent.click(await screen.findByRole("menuitem", { name: "Remove access" }));
  const question = await screen.findByRole("dialog", { name: "Remove lina@example.test?" });
  expect(sent("remove")).toEqual([]);
  expect(within(question).getByRole("button", { name: "Remove access" }).className).toContain("danger");
  inDialog("Remove access");
  await waitFor(() => expect(sent("remove")).toHaveLength(1));

  await waitFor(() => expect((screen.getByRole("button", { name: "Show invitation" }) as HTMLButtonElement).disabled).toBe(false));
  await press("Show invitation");
  expect(await screen.findByRole("dialog", { name: "Invitation for noor@example.test" })).toBeTruthy();
});

it("goes on to inviting once a budget is shared", async () => {
  const promote = act("Share budget", { action: "promote", uid: "u" }, { confirm: "Share “Family”?", detail: "Update all devices first." });
  let passes = 0;
  changed.mockImplementation(async () => { passes++; });
  // The first pass makes it a shared budget; only the second lets people in.
  engine(() => ({ rows: [passes < 1 ? { ...family, shared: false, actions: [promote], people: [] } : { ...family, actions: passes < 2 ? [] : invites, people: [] }], setup: "" }));
  render(view());
  await press("Share a budget");
  fireEvent.click(await screen.findByRole("menuitem", { name: "Family" }));
  expect(sent("promote")).toEqual([]);
  inDialog("Share budget");
  expect(await screen.findByRole("dialog", { name: "Invite to “Family”" })).toBeTruthy();
  expect(passes).toBe(2);
});

it("shows who invited before joining, and finishes by itself once sync is set up", async () => {
  const preview = { title: "owner@example.test", info: "Viewer", about: "You can see everything.", note: "Only join if you trust the sender.",
    actions: [act("Join budget", { action: "accept" }), act("Decline invitation", { action: "decline" }, { confirm: "Decline?", destructive: true })] };
  let ready = false;
  engine(() => ({ rows: [], join: "Invitation", setup: "Turn on sync here to join." }), { preview: { preview }, accept: () => (ready ? { uid: "u" } : { needsSync: true }) });
  const page = render(view(false));
  await press("Join a budget");
  fireEvent.change(screen.getByLabelText(/Paste the invitation/), { target: { value: " private-code " } });
  inDialog("Continue");
  await screen.findByRole("dialog", { name: "owner@example.test invited you" });
  expect(sent("accept")).toEqual([]);
  // Changing one's mind about declining comes back to who invited.
  inDialog("Decline invitation");
  inDialog("Cancel");
  inDialog("Join budget");
  expect(await screen.findByText("Turn on sync here to join.")).toBeTruthy();
  expect(changed).toHaveBeenCalledWith(false);
  ready = true;
  page.rerender(view(true));
  await waitFor(() => expect(sent("accept")).toHaveLength(2));
  for (const params of sent("accept")) expect(params).toEqual({ action: "accept", forEmail: email, invitation: "private-code" });
  await screen.findByText(/You've joined/);
  expect(sent("decline")).toEqual([]);
});

it("checks an invitation again when it was withdrawn after preview", async () => {
  const preview = { title: "owner@example.test", info: "Viewer", actions: [act("Join budget", { action: "accept" })] };
  engine(() => ({ rows: [], join: "Invitation" }), {
    preview: { preview },
    accept: () => { throw new Error("This invitation was withdrawn."); },
  });
  render(view());
  await press("Join a budget");
  fireEvent.change(screen.getByLabelText(/Paste the invitation/), { target: { value: "original" } });
  inDialog("Continue");
  await screen.findByRole("dialog", { name: "owner@example.test invited you" });
  inDialog("Join budget");
  const input = await screen.findByLabelText(/Paste the invitation/);
  expect((input as HTMLTextAreaElement).value).toBe("original");
  expect(screen.getByText(/invitation was withdrawn/)).toBeTruthy();
  fireEvent.change(input, { target: { value: "replacement" } });
  expect(screen.queryByText(/invitation was withdrawn/)).toBeNull();
  inDialog("Continue");
  await screen.findByRole("dialog", { name: "owner@example.test invited you" });
  expect(sent("preview").map(p => p?.invitation)).toEqual(["original", "replacement"]);
  expect(sent("accept")).toHaveLength(1);
});

it("says what a guest may do, and why an action failed", async () => {
  const leave = act("Leave budget", { action: "leave", grant: "g" }, { confirm: "Leave “Trip”?", detail: "You will need a new invitation.", destructive: true });
  engine(() => ({ rows: [{ title: "Trip", shared: true, role: "viewer", info: "Viewer", summary: "Shared with you", about: "You can see everything.", actions: [leave], people: [] }], setup: "" }),
    { leave: () => { throw new Error("Access changed. Refresh and try again."); } });
  render(view());
  await screen.findByText("Viewer · Shared with you");
  expect(screen.getByText("You can see everything.")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Invite someone" })).toBeNull();
  await press("Leave budget");
  inDialog("Leave budget");
  expect((await within(screen.getByRole("dialog")).findByRole("alert")).textContent).toContain("Access changed");
});

it("targets the budget selected in the library without switching the open ledger", async () => {
  const second = { ...family, uid:"u2", id:"other", title:"Trip" };
  engine(() => ({ rows:[family, second], setup:"" }));
  const open = vi.fn();
  render(<ToastProvider><Household email={email} budgetId="b" sharingId="other"
    unlocked changed={changed} open={open} /></ToastProvider>);
  const card = await screen.findByRole("article", {name:"Trip"});
  await waitFor(() => expect(document.activeElement).toBe(card));
  expect(screen.getAllByRole("article")[0]).toBe(card);
  expect(open).not.toHaveBeenCalled();
});
