import type { Budget } from "./types";

// Per-window policy, never a field of the saved budget. A symbol survives
// shallow patch copies but is invisible to JSON, exports and sync.
const limit = Symbol("authoringLimit");
type Format = Pick<Budget, "schemaVersion"> & { [limit]?: number };
export function setAuthoringLimit(b: Format | null, reply: unknown, base?: Format) {
  if (!b) return;
  const r = reply as { authoringLimit?: unknown; snapshot?: { authoringLimit?: unknown } };
  const value = r?.authoringLimit ?? r?.snapshot?.authoringLimit ?? base?.[limit];
  if (typeof value === "number" && b[limit] !== value) b[limit] = value;
}
const writable = (b?: Format | null) => Math.max(b?.schemaVersion ?? 2, b?.[limit] ?? 0);
export const supportsPlans = (b?: Format | null) => writable(b) >= 3;
export const supportsDeposits = (b?: Format | null) => writable(b) >= 5;
