import assert from "node:assert/strict";
import { syncState } from "./sync-v2-state.mjs";

export async function structuralCases({
  test,
  assign,
  budget,
  tx,
  steps,
  action,
  settle,
  load,
  find,
  converged,
  saveRow,
  historyStep,
}) {
  const cell = (categoryId, amount) => ({
    month: "2026-10",
    categoryId,
    amount,
  });
  const funded = { assignments: [cell("dining", 10000)] };
  const amounts = (b) =>
    Object.fromEntries(b.assignments.map((x) => [x.categoryId, x.amount]));
  const move = (to, amount) =>
    action({ type: "moveMoney", from: "dining", to, month: "2026-10", amount });
  const retire = (id, replacement) =>
    action({ type: "deleteCategory", id, replacement });
  const edit = (fields) => ({
    method: "saveTransaction",
    params: { transaction: { id: "base", ...fields }, removeFields: [] },
  });
  const state = async (d) => syncState((await load(d)).databasePath);
  const finish = async ({ ds, remote }) => {
    await settle(ds, 4);
    const final = await converged(ds, remote);
    for (const d of ds) {
      const s = await state(d);
      assert.deepEqual(
        [s.queued, s.dirty, s.fetchThrough, s.frozenThrough],
        [0, 0, null, null],
      );
    }
    return final;
  };
  // Drop the outbound commit at the existing per-client fault proxy.
  // It has already prepared the request. The next visit must resolve its outcome.
  const freeze = async ({ a, b, report }) => {
    let won;
    b.fault.beforeCommit = async () => {
      won = await report(a);
      throw new Error("simulate disconnection before commit");
    };
    await report(b);
    assert.equal(won?.state, "uploaded");
    assert.ok(
      (await state(b)).frozenThrough != null,
      "original request must still be prepared",
    );
    await historyStep(b, "undo_budget");
    assert.ok(
      (await state(b)).queued >= 2,
      "undo must have queued behind the frozen request",
    );
  };
  await test(
    "freeze-move",
    "Undo reverses only the interrupted move",
    async (ctx) => {
      await steps(ctx.a, [move("coffee", 2000)]);
      await steps(ctx.b, [move("food", 1000)]);
      await freeze(ctx);
      const b = await finish(ctx);
      console.log(
        "freeze-move final",
        amounts(b),
        b.moneyMoves?.map((x) => x.changes),
      );
      assert.equal(amounts(b).dining, 8000);
      assert.equal(amounts(b).coffee, 2000);
      assert.equal(b.moneyMoves.length, 1, "a rejected move and its isolated Undo leave no history");
      assert.equal(amounts(b).food ?? 0, 0);
    },
    funded,
  );
  await test(
    "freeze-memo",
    "Undo restores the memo at the accepted position",
    async (ctx) => {
      await steps(ctx.a, [edit({ memo: "A" })]);
      await steps(ctx.b, [edit({ memo: "B" })]);
      await freeze(ctx);
      const b = await finish(ctx);
      assert.equal(find(b, "base").memo, "A");
    },
  );
  await test(
    "freeze-replace",
    "Undo of a merge retains an intervening contribution",
    async (ctx) => {
      await steps(ctx.a, [move("food", 2000)]);
      await steps(ctx.b, [retire("dining", "coffee")]);
      await freeze(ctx);
      const b = await finish(ctx);
      console.log(
        "freeze-replace final",
        amounts(b),
        (await state(ctx.b)).outcomes.map((x) => x.outcome),
      );
      assert.equal(amounts(b).dining, 8000);
      assert.equal(amounts(b).food, 2000);
      assert.equal(amounts(b).coffee ?? 0, 0);
    },
    funded,
  );
  await test(
    "equal-set",
    "Explicitly re-entering an assignment records a decision",
    async (ctx) => {
      await steps(ctx.a, [assign("dining", 7000)]);
      await steps(ctx.b, [assign("dining", 10000)]);
      const queued = (await state(ctx.b)).queued;
      await ctx.report(ctx.a);
      const b = await finish(ctx);
      console.log("equal-set", queued, amounts(b));
      assert.equal(amounts(b).dining, 10000);
    },
    funded,
  );
  await test(
    "retired",
    "A stale purchase restores the necessary category without restoring prior funding",
    async (ctx) => {
      await steps(ctx.a, [retire("dining", "food")]);
      await steps(ctx.b, [saveRow(tx("offline", { category: "dining" }))]);
      await ctx.report(ctx.a);
      const b = await finish(ctx);
      console.log(
        "retired result",
        b.categories.map((c) => c.id),
        find(b, "offline")?.splits,
      );
      assert.ok(find(b, "offline"));
      assert.ok(b.categories.some((c) => c.id === "dining"));
      assert.equal(amounts(b).dining ?? 0, 0);
      assert.equal(amounts(b).food, 10000);
    },
    funded,
  );
  await test(
    "redo-move",
    "Redo after local withdrawal preserves a peer's relative move",
    async (ctx) => {
      await steps(ctx.a, [move("coffee", 2000)]);
      await steps(ctx.b, [move("food", 1000)]);
      await historyStep(ctx.b, "undo_budget");
      assert.equal((await state(ctx.b)).queued, 0);
      await historyStep(ctx.b, "redo_budget");
      assert.equal(amounts((await load(ctx.b)).budget).dining, 9000);
      await ctx.report(ctx.a);
      const b = await finish(ctx);
      console.log(
        "redo-move final",
        amounts(b),
        (await state(ctx.b)).outcomes.map((x) => x.outcome),
      );
      assert.equal(amounts(b).dining, 7000);
      assert.equal(amounts(b).coffee, 2000);
      assert.equal(amounts(b).food, 1000);
    },
    funded,
  );
  for (const reverse of [false, true]) {
    await test(
      "card-" + reverse,
      "Undoing an unused card while an offline purchase is in flight keeps the stream usable",
      async (ctx) => {
        const { a, b, ds, report } = ctx;
        await steps(a, [
          {
            method: "accountCreate",
            params: {
              id: "new-card",
              name: "Other card",
              accountType: "creditCard",
              paymentCategoryId: "new-pay",
            },
          },
        ]);
        await settle(ds);
        assert.ok(
          (await load(b)).budget.accounts.some((x) => x.id === "new-card"),
        );
        await steps(b, [saveRow(tx("on-credit", { account: "new-card" }))]);
        await historyStep(a, "undo_budget");
        assert.ok(
          !(await load(a)).budget.accounts.some((x) => x.id === "new-card"),
        );
        const first = reverse ? b : a,
          second = reverse ? a : b;
        await report(first);
        await report(second);
        await steps(second, [saveRow(tx("extra"))]);
        await settle(ds, 2);
        console.log("card-" + reverse, "queued", (await state(second)).queued);
        assert.equal((await state(second)).queued, 0);
        const result = await finish(ctx);
        assert.ok(find(result, "on-credit") && find(result, "extra"));
        assert.equal(result.accounts.filter(a => a.id === "new-card").length, 1);
        assert.equal(result.categories.filter(c => c.id === "new-pay").length, 1);
      },
    );
    await test(
      "boundary-" + reverse,
      "Moving to a tracking account and converting a posting to a transfer do not block the next edit",
      async (ctx) => {
        const { a, b, ds, report } = ctx;
        await steps(a, [edit({ accountId: "tracking" })]);
        await steps(b, [
          edit({
            transferAccountId: "card",
            transferStatus: "uncleared",
            splits: [],
          }),
        ]);
        assert.equal(
          find((await load(a)).budget, "base").accountId,
          "tracking",
        );
        assert.equal(
          find((await load(b)).budget, "base").transferAccountId,
          "card",
        );
        const first = reverse ? b : a,
          second = reverse ? a : b;
        await report(first);
        await report(second);
        await steps(second, [saveRow(tx("extra"))]);
        await settle(ds, 2);
        console.log(
          "boundary-" + reverse,
          "queued",
          (await state(second)).queued,
        );
        assert.equal((await state(second)).queued, 0);
        const result = await finish(ctx);
        assert.ok(find(result, "extra"));
        const posting = find(result, "base");
        assert.equal(posting.accountId, reverse ? "checking" : "tracking");
        assert.equal(posting.transferAccountId ?? null, reverse ? "card" : null);
        assert.equal(posting.splits.length, reverse ? 0 : 1);
      },
      {
        accounts: [
          ...budget("fixture").accounts,
          {
            id: "tracking",
            name: "Tracked",
            kind: "tracking",
            openingBalance: 0,
            archived: false,
          },
        ],
      },
    );
  }
  await test(
    "freeze-move-same",
    "Undo retains another move between the same two cells",
    async (ctx) => {
      await steps(ctx.a, [move("food", 2000)]);
      await steps(ctx.b, [move("food", 1000)]);
      await freeze(ctx);
      const b = await finish(ctx);
      console.log("same cells", amounts(b), b.moneyMoves?.length);
      assert.equal(amounts(b).dining, 8000);
      assert.equal(amounts(b).food, 2000);
    },
    funded,
  );
  await test(
    "set-history",
    "The recorded amount of an absolute assignment reflects the previous accepted value",
    async (ctx) => {
      await steps(ctx.a, [assign("dining", 13000)]);
      await steps(ctx.b, [assign("dining", 12000)]);
      await ctx.report(ctx.a);
      const b = await finish(ctx);
      const changes = b.moneyMoves
        .flatMap((x) => x.changes)
        .filter((x) => x.categoryId === "dining")
        .map((x) => x.amount);
      console.log("set-history", amounts(b), changes);
      assert.equal(amounts(b).dining, 12000);
      assert.deepEqual(changes,[3000,-1000]);
      assert.equal(
        changes.reduce((sum, n) => sum + n, 10000),
        12000,
      );
    },
    funded,
  );
  await test(
    "noop-control",
    "An omitted transaction field preserves a peer's edit",
    async (ctx) => {
      await steps(ctx.a, [edit({ memo: "A" })]);
      await steps(ctx.b, [edit({ status: "cleared" })]);
      await ctx.report(ctx.a);
      const b = await finish(ctx);
      assert.deepEqual(
        [find(b, "base").memo, find(b, "base").status],
        ["A", "cleared"],
      );
    },
  );
  await test(
    "trace",
    "A category replacement identifies both the modified posting and its changed writers",
    async (ctx) => {
      await steps(ctx.a, [saveRow(tx("dinner", { category: "dining" }))]);
      await settle(ctx.ds, 2);
      await steps(ctx.a, [retire("dining", "food")]);
      const entry = (await state(ctx.a)).recent[0];
      const final = await finish(ctx);
      const out = (await state(ctx.a)).outcomes.find(
        (x) => x.editId === entry.editId,
      );
      assert.equal(find(final, "dinner").splits[0].categoryId, "food");
      console.log(
        "trace",
        JSON.stringify({
          transaction: entry.editsTransactions,
          targets: out?.targets,
          writers: out?.details[0]?.writers.length,
          prior: out?.details[0]?.previousWriters.length,
        }),
      );
      assert.equal(entry.editsTransactions, 1);
    },
    funded,
  );
  await test(
    "relative-control",
    "Two independent moves without Undo stay relative",
    async (ctx) => {
      await steps(ctx.a, [move("coffee", 2000)]);
      await steps(ctx.b, [move("food", 1000)]);
      await ctx.report(ctx.a);
      const b = await finish(ctx);
      assert.deepEqual(amounts(b), { dining: 7000, coffee: 2000, food: 1000 });
    },
    funded,
  );
  await test(
    "undo-control",
    "Undo after a completed upload preserves newer changes",
    async (ctx) => {
      await steps(ctx.a, [edit({ memo: "A", payee: "A" })]);
      await ctx.report(ctx.a);
      await steps(ctx.b, [edit({ memo: "B" })]);
      await ctx.report(ctx.b);
      await historyStep(ctx.a, "undo_budget");
      const b = await finish(ctx);
      assert.deepEqual(
        [find(b, "base").memo, find(b, "base").payee],
        ["B", "base"],
      );
    },
  );
  await test(
    "equal-zero",
    "Explicit zero while absent and explicit zero while present have the same ownership",
    async (ctx) => {
      await steps(ctx.a, [assign("dining", 1200), assign("coffee", 1200)]);
      await steps(ctx.b, [assign("dining", 0), assign("coffee", 0)]);
      const count = (await state(ctx.b)).queued;
      await ctx.report(ctx.a);
      const b = await finish(ctx);
      console.log("equal-zero", count, amounts(b));
      assert.equal(amounts(b).dining ?? 0, 0);
      assert.equal(amounts(b).coffee ?? 0, 0);
    },
    { assignments: [cell("dining", 0)] },
  );
  await test(
    "trace-parent",
    "A replacement's trace includes the writer of an assignment that it consumes",
    async (ctx) => {
      await steps(ctx.a, [assign("dining", 8500)]);
      const prior = (await state(ctx.a)).recent[0].editId;
      await settle(ctx.ds, 2);
      const accepted = (await state(ctx.a)).outcomes.find(
        (x) => x.editId === prior,
      );
      assert.equal(accepted.outcome, "applied");
      assert.ok(accepted.details[0].writers.includes(prior));
      await steps(ctx.a, [retire("dining", "food")]);
      const id = (await state(ctx.a)).recent[0].editId;
      const result = await finish(ctx);
      assert.equal(amounts(result).food, 8500);
      const outcome = (await state(ctx.a)).outcomes.find(
        (x) => x.editId === id,
      );
      assert.equal(outcome.outcome, "applied");
      const detail = outcome.details.find((x) => x.kind === "replaceCategory");
      assert.ok(detail);
      console.log(
        "trace-parent targets / prior writers",
        detail.targets,
        detail.previousWriters.length,
      );
      assert.ok(
        detail.previousWriters.includes(prior),
        "missing known prior writer of the consumed assignment",
      );
    },
    funded,
  );
  for (const protectedCell of [false, true]) {
    await test(
      protectedCell ? "lost-accepted-equal" : "lost-accepted-undo",
      "A lost successful commit is resolved once before a guarded Undo",
      async (ctx) => {
        await steps(ctx.b, [move("food", 1000)]);
        ctx.b.fault.dropCommitted = true;
        await ctx.report(ctx.b);
        assert.equal(ctx.b.fault.dropCommitted, false);
        assert.ok((await state(ctx.b)).frozenThrough != null);
        await historyStep(ctx.b, "undo_budget");
        await settle([ctx.a], 2);
        assert.equal(amounts((await load(ctx.a)).budget).dining, 9000);
        await steps(ctx.a, [protectedCell ? assign("dining", 9000) : edit({ memo: "independent" })]);
        await ctx.report(ctx.a);
        const b = await finish(ctx);
        assert.equal(amounts(b).dining, protectedCell ? 9000 : 10000);
        assert.equal(amounts(b).food ?? 0, protectedCell ? 1000 : 0);
        if (!protectedCell) assert.equal(find(b, "base").memo, "independent");
        const changes = b.moneyMoves.flatMap((x) => x.changes)
          .filter((x) => x.categoryId === "food").map((x) => x.amount);
        assert.deepEqual(changes, protectedCell ? [1000] : [1000, -1000]);
      },
      funded,
    );
  }
  await test(
    "retry-control",
    "The lost commit without a competing writer can be undone exactly once",
    async (ctx) => {
      await steps(ctx.b, [move("food", 1000)]);
      ctx.b.fault.beforeCommit = async () => {
        throw new Error("simulate disconnection before commit");
      };
      await ctx.report(ctx.b);
      assert.ok((await state(ctx.b)).frozenThrough != null);
      await historyStep(ctx.b, "undo_budget");
      const result = await finish(ctx);
      assert.equal(amounts(result).dining, 10000);
      assert.equal(amounts(result).food ?? 0, 0);
    },
    funded,
  );
}
