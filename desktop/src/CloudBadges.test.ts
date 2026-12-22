import { createElement } from "react";
import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { SyncChip, syncLabel } from "./CloudBadges";
import type { Cloud, SyncReport, BudgetSync } from "./cloud";
const report = (...states: BudgetSync["state"][]): SyncReport => ({ at: "2026-10-28", state: "ok", message: null, openChanged: false, budgets: states.map((state, i) => ({ id: String(i), name: "Budget", state, device: null, updatedAt: null, message: null })) });
describe("truthful sync status", () => {
  it("does not label local-only or queued budgets synced", () => {
    expect(syncLabel(report("local_only"), "0")).toBe("Saved on this device");
    expect(syncLabel(report("waiting"), "0")).toBe("Waiting to sync");
    expect(syncLabel(report("synced"), "0", true)).toBe("Waiting to sync");
  });
  it("keeps the synced status alongside a passive funding note", () => {
    const done = report("merged");
    done.budgets[0].notes = ["The budget is short for February."];
    expect(syncLabel(done, "0")).toBe("Synced");
  });
  it("renders durable v2 waiting and paused phases", () => {
    expect(syncLabel({...report("queued"),state:"waiting"},"0")).toBe("Waiting to sync");
    expect(syncLabel(report("paused"),"0")).toBe("Sync paused");
    expect(syncLabel({...report("recovery"),state:"attention"},"0")).toBe("Sync needs you");
  });
  // A protocol 1 account's pass lists no budgets and asks for the move: the chip says the
  // account needs the person, never that the open budget is only on this device.
  it("asks for the person when a pass ends in attention with no budgets", () => {
    const move: SyncReport = { ...report(), state: "attention", message: "Move to the new sync in Sync settings to keep syncing. Your budgets are saved on this device." };
    expect(syncLabel(move, "0")).toBe("Sync needs you");
    expect(syncLabel(move, "0", true)).toBe("Sync needs you");
    expect(syncLabel(move)).toBe("Sync needs you");
    const cloud = { status: { email: "a@example.com", credentialStore: null, site: "", sync: { unlocked: true, protocol: 1, upgradeAvailable: true, last: move } }, syncing: false, activeBudgetId: "0", pending: false } as unknown as Cloud;
    render(createElement(SyncChip, { cloud, onOpen: () => {} }));
    const chip = screen.getByRole("button", { name: "Sync needs you" });
    expect(chip.className).toContain("trouble");
  });
  it("keeps real errors visible", () => {
    expect(syncLabel(report("queued", "error"), "0")).toBe("Sync needs you");
    expect(syncLabel(undefined, "0")).toBe("Sync");
    expect(syncLabel(report("synced"), "0")).toBe("Synced");
  });
});
