import type { Budget } from "./types";

// The engine enforces the same floor when an edit is committed. This keeps
// unavailable editors out of menus but leaves upgraded budgets fully usable.
type Format = Pick<Budget, "schemaVersion">;
export const supportsPlans = (b?: Format | null) => (b?.schemaVersion ?? 2) >= 3;
export const supportsDeposits = (b?: Format | null) => (b?.schemaVersion ?? 2) >= 5;
