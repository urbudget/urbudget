import assert from "node:assert/strict";
import { syncState } from "./sync-v2-state.mjs";

async function decisions({
  test,
  budget,
  tx,
  steps,
  action,
  change,
  settle,
  load,
  find,
  converged,
  saveRow,
  historyStep,
  assign,
}) {
  const finish = async ({ ds, a, b, remote, report }) => {
    await report(a);
    await report(b);
    await settle(ds, 3);
    const result = await converged(ds, remote);
    for (const d of ds) {
      const s = syncState((await load(d)).databasePath);
      assert.deepEqual(
        [s.queued, s.dirty, s.fetchThrough, s.frozenThrough],
        [0, 0, null, null],
      );
    }
    return result;
  };
  const workflow = (d, command) => steps(d, [action(command)]);
  const settings = (d, fields) =>
    workflow(d, { type: "setBudgetSettings", ...fields });
  const memo = (d, text) =>
    steps(d, [
      {
        method: "saveTransaction",
        params: { transaction: { id: "base", memo: text }, removeFields: [] },
      },
    ]);
  const bank = (d, accountId, bankId = "feed") =>
    workflow(d, { type: "setBankLink", accountId, bankId, from: "2026-10-01" });
  const links = (b) =>
    b.accounts
      .filter((a) => a.simplefin?.id)
      .map((a) => [a.id, a.simplefin.id]);
  await test(
    "bank-link",
    "one bank feed funds only the last selected account",
    async (ctx) => {
      await bank(ctx.a, "checking");
      await bank(ctx.b, "card");
      assert.deepEqual(links(await finish(ctx)), [["card", "feed"]]);
    },
  );
  await test(
    "relink",
    "unlinking the old feed cannot remove a replacement",
    async (ctx) => {
      await bank(ctx.a, "checking");
      await settle(ctx.ds, 2);
      await bank(ctx.a, "checking", "replacement");
      await workflow(ctx.b, { type: "unlinkBank", bankId: "feed" });
      assert.deepEqual(links(await finish(ctx)), [["checking", "replacement"]]);
    },
  );
  for (const undo of [false, true]) {
    await test(
      undo ? "bank-undo" : "bank-moved",
      "an older " + (undo ? "undo" : "unlink") + " cannot take a moved feed",
      async (ctx) => {
        await bank(ctx.a, "checking");
        await settle(ctx.ds, 2);
        await workflow(ctx.a, { type: "unlinkBank", bankId: "feed" });
        if (undo) {
          await ctx.report(ctx.a);
          await ctx.report(ctx.b);
        }
        await bank(ctx.b, "card");
        await ctx.report(ctx.b);
        if (undo) await historyStep(ctx.a, "undo_budget");
        assert.deepEqual(links(await finish(ctx)), [["card", "feed"]]);
      },
    );
  }
  for (const mode of ["create", "clear", "equal"]) {
    await test(
      "flag-" + mode,
      "a named colour affects only its own key",
      async (ctx) => {
        const equal = mode === "equal";
        await settings(ctx.a, {
          flagNames: equal ? { blue: "New" } : { red: "Rent" },
        });
        await settings(ctx.b, {
          flagNames: { blue: mode === "clear" ? null : "Travel" },
        });
        const expected = equal
          ? { blue: "Travel" }
          : mode === "clear"
            ? { red: "Rent" }
            : { blue: "Travel", red: "Rent" };
        assert.deepEqual((await finish(ctx)).flagNames, expected);
      },
      mode === "create" ? {} : { flagNames: { blue: "Travel" } },
    );
  }
  const accounts = [
    ...budget("test").accounts,
    {
      id: "third",
      name: "Other",
      kind: "cash",
      openingBalance: 0,
      archived: false,
    },
  ];
  const transfer = {
    ...tx("X", { payee: "" }),
    transferAccountId: "card",
    transferStatus: "uncleared",
    splits: [],
  };
  for (const reverse of [false, true]) {
    await test(
      "route-" + reverse,
      "incompatible leg edit preserves the accepted route and independent memo",
      async (ctx) => {
        await change(ctx.a, "X", (t) => {
          t[reverse ? "accountId" : "transferAccountId"] = "third";
        });
        await change(ctx.b, "X", (t) => {
          t[reverse ? "transferAccountId" : "accountId"] = "third";
          t.memo = "keep";
        });
        const prior = find((await load(ctx.a)).budget, "X");
        const final = find(await finish(ctx), "X");
        assert.deepEqual(
          [final.accountId, final.transferAccountId, final.memo],
          [prior.accountId, prior.transferAccountId, "keep"],
        );
      },
      { accounts, transactions: [transfer] },
    );
  }
  await test(
    "new-generation",
    "an offline edit cannot change a recreated posting",
    async (ctx) => {
      await workflow(ctx.a, {
        type: "bulk",
        operation: "delete",
        ids: ["base"],
        accountId: "all",
      });
      assert.equal((await ctx.report(ctx.a)).state, "uploaded");
      await steps(ctx.a, [
        saveRow({
          ...tx("base", { payee: "Replacement", amount: -8200 }),
          memo: "new",
        }),
      ]);
      await memo(ctx.b, "old");
      const t = find(await finish(ctx), "base");
      assert.deepEqual(
        [t.payee, t.amount, t.memo],
        ["Replacement", -8200, "new"],
      );
    },
  );
  await test(
    "published-redo",
    "a chain of two published Undos and two Redos survives each receipt",
    async (ctx) => {
      const { a, report } = ctx;
      for (const [method, expected] of [
        [null, "first"],
        [null, "second"],
        ["undo_budget", "first"],
        ["undo_budget", ""],
        ["redo_budget", "first"],
        ["redo_budget", "second"],
      ]) {
        if (method) await historyStep(a, method);
        else await memo(a, expected);
        assert.equal(find((await load(a)).budget, "base").memo, expected);
        assert.equal((await report(a)).state, "uploaded");
        assert.equal(find((await load(a)).budget, "base").memo, expected);
      }
      assert.equal(find(await finish(ctx), "base").memo, "second");
    },
  );
  for (const n of [1, 99, 100, 101]) {
    await test(
      "reachable-" + n,
      "an equal save still protects the memo when Undo evidence rotates",
      async (ctx) => {
        const { a, report } = ctx;
        await memo(a, "keep");
        assert.equal((await report(a)).state, "uploaded");
        for (let i = 0; i < n; i++) await memo(a, "keep");
        assert.equal((await report(a)).state, "uploaded");
        assert.equal((await load(a)).undoAvailable, true);
        await historyStep(a, "undo_budget");
        assert.equal(find(await finish(ctx), "base").memo, "keep");
      },
    );
  }

  await test(
    "replaced-amount",
    "an offline amount cannot retarget a recreated purchase",
    async (ctx) => {
      await workflow(ctx.a, {
        type: "bulk",
        operation: "delete",
        ids: ["base"],
        accountId: "all",
      });
      assert.equal((await ctx.report(ctx.a)).state, "uploaded");
      await steps(ctx.a, [
        saveRow({
          ...tx("base", { payee: "Replacement", amount: -8200 }),
          memo: "new",
        }),
      ]);
      await change(ctx.b, "base", (t) => {
        t.amount = t.splits[0].amount = -2000;
      });
      const t = find(await finish(ctx), "base");
      assert.deepEqual(
        [t.payee, t.amount, t.splits[0].amount, t.memo],
        ["Replacement", -8200, -8200, "new"],
      );
    },
  );
  await test(
    "replaced-delete",
    "an offline deletion cannot remove a recreated purchase",
    async (ctx) => {
      for (const d of [ctx.a, ctx.b])
        await workflow(d, {
          type: "bulk",
          operation: "delete",
          ids: ["base"],
          accountId: "all",
        });
      assert.equal((await ctx.report(ctx.a)).state, "uploaded");
      await steps(ctx.a, [
        saveRow({
          ...tx("base", { payee: "Replacement", amount: -8200 }),
          memo: "new",
        }),
      ]);
      assert.equal(find(await finish(ctx), "base")?.amount, -8200);
    },
  );
  await test(
    "reverse-replacement",
    "a published category move and its compensation stay in movement history",
    async (ctx) => {
      const { a, report } = ctx;
      await steps(a, [assign("dining", 10000)]);
      assert.equal((await report(a)).state, "uploaded");
      await workflow(a, {
        type: "deleteCategory",
        id: "dining",
        replacement: "food",
      });
      assert.equal((await report(a)).state, "uploaded");
      const entries = (b) =>
        (b.moneyMoves ?? [])
          .flatMap((x) => x.changes)
          .filter((x) => x.categoryId === "food")
          .map((x) => x.amount);
      assert.deepEqual(entries((await load(a)).budget), [10000]);
      await historyStep(a, "undo_budget");
      const b = await finish(ctx);
      assert.equal(
        b.assignments.find((x) => x.categoryId === "dining").amount,
        10000,
      );
      assert.deepEqual(entries(b), [10000, -10000]);
    },
  );
  for (const side of ["checking", "card"]) {
    await test(
      "equal-status-" + side,
      "a repeated bulk clear decision owns the selected transfer leg",
      async (ctx) => {
        const set = (d, value) =>
          workflow(d, {
            type: "bulk",
            operation: "status",
            ids: ["X"],
            accountId: side,
            value,
          });
        await set(ctx.a, "cleared");
        await set(ctx.b, "uncleared");
        const t = find(await finish(ctx), "X");
        assert.deepEqual(
          [t.status, t.transferStatus],
          ["uncleared", "uncleared"],
        );
      },
      { transactions: [transfer] },
    );
  }
  await test(
    "replay-newer",
    "retry after another write can recover a saved edit automatically",
    async (ctx) => {
      const { a } = ctx;
      const req = {
        expectedToken: (await load(a)).token,
        month: "2026-10",
        steps: [saveRow(tx("unique"))],
        requestId: "01111111-3333-4444-8aaa-111111111111",
      };
      await a.call("edit_budget", req);
      assert.equal((await a.call("edit_budget", req)).replayed, true);
      await memo(a, "newer");
      const reply = await a
        .call("edit_budget", req)
        .catch((e) => ({ error: String(e) }));
      const b = await finish(ctx);
      assert.equal(b.transactions.filter((t) => t.id === "unique").length, 1);
      assert.equal(find(b, "base").memo, "newer");
      assert.equal(reply.replayed, true, JSON.stringify(reply.error));
      assert.equal(find(reply.budget, "base").memo, "newer");
      assert.deepEqual(reply.patch, {});
    },
  );
  await test(
    "flip-feed",
    "the sign convention for an old feed cannot move to a different feed",
    async (ctx) => {
      await bank(ctx.a, "checking");
      await settle(ctx.ds, 2);
      await bank(ctx.a, "checking", "replacement");
      await workflow(ctx.b, {
        type: "setBankLink",
        accountId: "checking",
        bankId: "feed",
        from: "2026-10-01",
        flipSigns: true,
      });
      const link = (await finish(ctx)).accounts.find(
        (a) => a.id === "checking",
      ).simplefin;
      assert.ok(
        (link?.id === "feed" && link.flipSigns === true) ||
          (link?.id === "replacement" && !link.flipSigns),
        JSON.stringify(link),
      );
    },
  );
  await test(
    "separator",
    "two valid number format edits still have distinct decimal and grouping marks",
    async (ctx) => {
      await settings(ctx.a, { numberFormat: { decimal: "," } });
      await settings(ctx.b, { numberFormat: { group: "," } });
      const { numberFormat: fmt } = await finish(ctx);
      assert.notEqual(fmt.decimal, fmt.group);
    },
    { numberFormat: { decimal: ".", group: " " } },
  );
  await test(
    "repeat-leg",
    "an explicit incoming status still owns a previously manually cleared leg",
    async (ctx) => {
      const set = (d, value) =>
        workflow(d, {
          type: "bulk",
          operation: "status",
          ids: ["X"],
          accountId: "card",
          value,
        });
      await set(ctx.a, "cleared");
      await settle(ctx.ds, 2);
      await set(ctx.a, "uncleared");
      await set(ctx.b, "cleared");
      const t = find(await finish(ctx), "X");
      assert.deepEqual([t.status, t.transferStatus], ["uncleared", "cleared"]);
    },
    { transactions: [transfer] },
  );

  await test(
    "multi-month-replacement",
    "each published movement is compensated once per month on Undo and Redo",
    async (ctx) => {
      const { a, report } = ctx;
      const totals = (b) =>
        ["2026-10", "2026-11"].map((month) =>
          (b.moneyMoves ?? [])
            .filter((m) => m.month === month)
            .flatMap((m) => m.changes)
            .filter((c) => c.categoryId === "food")
            .map((c) => c.amount),
        );
      await workflow(a, {
        type: "deleteCategory",
        id: "dining",
        replacement: "food",
      });
      assert.equal((await report(a)).state, "uploaded");
      await historyStep(a, "undo_budget");
      assert.equal((await report(a)).state, "uploaded");
      assert.deepEqual(totals((await load(a)).budget), [
        [450, -450],
        [900, -900],
      ]);
      await historyStep(a, "redo_budget");
      const result = await finish(ctx);
      assert.deepEqual(totals(result), [
        [450, -450, 450],
        [900, -900, 900],
      ]);
      assert.equal(
        new Set(result.moneyMoves.map((x) => x.operationId)).size,
        6,
      );
    },
    {
      assignments: [
        { month: "2026-10", categoryId: "dining", amount: 450 },
        { month: "2026-11", categoryId: "dining", amount: 900 },
      ],
    },
  );

  await test(
    "split-leg",
    "a repeated incoming clear survives a peer change on the same split leg",
    async (ctx) => {
      const set = (d, value) =>
        workflow(d, {
          type: "bulk",
          operation: "status",
          value,
          ids: ["part"],
          accountId: "card",
        });
      await set(ctx.a, "cleared");
      await settle(ctx.ds, 2);
      await set(ctx.a, "uncleared");
      await set(ctx.b, "cleared");
      const row = find(await finish(ctx), "part");
      assert.equal(row.status, "uncleared");
      assert.equal(row.splits[1].transferStatus, "cleared");
    },
    {
      transactions: [
        {
          ...tx("part"),
          splits: [
            { legId: "lg-food", categoryId: "food", amount: -800 },
            {
              legId: "lg-credit",
              categoryId: null,
              amount: -200,
              transferAccountId: "card",
              transferStatus: "uncleared",
            },
          ],
        },
      ],
    },
  );
}

async function register({
  test,
  tx,
  steps,
  action,
  settle,
  converged,
  load,
  find,
}) {
  const x = {
    ...tx("X", { payee: "" }),
    transferAccountId: "card",
    transferStatus: "uncleared",
    splits: [],
  };
  for (const incoming of [false, true]) {
    const accountId = incoming ? "card" : "checking";
    const other = tx("other", { account: accountId });
    await test(
      "register-" + accountId,
      "Clear selection includes the row which already looked cleared",
      async ({ a, b, ds, remote, report }) => {
        const set = (d, value, ids) =>
          steps(d, [
            action({
              type: "bulk",
              operation: "status",
              ids,
              accountId,
              value,
            }),
          ]);
        await set(a, "cleared", ["X"]);
        await settle(ds, 2);
        const statuses = (out) => [
          find(out, "X")[incoming ? "transferStatus" : "status"],
          find(out, "other").status,
        ];
        assert.deepEqual(statuses((await load(b)).budget), [
          "cleared",
          "uncleared",
        ]);
        await set(a, "uncleared", ["X"]);
        await set(b, "cleared", ["X", "other"]);
        assert.deepEqual(statuses((await load(b)).budget), [
          "cleared",
          "cleared",
        ]);
        assert.equal((await report(a)).state, "uploaded");
        await report(b);
        await settle(ds, 3);
        const out = await converged(ds, remote);
        for (const d of ds) {
          const s = syncState((await load(d)).databasePath);
          assert.deepEqual(
            [s.queued, s.dirty, s.fetchThrough, s.frozenThrough],
            [0, 0, null, null],
          );
        }
        assert.deepEqual(statuses(out), ["cleared", "cleared"]);
      },
      { transactions: [x, other] },
    );
  }
}

export async function structuralCases(ctx) {
  if (!process.argv.includes("--mixed-register")) await decisions(ctx);
  await register(ctx);
}
