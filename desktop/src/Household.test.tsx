import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { Household } from "./Household";
import { engineCall } from "./engineCall";

vi.mock("./engineCall", async importOriginal => ({ ...await importOriginal<typeof import("./engineCall")>(), engineCall: vi.fn() }));
const call = vi.mocked(engineCall);
const email = "me@example.test";
const changed = vi.fn(async () => {});
const view = (unlocked: boolean) => <Household email={email} unlocked={unlocked} changed={changed} />;
const open = () => fireEvent.click(screen.getByRole("button", {name:"Show"}));
const button = (name: string) => screen.findByRole("button", { name });
const confirm = (name: string) => fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", {name}));
afterEach(() => { cleanup(); vi.resetAllMocks(); });

it("holds an invitation through setup, and asks again before joining", async () => {
  const panel = {join:"Invitation",rows:[],setup:"Unlock and retry"};
  const preview = {title:"owner@example.test",info:"Viewer",actions:[{label:"Join",request:{action:"accept"}}]};
  call.mockResolvedValueOnce(panel).mockResolvedValueOnce({preview}).mockResolvedValueOnce({needsSync:true})
    .mockResolvedValueOnce(panel).mockResolvedValueOnce(panel).mockResolvedValueOnce({}).mockResolvedValueOnce(panel);
  const page = render(view(false));
  open();
  fireEvent.change(await screen.findByLabelText("Invitation"), {target:{value:"private-code"}});
  fireEvent.click(await button("Review"));
  fireEvent.click(await button("Join"));
  confirm("Join");
  expect(await screen.findByText("Unlock and retry")).toBeTruthy();
  expect(changed).toHaveBeenCalledWith(false);
  page.rerender(view(true));
  await waitFor(() => expect(call).toHaveBeenCalledTimes(5));
  fireEvent.click(await button("Join"));
  confirm("Join");
  await waitFor(() => expect(changed).toHaveBeenCalledWith(true));
  const accepts = call.mock.calls.filter(([,p])=>p?.action==="accept");
  expect(accepts).toHaveLength(2);
  for (const [,params] of accepts) expect(params).toEqual({action:"accept",forEmail:email,invitation:"private-code"});
  expect((await screen.findByLabelText("Invitation") as HTMLInputElement).value).toBe("");
});

it("keeps the confirmed target and roster, and closes the invitation on lock", async () => {
  const request = {action:"invite",uid:"u",mine:"g",roster:6,role:"viewer"};
  const panel = {rows:[{title:"Family",info:"Owner",actions:[{label:"Invite viewer",request}]}]};
  call.mockResolvedValueOnce(panel).mockResolvedValueOnce({invitation:"private-code",notice:"Pass it privately"}).mockResolvedValueOnce(panel).mockResolvedValueOnce({rows:[]});
  const page = render(view(true));
  open();
  fireEvent.click(await button("Invite viewer"));
  expect(call).toHaveBeenCalledTimes(1);
  fireEvent.change(await screen.findByLabelText("Email"), {target:{value:"them@example.test"}});
  confirm("Invite viewer");
  await screen.findByText("Pass it privately");
  expect(call).toHaveBeenCalledWith("sync_membership",{...request,forEmail:email,email:"them@example.test"});
  page.rerender(view(false));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.queryByDisplayValue("private-code")).toBeNull();
  expect(screen.queryByText("Family")).toBeNull();
});
