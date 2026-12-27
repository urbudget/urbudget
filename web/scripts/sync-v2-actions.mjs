// Permanent regressions from the ordered-edits review, on real native stores.
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { syncState } from "./sync-v2-state.mjs";

export async function actionCases({ fleet, check, share, budget, tx, steps, action, preview, match,
  settle, load, find, wake, open, converged, saveRow, backups, passphrase, historyStep }) {
  const test = (id, proves, run) =>
    check(id, { proves, protocol: "2" }, async () => {
      const ds = await fleet(id, [["a"], ["b"], ["observer"]]);
      const [a, b, c] = ds;
      const link = async (transactions) => {
        const m = budget(id, { schemaVersion: 4, transactions });
        for (const acct of ["savings", "house"])
          m.accounts.push({ ...m.accounts[0], id: acct, name: acct });
        return share(a, ds, m);
      };
      const finish = async (remote, first = a) => {
        const last = first === a ? b : a;
        await wake(first);
        const report = await wake(last);
        assert.ok(report.budgets.every(e => !e.review && !e.conflicts?.length &&
          !["error","conflict"].includes(e.state)), JSON.stringify(report.budgets));
        await last.restart();
        await last.call("sync_unlock", { secret: passphrase });
        await settle(ds, 3);
        const flags = [];
        for (const d of ds) flags.push((await open(d, remote)).pending);
        assert.deepEqual(flags, [false, false, false]);
        return converged(ds, remote);
      };
      await run({ a, b, c, link, finish, ds });
    });
  const split = (transfer = false) => ({
    ...tx("T"),
    splits: [
      { legId: "lg-first", categoryId: "food", amount: -600 },
      {
        legId: "lg-second",
        amount: -400,
        ...(transfer
          ? {
              categoryId: null,
              transferAccountId: "savings",
              transferStatus: "uncleared",
            }
          : { categoryId: "dining" }),
      },
    ],
  });
  const edit = async (d, fn, id = "T") => {
    const item = find((await load(d)).budget, id);
    fn(item);
    return steps(d, [saveRow(item)]);
  };
  const pending = async (d) => {
    const state = syncState((await load(d)).databasePath);
    assert.equal(state.queued, state.recent.length);
    return state.recent.map(row => row.revision).reverse();
  };
  for (const reverse of [false, true]) {
    const suffix = reverse ? "B" : "A";
    await test(
      "END" + suffix,
      "a split endpoint race cannot block later purchases",
      async ({ a, b, c, link, finish }) => {
        const remote = await link([split(true)]);
        await edit(a, (t) => {
          t.accountId = "house";
        });
        await edit(b, (t) => {
          t.splits[1].transferAccountId = "house";
        });
        const last = reverse ? a : b;
        await wake(reverse ? b : a);
        const raced = await wake(last);
        assert.ok(raced.budgets.every(e => !e.review && !["error","conflict"].includes(e.state)),
          JSON.stringify(raced.budgets));
        await steps(last, [saveRow(tx("NEXT"))]);
        const out = await finish(remote, reverse ? b : a);
        assert.ok(find(out, "NEXT"));
        const t = find(out, "T");
        assert.notEqual(t.accountId, t.splits[1].transferAccountId);
      },
    );
    await test(
      "ADD" + suffix,
      "insertion and correction to a different keyed line both survive",
      async ({ a, b, link, finish }) => {
        const remote = await link([split()]);
        await edit(a, (t) => {
          t.splits[0].amount = -1600;
          t.amount = -2000;
        });
        await edit(b, (t) => {
          t.splits.push({ categoryId: "coffee", amount: -100 });
          t.amount = -1100;
        });
        const out = await finish(remote, reverse ? b : a);
        assert.deepEqual(
          find(out, "T").splits.map((s) => s.amount),
          [-1600, -400, -100],
        );
        assert.equal(find(out, "T").amount, -2100);
      },
    );
    await test(
      "TWINS" + suffix,
      "an unkeyed pair keeps a category change and an independent expansion",
      async ({ a, b, link, finish }) => {
        const t = split();
        t.splits = [0, 1].map(() => ({ categoryId: "food", amount: -500 }));
        const remote = await link([t]);
        await edit(a, (t) => {
          t.splits[0].categoryId = "coffee";
        });
        await edit(b, (t) => {
          t.splits.push({ categoryId: "dining", amount: -250 });
          t.amount = -1250;
        });
        const out = await finish(remote, reverse ? b : a);
        assert.equal(find(out, "T").amount, -1250);
        assert.deepEqual(
          find(out, "T")
            .splits.map((s) => s.categoryId)
            .sort(),
          ["coffee", "dining", "food"],
        );
      },
    );
  }
  for (const depth of [1, 2])
    await test(
      "UNDO" + depth,
      "undo before publication cannot overwrite another device's memo",
      async ({ a, b, link, finish }) => {
        const remote = await link([tx("T")]);
        await edit(b, (t) => {
          t.memo = "remote";
        });
        await edit(a, (t) => {
          t.memo = "local";
        });
        if (depth === 2)
          await edit(a, (t) => {
            t.payee = "edited";
          });
        for (let n = 0; n < depth; n++) await historyStep(a, "undo_budget");
        assert.deepEqual(await pending(a), [], "Undo must cancel the exact unsent tail");
        assert.equal(find((await load(a)).budget, "T").memo, "");
        await steps(a, [saveRow(tx("NEXT"))]);
        const out = await finish(remote, b);
        assert.ok(find(out, "NEXT"));
        assert.equal(find(out, "T").memo, "remote");
      },
    );
  await test(
    "SAME-VALUE",
    "an identical later write invalidates stale history and refreshes the open host",
    async ({ a, b, link, finish }) => {
      const remote = await link([tx("T")]);
      for (const device of [a,b]) await edit(device, t => { t.memo = "same"; });
      await wake(a);
      const prior = await load(a);
      assert.equal(prior.undoAvailable, true);
      await wake(b);
      const report = await wake(a);
      const current = await load(a);
      assert.equal(report.openChanged,true);
      assert.notEqual(current.token,prior.token);
      assert.equal(current.undoAvailable,false);
      assert.equal(find(current.budget, "T").memo, "same");
      await edit(a, t => { t.payee = "next"; });
      assert.equal(find(await finish(remote), "T").payee, "next");
    },
  );
  await test(
    "REDO",
    "Redo gets its own identity and cannot erase a later write",
    async ({ a, b, link, finish }) => {
      const remote = await link([tx("T")]);
      await edit(a, t => { t.memo = "original"; });
      const id = async () => syncState((await load(a)).databasePath).recent[0].editId;
      const original = await id();
      await historyStep(a, "undo_budget");
      assert.deepEqual(await pending(a), []);
      await historyStep(a, "redo_budget");
      assert.notEqual(await id(), original);
      await settle([a,b],2);
      assert.equal(find((await load(b)).budget,"T").memo, "original");
      await historyStep(a, "undo_budget");
      await settle([a,b],2);
      assert.equal(find((await load(b)).budget,"T").memo, "");
      await edit(b, t => { t.memo = "later"; });
      await historyStep(a, "redo_budget");
      const out = find(await finish(remote,b), "T");
      assert.equal(out.memo, "later");
    },
  );
  for (const mode of ["newer", "independent", "aba"])
    await test(
      "DELIVERED-" + mode,
      "Undo after a receipt only changes fields still owned by that edit",
      async ({ a, b, link, finish }) => {
        const remote = await link([tx("T")]);
        await edit(a, t => { t.memo = "original"; });
        await settle([a, b], 2);
        assert.deepEqual(await pending(a), []);
        assert.equal(find((await load(b)).budget, "T").memo, "original");
        await edit(b, t => {
          if (mode !== "independent") t.memo = "newer";
          t.payee = "other device";
        });
        if (mode === "aba") await edit(b, t => { t.memo = "original"; });
        await historyStep(a, "undo_budget");
        assert.equal(find((await load(a)).budget, "T").memo, "");
        const out = find(await finish(remote, b), "T");
        assert.equal(out.payee, "other device");
        assert.equal(out.memo, mode === "aba" ? "original" : mode === "newer" ? "newer" : "");
      },
    );
  for (const mode of ["amount", "move"])
    await test(
      "MATCH" + mode,
      "an invalid pending claim cannot displace an accepted match",
      async ({ a, b, c, link, finish }) => {
        const remote = await link(
          ["X", "Y"].map((id) => tx(id, { payee: "Shop" })),
        );
        for (const [d, id] of [
          [a, "X"],
          [b, "Y"],
        ]) {
          const row = await preview(d, "checking", "-10.00", "row");
          await steps(d, [match("checking", row, id)]);
        }
        await edit(
          b,
          (t) => {
            if (mode === "amount") {
              t.amount = t.splits[0].amount = -9900;
            } else t.accountId = "house";
          },
          "Y",
        );
        const y = find((await load(b)).budget, "Y");
        assert.equal((await pending(b)).length, 2);
        assert.ok(!y.bankImportMatches?.checking);
        const out = await finish(remote);
        const repeated = await preview(c, "checking", "-10.00", "row");
        assert.ok(find(out, "X").bankImportMatches?.checking);
        assert.equal(find(out, "X").status, "cleared");
        assert.ok(!find(out, "Y").bankImportMatches?.checking);
        assert.equal(repeated.duplicate, true);
      },
    );

  for (const reverse of [false, true]) {
    await test(
      "REIMPORT" + (reverse ? "B" : "A"),
      "both confirmed bank IDs are still recognized after ownership settles",
      async ({ a, b, c, link, finish }) => {
        const remote = await link(
          ["X", "Y"].map((id) => tx(id, { payee: "Shop" })),
        );
        for (const [d, fit, id] of [
          [a, "first", "X"],
          [a, "second", "X"],
          [b, "first", "Y"],
        ]) {
          const row = await preview(d, "checking", "-10.00", fit);
          await steps(d, [match("checking", row, id)]);
        }
        const last = reverse ? a : b;
        await wake(reverse ? b : a);
        await wake(last);
        await steps(last, [saveRow(tx("NEXT"))]);
        const out = await finish(remote, reverse ? b : a);
        assert.ok(find(out, "NEXT"));
        const claims = ["X", "Y"].map((id) =>
          Object.keys(find(out, id).bankImportRows ?? {}),
        );
        assert.deepEqual(
          claims.map((keys) => keys.length),
          reverse ? [2, 0] : [1, 1],
        );
        assert.equal(new Set(claims.flat()).size, 2);
        for (const d of [c, a, b])
          for (const fit of ["first", "second"]) {
            const repeated = await preview(d, "checking", "-10.00", fit);
            assert.equal(repeated.duplicate, true, fit);
          }
      },
    );
  }

  for (const reverse of [false, true]) {
    const suffix = reverse ? "B" : "A";
    await test(
      "SINGLE" + suffix,
      "categorizing an ordinary purchase survives adding another line",
      async ({ a, b, link, finish }) => {
        const remote = await link([tx("T")]);
        await edit(a, (t) => {
          t.splits[0].categoryId = "coffee";
        });
        await edit(b, (t) => {
          t.splits.push({ categoryId: "dining", amount: -250 });
          t.amount = -1250;
        });
        const out = await finish(remote, reverse ? b : a);
        const t = find(out, "T");
        assert.equal(t.amount, -1250);
        assert.deepEqual(
          t.splits.map((s) => s.categoryId),
          ["coffee", "dining"],
        );
      },
    );
    await test(
      "SAME" + suffix,
      "an identical move cannot undo a clear of the new account",
      async ({ a, b, link, finish }) => {
        const remote = await link([tx("T")]);
        for (const d of [a, b])
          await edit(d, (t) => {
            t.accountId = "house";
          });
        await steps(a, [
          action({
            type: "bulk",
            operation: "status",
            accountId: "house",
            value: "cleared",
            ids: ["T"],
          }),
        ]);
        await edit(b, (t) => {
          t.memo = "kept";
        });
        const out = await finish(remote, reverse ? b : a);
        const t = find(out, "T");
        assert.equal(t.accountId, "house");
        assert.equal(t.memo, "kept");
        assert.equal(t.status, "cleared");
      },
    );
    await test(
      "AWAY" + suffix,
      "a clear cannot cross a move away and back",
      async ({ a, b, link, finish }) => {
        const remote = await link([tx("T")]);
        await edit(a, (t) => {
          t.accountId = "house";
        });
        await edit(a, (t) => {
          t.accountId = "checking";
        });
        await steps(b, [
          action({
            type: "bulk",
            operation: "status",
            accountId: "checking",
            value: "cleared",
            ids: ["T"],
          }),
        ]);
        await edit(b, (t) => {
          t.memo = "kept";
        });
        const out = await finish(remote, reverse ? b : a);
        const t = find(out, "T");
        assert.equal(t.accountId, "checking");
        assert.equal(t.memo, "kept");
        assert.equal(t.status, "uncleared");
      },
    );
  }
  await test(
    "REPAIR",
    "correcting a conflicting transfer lets the queue drain",
    async ({ a, b, link, finish }) => {
      const remote = await link([split(true)]);
      await edit(a, (t) => {
        t.accountId = "house";
      });
      await edit(b, (t) => {
        t.splits[1].transferAccountId = "house";
      });
      await wake(a);
      await wake(b);
      const accepted = find((await load(b)).budget, "T");
      assert.deepEqual([accepted.accountId, accepted.splits[1].transferAccountId], ["house", "savings"]);
      await steps(b, [saveRow(tx("NEXT"))]);
      await edit(b, (t) => {
        t.splits[1].transferAccountId = "checking";
      });
      const local = find((await load(b)).budget, "T");
      assert.equal(local.splits[1].transferAccountId, "checking");
      assert.equal((await pending(b)).length, 2, "only the purchase and correction remain");
      const out = await finish(remote);
      assert.ok(find(out, "NEXT"));
      assert.equal(find(out, "T").splits[1].transferAccountId, "checking");
    },
  );
  await test(
    "FRESH",
    "a single line created after enrollment keeps its new category on expansion",
    async ({ a, b, link, finish, ds }) => {
      const remote = await link([]);
      await steps(a, [saveRow(tx("T"))]);
      await settle(ds);
      await converged(ds, remote);
      const initialLine = find((await load(b)).budget, "T").splits[0].legId;
      assert.ok(initialLine, "the original single line already has an ID");
      await edit(a, t => { t.splits[0].categoryId = "coffee"; });
      await edit(b, t => {
        t.splits.push({ categoryId: "dining", amount: -250 });
        t.amount = -1250;
      });
      const out = await finish(remote);
      assert.equal(find(out, "T").splits[0].legId, initialLine);
      assert.equal(find(out, "T").amount, -1250);
      assert.deepEqual(
        find(out, "T").splits.map((s) => s.categoryId),
        ["coffee", "dining"],
      );
    },
  );
  await test(
    "INSERT",
    "two new identified lines both survive",
    async ({ a, b, link, finish }) => {
      const remote = await link([split()]);
      for (const [d, amount, categoryId] of [
        [a, -100, "food"],
        [b, -250, "coffee"],
      ]) {
        await edit(d, (t) => {
          t.splits.push({ categoryId, amount });
          t.amount += amount;
        });
      }
      const out = await finish(remote);
      assert.deepEqual(
        find(out, "T")
          .splits.map((s) => s.amount)
          .sort((x, y) => x - y),
        [-600, -400, -250, -100],
      );
      assert.equal(find(out, "T").amount, -1350);
    },
  );
  await test(
    "GROUPED",
    "a correction in the same save as a bank match keeps the other owner",
    async ({ a, b, link, finish }) => {
      const remote = await link(
        ["X", "Y"].map((id) => tx(id, { payee: "Shop" })),
      );
      for (const [d, id] of [
        [a, "X"],
        [b, "Y"],
      ]) {
        const row = await preview(d, "checking", "-10.00", "row");
        const actions = [match("checking", row, id)];
        if (d === b)
          actions.push(saveRow(tx("Y", { payee: "Shop", amount: -9900 })));
        await steps(d, actions);
      }
      const out = await finish(remote);
      assert.ok(find(out, "X").bankImportMatches?.checking);
      assert.equal(find(out, "X").status, "cleared");
      assert.ok(!find(out, "Y").bankImportMatches?.checking);
    },
  );
  await test(
    "CHECKPOINT-UNDO",
    "Undo after compaction keeps a newer memo and can still undo the unchanged payee",
    async ({ a, b, c, link, finish }) => {
      const remote = await link([tx("T", { payee: "Shop" })]);
      await edit(c, t => { t.payee = "my edit"; });
      await settle([c, a, b], 2);
      assert.equal(find((await load(b)).budget, "T").payee, "my edit");
      for (let k = 1; k <= 34; k++) {
        await edit(a, t => { t.memo = "revision-" + k; });
        await wake(a);
      }
      // The original edit is now visible only in the encrypted checkpoint.
      await historyStep(c, "undo_budget");
      await wake(c);
      const out = find(await finish(remote), "T");
      assert.equal(out.memo, "revision-34");
      assert.equal(out.payee, "Shop");
    },
  );
  await test(
    "RETENTION",
    "only one readable backup after upgrade and 36 updates including checkpoint rotation",
    async ({ a, b, c, link, finish, ds }) => {
      const remote = await share(
        a,
        ds,
        budget("Retention", { transactions: [tx("X", { payee: "Shop" })] }),
      );
      await c.call("set_backup_retention", { keep: 5 });
      // A match is now compatible with schema 2. Use an actual upgrade as
      // the first edit so revision 1 must be recoverable after rotation.
      await steps(a, [
        action({ type: "setReconciledProtection", accountId: "checking", enabled: true }),
      ]);
      await settle(ds);
      for (const d of [b, c]) assert.equal((await backups(d)).length, 1);
      for (let k = 1; k <= 36; k++) {
        await edit(
          a,
          (t) => {
            t.memo = "revision-" + k;
          },
          "X",
        );
        // Leave c offline until the first checkpoint has replaced its parent.
        await settle([a, b], 1);
      }
      const out = await finish(remote);
      assert.equal(find(out, "X").memo, "revision-36");
      for (const d of [b, c]) {
        const files = await backups(d);
        assert.equal(files.length, 1);
        const db = new DatabaseSync(files[0].path, { readOnly: true });
        try {
          assert.equal(
            db.prepare("PRAGMA quick_check").get().quick_check,
            "ok",
          );
          assert.equal(
            db.prepare("SELECT revision FROM metadata WHERE id=1").get()
              .revision,
            1,
          );
        } finally {
          db.close();
        }
      }
    },
  );
}
