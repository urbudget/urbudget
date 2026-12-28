import { expect, it } from "vitest";
import { setAuthoringLimit, supportsDeposits, supportsPlans } from "./budgetFeatures";

it("uses window policy without exporting it or promoting a file on open", () => {
  const b = { schemaVersion: 2 };
  expect(supportsPlans(b)).toBe(false);
  setAuthoringLimit(b, { authoringLimit: 5 });
  expect(supportsDeposits({ ...b })).toBe(true);
  expect(supportsPlans(b)).toBe(true);
  expect(JSON.stringify(b)).toBe('{"schemaVersion":2}');
  expect(supportsDeposits(JSON.parse(JSON.stringify(b)))).toBe(false);
  setAuthoringLimit(b, { authoringLimit: 2 });
  expect(supportsPlans(b)).toBe(false);
  expect(supportsDeposits({schemaVersion:5})).toBe(true);
});
