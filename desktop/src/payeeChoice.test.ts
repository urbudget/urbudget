import { expect, it } from "vitest";
import fixture from "../../shared/fixtures/payee-choices.json";
import {
  answered,
  cleared,
  committed,
  lookupKey,
  normalizePayee,
  picked,
  reevaluated,
  reset,
  restored,
  saving,
  typed,
  type CategoryChoice,
  type ChoiceDraft,
  type Direction,
  type PayeeChoices,
} from "./payeeChoice";
import { engineChoices } from "./payeeChoice.fixture";
import type { Budget } from "./types";

type Step = {
  do: string;
  payee?: string;
  direction?: Direction;
  context?: string;
  loaded?: boolean;
  categoryId?: string | null;
  draft?: Partial<ChoiceDraft>;
  expect: Partial<CategoryChoice>;
};
const projection = fixture.projection as unknown as PayeeChoices;

it("groups payees as the engine does", () => {
  for (const [text, normalized] of fixture.normalize) expect(normalizePayee(text)).toBe(normalized);
});

it("stands the engine in with the engine's own answer for the shared budget", () => {
  expect(engineChoices(fixture.budget as unknown as Budget)).toEqual(projection);
});

/** Runs a shared scenario (shared/fixtures/payee-choices.json), as the phones' tests do. */
function run(opening: Partial<CategoryChoice>, steps: Step[]) {
  let c = opening as CategoryChoice;
  return steps.map((step) => {
    const key = step.payee !== undefined ? lookupKey(step.context!, step.direction!, step.payee) : "";
    const answer = step.loaded === false ? null : projection;
    if (step.do === "commit") c = committed(c, key, answer);
    else if (step.do === "answer") c = answered(c, key, projection);
    else if (step.do === "type") c = typed(c);
    else if (step.do === "pick") c = picked(step.categoryId ?? null);
    else if (step.do === "clear") c = cleared();
    else if (step.do === "reevaluate") c = reevaluated(c, key, answer);
    else if (step.do === "save") c = saving(c, key, answer);
    else if (step.do === "reset") c = reset();
    else if (step.do === "restore") c = restored(step.draft);
    else throw new Error(`unknown step ${step.do}`);
    return { step, c };
  });
}

for (const scenario of fixture.scenarios) {
  it(`scenario: ${scenario.name}`, () => {
    for (const { step, c } of run(scenario.opening as Partial<CategoryChoice>, scenario.steps as Step[])) {
      const shown = { categoryId: c.categoryId, provenance: c.provenance, subcategoryId: c.subcategoryId ?? null };
      expect(shown, JSON.stringify(step)).toMatchObject(step.expect);
    }
  });
}
