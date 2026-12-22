// Three real clients, sequenced uploads, independent ledger assertions.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { dirname, join, sep } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { syncState } from "./sync-v2-state.mjs";

export async function structuralCases({
  test,
  budget,
  assign,
  change,
  tx,
  steps,
  action,
  preview,
  settle,
  load,
  find,
  converged,
  saveRow,
  historyStep,
}) {
  const finish = async ({ ds, a, b, remote, report }) => {
    for (const d of [a, b]) {
      await report(d);
    }
    await settle(ds, 3);
    const out = await converged(ds, remote);
    for (const d of ds) {
      const s = syncState((await load(d)).databasePath);

      assert.deepEqual([s.queued, s.dirty, s.fetchThrough], [0, 0, null]);
    }
    return out;
  };
  const at = "2026-10-10";
  const occurrence = "scheduled:rent:" + at;
  const due = (through) => ({ method: "applySchedules", params: { through } });
  const schedule = {
    id: "rent",
    frequency: "monthly",
    anchorDate: at,
    nextDate: at,
    transaction: tx("template", { payee: "Rent" }),
  };
  await test(
    "duplicate-occurrence",
    "posting a schedule twice keeps edits to the one occurrence",
    async (ctx) => {
      for (const d of [ctx.a, ctx.b]) await steps(d, [due(at)]);
      await change(ctx.a, occurrence, (row) => {
        row.memo = "rechecked";
        row.status = "cleared";
        row.amount = row.splits[0].amount = -1350;
      });
      assert.equal(find((await load(ctx.a)).budget, occurrence).amount, -1350);

      const out = await finish(ctx);
      const actual = find(out, occurrence);
      assert.deepEqual(
        [actual.memo, actual.status, actual.amount],
        ["rechecked", "cleared", -1350],
      );
    },
    { schedules: [schedule] },
  );
  await test(
    "stale-schedule",
    "a shorter offline catch-up cannot move the next date backwards",
    async (ctx) => {
      await steps(ctx.a, [due("2026-11-10")]);
      await steps(ctx.b, [due(at)]);
      const out = await finish(ctx);

      assert.equal(out.schedules[0].nextDate, "2026-12-10");
      assert.deepEqual(
        out.transactions
          .filter((t) => t.scheduleId === "rent")
          .map((t) => t.date)
          .sort(),
        ["2026-10-10", "2026-11-10"],
      );
    },
    { schedules: [schedule] },
  );
  await test(
    "occurrence-deleted",
    "an offline duplicate cannot resurrect a deleted occurrence",
    async (ctx) => {
      for (const d of [ctx.a, ctx.b]) await steps(d, [due(at)]);
      await steps(ctx.a, [
        { patch: { transactions: { delete: [occurrence] } } },
      ]);
      const out = await finish(ctx);
      assert.ok(!find(out, occurrence));
      assert.equal(out.schedules[0].nextDate, "2026-11-10");
    },
    { schedules: [schedule] },
  );
  await test(
    "later-schedule",
    "a longer catch-up completes the remaining prefix without changing earlier entries",
    async (ctx) => {
      await steps(ctx.a, [due(at)]);
      await change(ctx.a, occurrence, (row) => {
        row.memo = "first";
      });
      await steps(ctx.b, [due("2026-11-10")]);
      const out = await finish(ctx);
      assert.equal(find(out, occurrence).memo, "first");
      assert.equal(out.schedules[0].nextDate, "2026-12-10");
      assert.equal(
        out.transactions.filter((t) => t.scheduleId === "rent").length,
        2,
      );
    },
    { schedules: [schedule] },
  );
  await test(
    "schedule-reset",
    "an explicit date change is a new schedule, even on an old recurrence boundary",
    async (ctx) => {
      await steps(ctx.a, [
        action({ type: "changeSchedule", id: "rent", nextDate: "2026-11-10" }),
      ]);
      await steps(ctx.b, [due("2026-11-10")]);
      const out = await finish(ctx);
      assert.equal(out.schedules[0].nextDate, "2026-11-10");
      assert.equal(out.schedules[0].transaction.date, "2026-11-10");
    },
    { schedules: [schedule] },
  );
  await test(
    "schedule-undo",
    "a delayed Undo cannot delete an occurrence another device corrected",
    async (ctx) => {
      await steps(ctx.a, [due(at)]);
      await ctx.report(ctx.a);
      await ctx.report(ctx.b);
      await change(ctx.b, occurrence, (row) => {
        row.memo = "entered";
      });
      await ctx.report(ctx.b);
      await historyStep(ctx.a, "undo_budget");
      const out = await finish(ctx);
      assert.equal(find(out, occurrence).memo, "entered");
      assert.equal(out.schedules[0].nextDate, "2026-11-10");
    },
    { schedules: [schedule] },
  );
  const cell = (categoryId, amount) => ({
    month: "2026-10",
    categoryId,
    amount,
  });
  const retire = (id, replacement) =>
    action({ type: "deleteCategory", id, replacement });
  await test(
    "two-merges",
    "one category balance can be transferred only once",
    async (ctx) => {
      await steps(ctx.a, [retire("dining", "food")]);
      await steps(ctx.b, [retire("dining", "coffee")]);
      const out = await finish(ctx);
      assert.equal(out.assignments.length, 1);
      assert.equal(out.assignments[0].categoryId, "food");
      assert.equal(
        out.assignments.reduce((sum, r) => sum + r.amount, 0),
        12000,
      );
    },
    { assignments: [cell("dining", 12000)] },
  );
  await test(
    "two-sources",
    "two independent category merges into one target preserve both sources",
    async (ctx) => {
      await steps(ctx.a, [retire("dining", "food")]);
      await steps(ctx.b, [retire("coffee", "food")]);
      const out = await finish(ctx);
      assert.equal(out.assignments.length, 1);
      assert.equal(out.assignments[0].categoryId, "food");
      assert.equal(
        out.assignments.reduce((sum, r) => sum + r.amount, 0),
        19000,
      );
    },
    { assignments: [cell("dining", 12000), cell("coffee", 7000)] },
  );
  await test(
    "source-move",
    "replacement consumes the current balance and all current references",
    async (ctx) => {
      await steps(ctx.a, [
        action({
          type: "moveMoney",
          from: "dining",
          to: "coffee",
          month: "2026-10",
          amount: 3000,
        }),
        saveRow(tx("added", { category: "dining" })),
      ]);
      await steps(ctx.b, [retire("dining", "food")]);
      const out = await finish(ctx);
      assert.ok(!out.categories.some((c) => c.id === "dining"));
      assert.equal(find(out, "added").splits[0].categoryId, "food");
      assert.deepEqual(
        out.assignments.map((c) => [c.categoryId, c.amount]),
        [
          ["coffee", 3000],
          ["food", 9000],
        ],
      );
      const merges = out.moneyMoves.filter((m) => m.kind === "merge");
      assert.equal(merges.length, 1);
      assert.deepEqual(merges[0].changes, [
        { categoryId: "dining", amount: -9000 },
        { categoryId: "food", amount: 9000 },
      ]);
    },
    { assignments: [cell("dining", 12000)] },
  );
  await test(
    "merge-undo",
    "Undo cannot restore stale balances after a later contribution",
    async (ctx) => {
      await steps(ctx.a, [retire("dining", "food")]);
      await ctx.report(ctx.a);
      await ctx.report(ctx.b);
      await steps(ctx.b, [
        action({
          type: "moveMoney",
          from: "__rta",
          to: "food",
          month: "2026-10",
          amount: 2500,
        }),
      ]);
      await ctx.report(ctx.b);
      await historyStep(ctx.a, "undo_budget");
      const out = await finish(ctx);
      assert.ok(!out.categories.some((c) => c.id === "dining"));
      assert.deepEqual(
        out.assignments.map((c) => [c.categoryId, c.amount]),
        [["food", 14500]],
      );
    },
    { assignments: [cell("dining", 12000)] },
  );
  await test(
    "raw-purchase",
    "a retired assignment cannot suppress an unrelated new purchase",
    async (ctx) => {
      await steps(ctx.a, [retire("dining")]);
      await steps(ctx.b, [
        {
          patch: {
            transactions: { upsert: [tx("independent")] },
            assignments: { upsert: [cell("dining", 5000)] },
          },
        },
      ]);
      const out = await finish(ctx);
      assert.ok(find(out, "independent"), "unrelated transaction missing");
    },
  );
  await test(
    "duplicate-bank",
    "two imports of one bank entry preserve a later manual change",
    async (ctx) => {
      const ids = [];
      for (const d of [ctx.a, ctx.b]) {
        const row = await preview(d, "checking", "-76.00", "bank-probe");
        await steps(d, [
          {
            method: "bankApply",
            params: {
              accountId: "checking",
              choices: [{ row, action: "new" }],
            },
          },
        ]);
        ids.push(
          (await load(d)).budget.transactions.find((t) => t.amount === -7600)
            .id,
        );
      }

      assert.equal(ids[0], ids[1]);
      await change(ctx.a, ids[0], (row) => {
        row.memo = "keep bank memo";
      });
      // B explicitly categorizes its offline copy. The fact that the insertion
      // is redundant cannot suppress a subsequent keyed edit to the same line.
      await change(ctx.b, ids[1], (row) => {
        row.splits[0].categoryId = "coffee";
      });
      const out = await finish(ctx);
      const bank = out.transactions.filter((t) => t.amount === -7600);

      assert.equal(bank[0].splits[0].categoryId, "coffee");
      assert.deepEqual(
        bank.map((t) => t.memo),
        ["keep bank memo"],
      );
    },
  );
  for (const reverse of [false, true]) {
    const ordered = (ctx) => (reverse ? { ...ctx, a: ctx.b, b: ctx.a } : ctx);
    await test(
      "transfer-shape-" + reverse,
      "whole-transfer and split-transfer conversions leave a usable queue",
      async (ctx) => {
        const { a, b, ds, remote, report } = ordered(ctx);
        await change(ctx.a, "base", (t) => {
          t.transferAccountId = "savings";
          t.transferStatus = "uncleared";
          t.splits = [];
        });
        await change(ctx.b, "base", (t) => {
          t.splits = [
            { categoryId: "food", amount: -600 },
            {
              amount: -400,
              transferAccountId: "savings",
              transferStatus: "uncleared",
            },
          ];
        });

        await report(a);
        await report(b);
        await steps(b, [saveRow(tx("afterward"))]);
        await settle(ds, 3);
        await report(b);
        const state = syncState((await load(b)).databasePath);

        assert.equal(state.queued, 0);
        assert.equal(state.dirty, 0);
        const out = await converged(ds, remote);
        assert.ok(find(out, "afterward"));
        const saved = find(out, "base");
        assert.equal(
          saved.transferAccountId ?? null,
          reverse ? "savings" : null,
        );
        assert.equal(saved.splits.length, reverse ? 0 : 2);
        if (!reverse)
          assert.equal(saved.splits[1].transferAccountId, "savings");
        assert.equal(saved.amount, -1000);
      },
      {
        accounts: [
          ...budget("accounts").accounts,
          {
            id: "savings",
            name: "Savings",
            kind: "cash",
            openingBalance: 0,
            archived: false,
          },
        ],
      },
    );
    await test(
      "target-merge-" + reverse,
      "a category merge and an independent contribution retain both amounts",
      async (ctx) => {
        await steps(ctx.a, [retire("dining", "food")]);
        await steps(ctx.b, [
          action({
            type: "moveMoney",
            month: "2026-10",
            from: "__rta",
            to: "food",
            amount: 2500,
          }),
        ]);
        const out = await finish(ordered(ctx));

        assert.equal(
          out.assignments.find((c) => c.categoryId === "food")?.amount,
          14500,
        );
      },
      { assignments: [cell("dining", 12000)] },
    );
  }

  await test(
    "automatic-occurrence",
    "automatic due posting preserves another device's manual edit",
    async (ctx) => {
      for (const device of [ctx.a, ctx.b]) {
        await steps(device, [{method:"applySchedules",params:{through:at}}]);
        assert.ok(find((await load(device)).budget, occurrence));
      }
      await change(ctx.a, occurrence, (t) => {
        t.memo = "verified";
        t.status = "cleared";
      });
      const out = await finish(ctx);
      const item = find(out, occurrence);
      assert.deepEqual([item.memo, item.status], ["verified", "cleared"]);
    },
    { schedules: [schedule] },
  );
  await test(
    "mixed-control",
    "ordinary independent commands preserve a new purchase",
    async (ctx) => {
      await steps(ctx.a, [retire("dining")]);
      await steps(ctx.b, [assign("dining", 5000), saveRow(tx("independent"))]);
      const out = await finish(ctx);
      assert.ok(find(out, "independent"));
      assert.ok(!out.assignments.some((row) => row.categoryId === "dining"));
    },
  );
  await test(
    "undo-control",
    "a delayed Undo cannot erase a later identical clear",
    async (ctx) => {
      const { a, b, report, ds, remote } = ctx;
      for (const d of [a, b])
        await change(d, "base", (t) => {
          t.status = "cleared";
          if (d === b) t.payee = "later";
        });
      await report(a);
      await report(b);
      await historyStep(a, "undo_budget");
      await settle(ds);
      const item = find(await converged(ds, remote), "base");
      assert.deepEqual([item.status, item.payee], ["cleared", "later"]);
    },
  );
  await test(
    "partial-undo",
    "Undo preserves a later memo while reversing the other independent edits",
    async ({ a, b, ds, remote, report }) => {
      await change(a, "base", (row) => {
        row.memo = "local memo";
        row.payee = "new name";
        row.status = "cleared";
      });
      await change(b, "base", (row) => { row.memo = "newer memo"; });
      await report(a);
      await report(b);
      await historyStep(a, "undo_budget");
      await settle(ds, 3);
      const item = find(await converged(ds, remote), "base");
      assert.deepEqual([item.memo, item.payee, item.status], ["newer memo", "base", "uncleared"]);
      for (const d of ds) {
        const state = syncState((await load(d)).databasePath);
        assert.deepEqual([state.queued, state.dirty, state.fetchThrough], [0, 0, null]);
      }
    },
  );
  // Inject the same failure as the native runtime tests, only inside this run's synthetic fleet.
  const failAndRestore = async (d, commands) => {
    const { databasePath } = await load(d);
    assert.ok(
      databasePath.startsWith(d.folder + sep) &&
        d.folder.includes(sep + "sync-v2-checks" + sep),
    );
    const local = new DatabaseSync(databasePath);
    try {
      local.exec(
        "CREATE TRIGGER qa_review_failure BEFORE UPDATE ON metadata BEGIN SELECT RAISE(ABORT,'Synthetic failed local write'); END;",
      );
      await assert.rejects(steps(d, commands), /Synthetic failed local write/);
      local.exec("DROP TRIGGER qa_review_failure");
    } finally {
      local.close();
    }
    const recovery = await d.call("read_recovery");
    assert.equal(recovery.matches, true);
    assert.ok(!("action" in recovery));
    const draft = JSON.parse(
      await readFile(join(dirname(databasePath), "recovery.json"), "utf8"),
    );
    assert.equal(draft.version, 3);
    assert.ok(draft.action.actionId);
    assert.equal(draft.action.version, 6);
    await d.call("restore_recovery", {
      expectedToken: (await load(d)).token,
      month: "2026-10",
      asOfMonth: "2026-10",
    });
    assert.equal(await d.call("read_recovery"), null);
    const check = new DatabaseSync(databasePath, { readOnly: true });
    try {
      const saved = check
        .prepare(
          "SELECT body FROM sync_authored ORDER BY revision DESC LIMIT 1",
        )
        .get();
      assert.deepEqual(
        JSON.parse(Buffer.from(saved.body).toString()).action,
        draft.action,
      );
    } finally {
      check.close();
    }
  };
  await test(
    "restore-save",
    "the real recovery flow preserves independent writes",
    async (ctx) => {
      await steps(ctx.a, [retire("dining")]);
      await failAndRestore(ctx.b, [
        assign("dining", 5000),
        saveRow(tx("independent")),
      ]);
      assert.ok(find((await load(ctx.b)).budget, "independent"));
      const out = await finish(ctx);
      assert.ok(find(out, "independent"), "the recovered purchase was removed");
    },
  );
  for (const recover of [false, true]) {
    await test(
      "restore-move-" + recover,
      "a money move stays relative after recovery",
      async (ctx) => {
        const move = (to, amount) => [
          action({
            type: "moveMoney",
            from: "food",
            to,
            month: "2026-10",
            amount,
          }),
        ];
        await steps(ctx.a, move("coffee", 2000));
        await (recover ? failAndRestore : steps)(ctx.b, move("dining", 3000));
        const out = await finish(ctx);

        assert.deepEqual(
          ["food", "coffee", "dining"].map(
            (id) => out.assignments.find((c) => c.categoryId === id)?.amount,
          ),
          [5000, 2000, 3000],
        );
      },
      { assignments: [cell("food", 10000)] },
    );
  }
  for (const separate of [false, true]) {
    await test(
      "split-clear-" + separate,
      "a manual clear behaves consistently alongside a blocked split change",
      async (ctx) => {
        const [a, b] = [ctx.a, ctx.b];
        await change(a, "T", (t) => {
          t.splits.splice(0, 1);
          t.amount = -600;
        });
        const row = find((await load(b)).budget, "T");
        row.splits.splice(1, 1);
        row.amount = -400;
        row.memo = "same note";
        const commands = [];
        if (separate)
          commands.push(
            action({
              type: "bulk",
              ids: ["T"],
              operation: "status",
              value: "cleared",
            }),
          );
        else row.status = "cleared";
        await steps(b, [saveRow(row), ...commands]);
        const before = find((await load(b)).budget, "T");
        assert.deepEqual(
          [before.amount, before.memo, before.status],
          [-400, "same note", "cleared"],
        );
        const current = find(await finish(ctx), "T");

        assert.deepEqual(
          [current.amount, current.memo, current.status],
          [-600, "same note", "cleared"],
        );
      },
      {
        transactions: [
          {
            ...tx("T"),
            splits: [
              { legId: "lg-a", amount: -400, categoryId: "food" },
              { legId: "lg-b", amount: -600, categoryId: "coffee" },
            ],
          },
        ],
      },
    );
  }
}
