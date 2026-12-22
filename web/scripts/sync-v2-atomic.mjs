import assert from "node:assert/strict";
import { writeFile, mkdir, cp, rename } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { sep } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { syncState } from "./sync-v2-state.mjs";

async function readDb(device, load, query) {
  const db = new DatabaseSync((await load(device)).databasePath, {
    readOnly: true,
  });
  try {
    return db
      .prepare(query)
      .all()
      .map((row) => JSON.parse(row.value));
  } finally {
    db.close();
  }
}

export async function actionCases({
  fleet,
  check,
  share,
  budget,
  tx,
  steps,
  action,
  preview,
  match,
  settle,
  load,
  find,
  wake,
  open,
  converged,
  saveRow,
  passphrase,
  historyStep,
}) {
  const test = async (id, proves, fn, initial = {}) =>
    check(id, { proves, protocol: "2" }, async () => {
      const ds = await fleet(id, [["first"], ["second"], ["observer"]]);
      const [a, b, c] = ds;
      const remote = await share(
        a,
        ds,
        budget(id, { schemaVersion: 4, ...initial }),
      );
      await steps(a, [saveRow(tx("base", { category: "vacation" }))]);
      await settle(ds);
      for (const d of ds) assert.ok(find((await load(d)).budget, "base"));
      const report = async (d) => {
        const result = await wake(d);
        assert.equal(result.budgets.length, 1);
        return result.budgets[0];
      };
      const race = async () => {
        let won = false;
        b.fault.beforeCommit = async () => {
          const first = await report(a);
          assert.equal(first.state, "uploaded");
          won = true;
        };
        const second = await report(b);
        assert.ok(won, "did not race two uploads");
        console.log(id, "racing upload", second.state);
      };
      await fn({ ds, a, b, c, remote, report, race });
    });
  const assign = (categoryId, amount) =>
    action({ type: "assignAmount", month: "2026-10", categoryId, amount });
  const change = async (d, id, fn) => {
    const t = find((await load(d)).budget, id);
    fn(t);
    await steps(d, [saveRow(t)]);
  };
  if (process.argv.includes("--structural")) {
    const { structuralCases } = process.argv.includes("--decisions")
      ? await import("./sync-v2-decisions.mjs")
      : process.argv.includes("--execution")
        ? await import("./sync-v2-execution.mjs")
        : await import("./sync-v2-structural.mjs");
    return structuralCases({
      test,
      assign,
      change,
      budget,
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
    });
  }
  await test(
    "independent-save",
    "retiring one assignment target leaves an unrelated memo in the same save intact",
    async ({ ds, a, b, remote, report }) => {
      await steps(a, [action({ type: "deleteCategory", id: "dining" })]);
      await steps(b, [
        assign("dining", 123),
        saveRow({ ...find((await load(b)).budget, "base"), memo: "keep me" }),
      ]);
      await report(a);
      await report(b);
      await settle(ds);
      const out = await converged(ds, remote);
      assert.equal(find(out, "base").memo, "keep me");
      assert.ok(!out.assignments.some((row) => row.categoryId === "dining"));
      const { outcomes } = syncState((await load(b)).databasePath);
      assert.ok(
        outcomes.some(
          (r) =>
            r.recoverable === 1 &&
            r.operations === 2 &&
            r.outcome === "partially applied",
        ),
        JSON.stringify(outcomes),
      );
    },
  );
  for (const [field, value] of [
    ["memo", "same note"],
    ["status", "cleared"],
  ]) {
    await test(
      "equal-" + field,
      "a later identical " +
        field +
        " survives an earlier device's queued Undo",
      async ({ a, b, ds, remote, report }) => {
        await change(a, "base", (row) => {
          row[field] = value;
        });
        await change(b, "base", (row) => {
          row[field] = value;
          row.payee = "New payee";
        });
        await report(a);
        await report(b);
        await historyStep(a, "undo_budget");
        await settle([b, a, ds[2]], 3);
        const current = find(await converged(ds, remote), "base");
        assert.equal(current[field], value);
        assert.equal(current.payee, "New payee");
        const { outcomes } = syncState((await load(a)).databasePath);
        assert.ok(
          outcomes.some(
            (r) => r.source === "history" && r.outcome === "later writer",
          ),
        );
      },
    );
  }
  await test(
    "independent",
    "two purchases, a memo and a clear survive racing commits",
    async ({ ds, a, b, remote, race }) => {
      await change(a, "base", (t) => {
        t.memo = "note";
      });
      await change(b, "base", (t) => {
        t.status = "cleared";
      });
      await steps(a, [saveRow(tx("T1", { payee: "Shop" }))]);
      await steps(b, [saveRow(tx("T2", { payee: "Shop" }))]);
      await race();
      await settle(ds);
      const out = await converged(ds, remote);
      assert.deepEqual(
        [find(out, "base").memo, find(out, "base").status],
        ["note", "cleared"],
      );
      assert.ok(find(out, "T1") && find(out, "T2"));
    },
  );
  await test(
    "restored-journal",
    "an older device image containing a delivered edit drains without reapplying it",
    async ({ a, b, c, report }) => {
      // Simulate restoring an entire device directory. Keep both test images intact.
      const scratch = fileURLToPath(
        new URL("../../crates/target/sync-v2-checks/", import.meta.url),
      );
      assert.ok(
        a.folder.startsWith(scratch) &&
          a.folder.endsWith(sep + "restored-journal" + sep + "first"),
      );
      await change(a, "base", (t) => {
        t.memo = "initial";
      });
      assert.equal(syncState((await load(a)).databasePath).queued, 1);
      await a.halt();
      await cp(a.folder, a.folder + ".early", {
        recursive: true,
        force: false,
        errorOnExist: true,
      });
      a.start();
      await a.call("sync_unlock", { secret: passphrase });
      assert.equal((await report(a)).state, "uploaded");
      await report(b);
      assert.equal(find((await load(b)).budget, "base").memo, "initial");
      await change(b, "base", (t) => {
        t.memo = "later";
      });
      assert.equal((await report(b)).state, "uploaded");
      await a.halt();
      await rename(a.folder, a.folder + ".delivered");
      await rename(a.folder + ".early", a.folder);
      a.start();
      await a.call("sync_unlock", { secret: passphrase });
      // A fresh offline purchase shares this queue with the rolled-back edit.
      // Only the ID already in the verified remote prefix may be retired.
      await steps(a, [saveRow(tx("after-restore"))]);
      assert.equal(syncState((await load(a)).databasePath).queued, 2);
      const states = [];
      for (let n = 0; n < 3; n++) {
        const row = await report(a);
        states.push([row.state, row.message]);
      }
      await report(c);
      const { appliedThrough, queued } = syncState(
        (await load(a)).databasePath,
      );
      const local = find((await load(a)).budget, "base").memo;
      const observer = find((await load(c)).budget, "base").memo;
      console.log(
        "restored-journal",
        JSON.stringify({ states, appliedThrough, queued, local, observer }),
      );
      assert.deepEqual([queued, local, observer], [0, "later", "later"]);
      for (const device of [a, c]) {
        const rows = (await load(device)).budget.transactions;
        assert.equal(rows.filter((t) => t.id === "after-restore").length, 1);
      }
    },
  );
  for (const racing of [false, true]) {
    for (const kind of ["category", "splits"]) {
      const key = kind + (racing ? "-race" : "-offline");
      await test(
        key,
        "two locally valid saves leave a readable stream",
        async ({ a, b, c, report, race, ds, remote }) => {
          if (kind === "category") {
            await steps(a, [action({ type: "deleteCategory", id: "dining" })]);
            await steps(b, [assign("dining", 123)]);
          } else {
            for (const [i, d] of [a, b].entries())
              await change(d, "T", (t) => {
                t.splits.splice(i, 1);
                t.amount = t.splits[0].amount;
              });
          }
          if (racing) await race();
          else {
            await report(a);
            await report(b);
          }
          const observed = [];
          for (const d of [a, b, c]) {
            const res = await report(d);
            const { appliedThrough, fetchThrough, queued, dirty } = syncState(
              (await load(d)).databasePath,
            );
            observed.push([
              d.name,
              res.state,
              res.message,
              { appliedThrough, fetchThrough, queued, dirty },
            ]);
          }
          const retryDevice = racing ? c : b;
          await retryDevice.restart();
          await retryDevice.call("sync_unlock", { secret: passphrase });
          const restart = await report(retryDevice);
          console.log(
            key,
            JSON.stringify({ observed, restart: restart.state }),
          );
          assert.ok(
            observed.every((q) => q[1] !== "error") &&
              restart.state !== "error",
          );
          await steps(c, [saveRow(tx("following"))]);
          await settle(ds);
          const out = await converged(ds, remote);
          assert.ok(find(out, "following"));
          if (kind === "category") {
            assert.ok(!out.categories.some((c) => c.id === "dining"));
            assert.ok(!out.assignments.some((a) => a.categoryId === "dining"));
          } else {
            assert.deepEqual(
              find(out, "T").splits.map((l) => l.amount),
              [-600],
            );
          }
          {
            const { outcomes } = syncState((await load(b)).databasePath);
            assert.ok(
              outcomes.some(
                (r) =>
                  r.recoverable === 1 &&
                  r.outcome ===
                    (kind === "category"
                      ? "retired funding target"
                      : "last required split"),
              ),
              JSON.stringify(outcomes),
            );
          }
          for (const device of ds) {
            const state = syncState((await load(device)).databasePath);
            assert.deepEqual(
              [state.queued, state.dirty, state.fetchThrough],
              [0, 0, null],
            );
          }
        },
        kind === "category"
          ? {}
          : {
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

  for (const batched of [true, false]) {
    await test(
      batched ? "match-batched" : "match-separate",
      "bank ownership survives a withdrawn competing match",
      async ({ ds, a, b, c, remote, report }) => {
        for (const [d, id] of [
          [a, "X"],
          [b, "Y"],
        ]) {
          const row = await preview(d, "checking", "-10.00", "row");
          await steps(d, [match("checking", row, id)]);
        }
        await report(a);
        if (!batched) await report(b);
        await change(b, "Y", (t) => {
          t.amount = t.splits[0].amount = -9900;
        });
        if (batched && !process.argv.includes("--compat")) {
          const [{ base, writers }] = await readDb(
            a,
            load,
            "SELECT data AS value FROM sync_binding_v2",
          );
          const actions = await readDb(
            b,
            load,
            "SELECT json_extract(CAST(body AS TEXT),'$.action') AS value FROM sync_authored ORDER BY revision",
          );
          assert.equal(actions.length, 2);
          await mkdir(
            new URL(
              "../../crates/target/sync-architecture-audit/",
              import.meta.url,
            ),
            {
              recursive: true,
            },
          );
          await writeFile(
            new URL(
              "../../crates/target/sync-architecture-audit/claims.json",
              import.meta.url,
            ),
            JSON.stringify({
              base,
              actions,
              writers: writers?.confirmed ?? {},
            }),
          );
        }
        await settle(ds, 3);
        const out = await converged(ds, remote);
        const repeat = await preview(c, "checking", "-10.00", "row");
        console.log(
          "match",
          batched,
          find(out, "X").status,
          find(out, "Y").status,
          repeat.duplicate,
        );
        assert.equal(repeat.duplicate, true);
        assert.deepEqual(
          [find(out, "X").status, find(out, "Y").status],
          ["cleared", "uncleared"],
        );
      },
      { transactions: ["X", "Y"].map((id) => tx(id, { payee: "Shop" })) },
    );
  }
  await test(
    "identical-moves",
    "two independent identical moves count twice",
    async ({ a, b, ds, remote, race }) => {
      for (const d of [a, b]) {
        await steps(d, [
          action({
            type: "moveMoney",
            month: "2026-10",
            from: "food",
            to: "coffee",
            amount: 100,
          }),
        ]);
      }
      await race();
      await settle(ds);
      const out = await converged(ds, remote);
      assert.deepEqual(
        Object.fromEntries(
          out.assignments.map((a) => [a.categoryId, a.amount]),
        ),
        {
          food: 800,
          coffee: 200,
        },
      );
      assert.equal(new Set(out.moneyMoves.map((r) => r.operationId)).size, 2);
    },
    { assignments: [{ month: "2026-10", categoryId: "food", amount: 1000 }] },
  );
  for (const amount of [100, 200]) {
    await test(
      "moves" + amount,
      "moves from the same source preserve both commands",
      async ({ ds, a, b, remote }) => {
        for (const [d, to, n] of [
          [a, "coffee", 100],
          [b, "dining", amount],
        ]) {
          await steps(d, [
            action({
              type: "moveMoney",
              month: "2026-10",
              from: "food",
              to,
              amount: n,
            }),
          ]);
        }
        await settle(ds, 3);
        const out = await converged(ds, remote);
        const result = Object.fromEntries(
          out.assignments.map((a) => [a.categoryId, a.amount]),
        );
        console.log("moves", amount, result, "history", out.moneyMoves?.length);
        assert.deepEqual(result, {
          food: 1000 - 100 - amount,
          coffee: 100,
          dining: amount,
        });
      },
      { assignments: [{ month: "2026-10", categoryId: "food", amount: 1000 }] },
    );
  }
  await test(
    "undo-create",
    "Undo jointly removes a new category and its sole purchase",
    async ({ a }) => {
      await steps(a, [
        action({
          type: "saveCategory",
          id: "new",
          name: "New",
          group: "Everyday",
        }),
        saveRow(tx("new-t", { category: "new" })),
      ]);
      await historyStep(a, "undo_budget");
      const state = (await load(a)).budget;
      assert.ok(
        !find(state, "new-t") && !state.categories.some((c) => c.id === "new"),
      );
    },
  );
  await test(
    "undo-lock",
    "Undo cannot invalidate a later reconciliation",
    async ({ ds, a, b, remote, report }) => {
      await change(a, "T", (t) => {
        t.amount = t.splits[0].amount = -2000;
      });
      await settle(ds);
      await steps(b, [
        {
          method: "reconcile",
          params: {
            accountId: "checking",
            balance: 498000,
            date: "2026-10-12",
            adjustmentId: "adjust",
          },
        },
      ]);
      assert.equal(find((await load(b)).budget, "T").status, "reconciled");
      assert.equal((await report(b)).state, "uploaded");
      assert.equal(find((await load(a)).budget, "T").status, "cleared");
      await historyStep(a, "undo_budget");
      await settle([b, a, ds[2]], 3);
      const current = find(await converged(ds, remote), "T");
      console.log("undo-lock", current.amount, current.status);
      assert.deepEqual([current.amount, current.status], [-2000, "reconciled"]);
      {
        const undo = syncState((await load(a)).databasePath).outcomes.find(
          (r) => r.source === "history",
        );
        const later = syncState((await load(b)).databasePath).outcomes[0];
        assert.equal(undo?.outcome, "later writer");
        assert.ok(undo.blockers.includes(later.editId));
      }
    },
    { transactions: [tx("T", { status: "cleared" })] },
  );
}
