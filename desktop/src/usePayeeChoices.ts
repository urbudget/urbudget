import { useEffect, useReducer } from "react";
import { api } from "./bridge";
import type { PayeeChoices } from "./payeeChoice";
import type { Budget } from "./types";

// The engine's answers (payeeChoices) by budget revision, shared by every editor open on it.
const answers = new WeakMap<Budget, PayeeChoices | Promise<PayeeChoices>>();
function ask(budget: Budget) {
  const known = answers.get(budget);
  if (known) return known;
  const asked = api.payeeChoices(budget);
  answers.set(budget, asked);
  asked.then(
    (found) => answers.set(budget, found),
    () => answers.delete(budget),
  );
  return asked;
}
/** The engine's suggestions for this revision of the budget; null until they come (or with no
 * budget: an editor that never suggests). One for an earlier revision is never used. */
export function usePayeeChoices(budget: Budget | null): PayeeChoices | null {
  const [, arrived] = useReducer((n: number) => n + 1, 0);
  useEffect(() => {
    if (!budget) return;
    const answer = ask(budget);
    if (!(answer instanceof Promise)) return arrived();
    let live = true;
    answer.then(
      () => live && arrived(),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [budget]);
  const answer = budget && answers.get(budget);
  return answer && !(answer instanceof Promise) ? answer : null;
}
