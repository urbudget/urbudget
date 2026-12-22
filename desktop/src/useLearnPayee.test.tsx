import { afterEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { Budget, Transaction } from "./types";
import { demoBudget } from "./demo.fixture";
import { settled } from "./testEngine";
import { standInTransform } from "./engineSteps.fixture";
import { ToastProvider } from "./ui";
import { useLearnPayee } from "./useLearnPayee";

// The engine suggests the rule, counts what it would change and saves it (payee_rules.rs).
afterEach(cleanup);

function setup() {
  const b = demoBudget();
  const base = b.transactions.find((t) => t.payee === "Little café")!;
  const from = (id: string, text: string): Transaction => ({ ...base, id, payee: text, importedPayee: text });
  b.transactions.push(from("i1", "SQ *LITTLE CAFE 0042"), from("i2", "SQ *LITTLE CAFE 0077"));
  let current = b;
  const undo = vi.fn();
  const transform = standInTransform(() => current, (next) => (current = next));
  let learn: ReturnType<typeof useLearnPayee> = () => {};
  function Probe() {
    learn = useLearnPayee(transform, undo);
    return null;
  }
  render(
    <ToastProvider>
      <Probe />
    </ToastProvider>,
  );
  return { before: b, budget: () => current, transform, learn: (before: Budget, t: Transaction) => learn(before, t) };
}

it("offers to remember a bank name after a rename, then to rename the others", async () => {
  const { before, budget, transform, learn } = setup();
  const saved = { ...before.transactions.find((t) => t.id === "i1")!, payee: "Little café" };
  learn(before, saved);
  expect(await screen.findByText("Always use Little café for bank payees with “little cafe”?")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Add rule" }));
  // (This harness doesn't save the rename itself, so both rows still have the bank's name.)
  expect(await screen.findByText("Rule added. Apply it to 2 earlier transactions too?")).toBeTruthy();
  expect(budget().payeeRules).toEqual([expect.objectContaining({ match: "little cafe", payee: "Little café", categoryId: null })]);
  fireEvent.click(screen.getByRole("button", { name: "Apply" }));
  expect(await screen.findByText("Updated 2 transactions.")).toBeTruthy();
  // With the key of the count it offered, which the engine checked.
  expect(transform.actions().at(-1)).toEqual({
    type: "reapplyPayeeRules",
    ruleIds: [budget().payeeRules![0].id],
    confirmedPreviewKey: expect.any(String),
  });
  expect(budget().transactions.filter((t) => t.payee === "Little café").map((t) => t.id)).toContain("i2");
});

it("says nothing when the payee didn't change or the rules already give that name", async () => {
  const { before, learn } = setup();
  const t = before.transactions.find((x) => x.id === "i1")!;
  learn(before, { ...t, memo: "lunch" });
  learn({ ...before, payeeRules: [{ id: "r", match: "sq little cafe", payee: "Little café", categoryId: null }] }, { ...t, payee: "Little café" });
  await settled();
  expect(screen.queryByRole("button", { name: "Add rule" })).toBeNull();
});
