// Regression tests for the ordered journal using real clients and a local Worker.
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";

// For checks with both publication orders, the suffix names the last writer.
export async function orderedCases({ fleet, check, share, budget, tx, steps, action, preview, match, settle, load, find, wake, entries, open, converged, format, saveRow, backups, summary, passphrase }) {
  const clients = (scope, specs) => fleet(scope, specs);
  const scenario = (id, options, run) =>
    check(id, { ...options, protocol: "2" }, run);

  // All supported builds must preserve independent manual clearing.
  for (const schemaVersion of [3, 4]) {
    await scenario(
      "WRITER" + schemaVersion,
      { proves: "losing a bank match preserves an explicit clear" },
      async () => {
        const ds = await clients("writer" + schemaVersion, [
          ["first"],
          ["last"],
          ["reader"],
        ]);
        const [a, b, c] = ds;
        const remote = await share(
          a,
          ds,
          budget("Writer" + schemaVersion, {
            schemaVersion,
            transactions: [
              tx("X", { payee: "Shop" }),
              tx("Y", { payee: "Shop" }),
            ],
          }),
        );
        await steps(a, [
          action({
            type: "bulk",
            operation: "status",
            ids: ["X"],
            accountId: "checking",
            value: "cleared",
          }),
        ]);
        for (const [device, id] of [
          [a, "X"],
          [b, "Y"],
        ]) {
          const row = await preview(device, "checking", "-10.00", "shared");
          await steps(device, [match("checking", row, id)]);
        }
        await a.restart();
        await a.call("sync_unlock", { secret: passphrase });
        await settle([a, c, b], 4);
        const out = await converged(ds, remote);
        const result = ["X", "Y"].map((id) => [
          id,
          find(out, id).status,
          !!find(out, id).bankImportMatches,
        ]);
        console.log(
          "OBS writer",
          schemaVersion,
          await format(c),
          JSON.stringify(result),
        );
        for (const d of ds)
          assert.equal((await open(d, remote)).pending, false);
        assert.deepEqual(result, [
          ["X", "cleared", false],
          ["Y", "cleared", true],
        ]);
      },
    );
  }

  for (const race of [false, true])
    await scenario(
      race ? "RETRY" : "DIRECT",
      { proves: "a bank claim remains when its competitor is invalid" },
      async () => {
        const ds = await clients("review" + race, [["A"], ["B"], ["C"]]);
        const [a, b, c] = ds;
        const remote = await share(
          a,
          ds,
          budget("Review" + race, {
            transactions: [
              tx("X", { payee: "Shop" }),
              tx("Y", { payee: "Shop" }),
            ],
          }),
        );
        for (const [device, id] of [
          [a, "X"],
          [b, "Y"],
        ])
          await steps(device, [
            match(
              "checking",
              await preview(device, "checking", "-10.00", "row"),
              id,
            ),
          ]);
        await wake(a);
        await wake(c);
        await steps(c, [saveRow(tx("Y", { amount: -9900, payee: "Shop" }))]);
        let sent = false;
        const correct = async () => {
          await wake(c);
          sent = !(await entries(c)).find(
            (e) => e.remoteId === remote,
          ).pending;
        };
        if (race) b.fault.beforeCommit = correct;
        else await correct();
        await wake(b);
        assert.ok(sent);
        await b.restart();
        await b.call("sync_unlock", { secret: passphrase });
        await settle(ds, 4);
        const out = await converged(ds, remote);
        for (const d of ds)
          assert.equal((await open(d, remote)).pending, false);
        const result = ["X", "Y"]
          .map((id) => find(out, id))
          .map((t) => [t.id, t.amount, t.status, !!t.bankImportMatches]);
        console.log("OBS", race ? "retry" : "direct", JSON.stringify(result));
        assert.deepEqual(
          result,
          [
            ["X", -1000, "cleared", true],
            ["Y", -9900, "uncleared", false],
          ],
          "the only valid owner must retain its match",
        );
      },
    );

  for (const mode of ["TARGET", "LEGACY", "CONTROL"])
    for (const order of ["editor", "amount"])
      await scenario(
        mode + order,
        { proves: "independent split edits survive in either order" },
        async () => {
          const ds = await clients(mode + order, [
            ["editor"],
            ["amount"],
            ["observer"],
          ]);
          const [a, b, c] = ds;
          const m = budget(mode + order, { schemaVersion: 4 });
          for (const id of ["savings", "house"])
            m.accounts.push({ ...m.accounts[0], id, name: id });
          const item = tx("item");
          item.splits = [
            { categoryId: "food", amount: -600, memo: "lunch" },
            { amount: -400, categoryId: "dining", memo: "bus" },
          ];
          if (mode === "TARGET")
            item.splits[1] = {
              categoryId: null,
              amount: -400,
              transferAccountId: "savings",
              transferStatus: "uncleared",
            };
          if (mode !== "LEGACY")
            item.splits.forEach((s, i) => (s.legId = "lg-abc" + i));
          m.transactions.push(item);
          const remote = await share(a, ds, m);
          const first = find((await load(a)).budget, "item"),
            other = structuredClone(first);
          if (mode === "TARGET") first.splits[1].transferAccountId = "house";
          else first.splits[0].categoryId = "coffee";
          other.amount = -3000;
          if (mode === "TARGET") other.splits[0].amount = -2600;
          else {
            other.splits[1].amount = -2300;
            other.splits.push({
              amount: -100,
              categoryId: "dining",
              memo: "tea",
            });
          }
          await steps(a, [saveRow(first)]);
          await steps(b, [saveRow(other)]);
          await settle(order === "amount" ? [a, b, c] : [b, a, c], 4);
          await c.restart();
          await c.call("sync_unlock", { secret: passphrase });
          const out = await converged(ds, remote);
          for (const d of ds)
            assert.equal((await open(d, remote)).pending, false);
          const accounts = (await summary(c)).accounts;
          const balance = (id) => accounts.find((x) => x.id === id).balance;
          const t = find(out, "item");
          console.log(
            "OBS",
            mode,
            order,
            t.amount,
            JSON.stringify(
              t.splits.map((s) => [
                s.categoryId,
                s.transferAccountId,
                s.amount,
              ]),
            ),
            balance("checking"),
            balance("savings"),
            balance("house"),
          );
          assert.equal(t.amount, -3000);
          assert.equal(balance("checking"), 497000);
          if (mode === "TARGET") {
            assert.equal(t.splits[1].transferAccountId, "house");
            assert.deepEqual(
              [balance("savings"), balance("house")],
              [500000, 500400],
            );
          } else {
            assert.equal(t.splits[0].categoryId, "coffee");
            assert.equal(t.splits.length, 3);
          }
        },
      );

  for (const order of ["double", "single"])
    await scenario(
      "ALIAS" + order,
      {
        proves:
          "a competing match can displace the earlier of two confirmed claims",
      },
      async () => {
        const ds = await clients("alias" + order, [
          ["double"],
          ["single"],
          ["reader"],
        ]);
        const [a, b, c] = ds;
        const remote = await share(
          a,
          ds,
          budget("Ownership" + order, {
            schemaVersion: 4,
            transactions: [
              tx("X", { payee: "Shop" }),
              tx("Y", { payee: "Shop" }),
            ],
          }),
        );
        for (const [device, fit, id] of [
          [a, "first", "X"],
          [a, "second", "X"],
          [b, "first", "Y"],
        ]) {
          const row = await preview(device, "checking", "-10.00", fit);
          console.log(
            "OBS offered",
            device.name,
            fit,
            row.candidates,
            row.previouslyMatchedCandidates,
            row.duplicate,
          );
          await steps(device, [match("checking", row, id)]);
        }
        const [first, last] = order === "double" ? [b, a] : [a, b];
        await wake(first);
        await wake(c);
        const report = await wake(last);
        console.log(
          "OBS report",
          order,
          JSON.stringify(report.budgets.map((x) => [x.state, x.message])),
        );
        await steps(last, [saveRow(tx("NEXT"))]);
        await last.restart();
        await last.call("sync_unlock", { secret: passphrase });
        await settle(ds, 3);
        console.log(
          "OBS reader got NEXT",
          !!find((await load(c)).budget, "NEXT"),
          "pending",
          (await entries(last)).find(
            (e) => e.remoteId === remote,
          )?.pending,
        );
        const out = await converged(ds, remote);
        assert.ok(find(out, "NEXT"));
        const claims = ["X", "Y"].map((id) =>
          Object.keys(find(out, id).bankImportRows ?? {}),
        );
        assert.deepEqual(
          claims.map((keys) => keys.length),
          order === "double" ? [2, 0] : [1, 1],
        );
        assert.equal(new Set(claims.flat()).size, 2);
        for (const d of ds)
          assert.equal((await open(d, remote)).pending, false);
      },
    );

  await scenario(
    "SPACE",
    { proves: "clean followers and schema adoption reuse backups" },
    async () => {
      const ds = await clients("space", [["author"], ["observer"], ["capped"]]);
      const [a, b, c] = ds;
      const remote = await share(
        a,
        ds,
        budget("Retention", { transactions: [tx("X", { payee: "Shop" })] }),
      );
      await c.call("set_backup_retention", { keep: 5 });
      const snapshot = (path) => {
        const db = new DatabaseSync(path, { readOnly: true });
        try {
          assert.equal(db.prepare("PRAGMA quick_check").get().quick_check, "ok");
          return {
            revision: db.prepare("SELECT revision FROM metadata WHERE id=1").get().revision,
            storage: db.prepare("PRAGMA user_version").get().user_version,
            transaction: JSON.parse(db.prepare("SELECT data FROM transactions WHERE id=?").get("X").data),
          };
        } finally {
          db.close();
        }
      };
      const read = async (d) =>
        (await backups(d))
          .filter((file) => file.name.endsWith(".sqlite3"))
          .map((file) => snapshot(file.path));
      const followers = [b, c];
      const before = await Promise.all(followers.map(read));
      await steps(a, [
        match("checking", await preview(a, "checking", "-10.00", "row"), "X"),
      ]);
      await settle(ds);
      // Bank matches on a legacy budget stay compatible. They no longer
      // exercise the format transition that requires a verified backup.
      const previous = new Map();
      for (const [i, d] of followers.entries()) {
        assert.deepEqual(await format(d), { storage: 3, schema: 2 });
        assert.deepEqual(await read(d), before[i], "a bank match forced a backup");
        previous.set(d, snapshot((await load(d)).databasePath));
      }
      await steps(a, [
        action({ type: "setReconciledProtection", accountId: "checking", enabled: true }),
      ]);
      await settle(ds);
      const adoption = new Map();
      for (const d of followers) {
        assert.deepEqual(await format(d), { storage: 4, schema: 3 });
        const saved = await read(d);
        const original = previous.get(d);
        assert.deepEqual(
          saved.filter((copy) => copy.revision === original.revision),
          [original],
          "expected one intact copy of the revision before adoption",
        );
        adoption.set(d, saved);
      }
      for (let k = 1; k <= 8; k++) {
        await steps(a, [
          action({
            type: "bulk",
            operation: "memo",
            value: "edit" + k,
            accountId: "checking",
            ids: ["X"],
          }),
        ]);
        await settle(ds, 2);
      }
      await converged(ds, remote);
      for (const d of followers) {
        assert.deepEqual(await read(d), adoption.get(d), "clean follower made extra backups");
      }
      for (const d of ds) assert.equal((await open(d, remote)).pending, false);
    },
  );
  await scenario(
    "MOVE",
    { proves: "identical manual decisions stay equivalent after a move" },
    async () => {
      const ds = await clients("move", [["A"], ["B"], ["C"]]);
      const [a, b, c] = ds;
      const m = budget("Clear", {
        schemaVersion: 4,
        transactions: ["X", "Y", "Z"].map((id) => tx(id)),
      });
      m.accounts.push({ ...m.accounts[0], id: "savings", name: "Savings" });
      const remote = await share(a, ds, m);
      const status = (id, value) =>
        action({
          type: "bulk",
          operation: "status",
          accountId: "checking",
          ids: [id],
          value,
        });
      for (const id of ["X", "Y", "Z"]) {
        await steps(a, [status(id, "cleared")]);
        if (id === "X") continue;
        await steps(a, [status(id, "uncleared")]);
        await steps(a, [status(id, "cleared")]);
        if (id === "Z")
          await steps(a, [
            action({
              type: "bulk",
              operation: "memo",
              value: "note",
              accountId: "checking",
              ids: [id],
            }),
          ]);
      }
      await settle(ds);
      const base = await converged(ds, remote);
      assert.ok(base.transactions.every((t) => t.status === "cleared"));
      console.log(
        "OBS before",
        JSON.stringify(
          base.transactions.map((t) => [t.id, t.status, t.postingFacts]),
        ),
      );
      for (const t of base.transactions)
        await steps(b, [saveRow({ ...t, accountId: "savings" })]);
      await settle([b, a, c]);
      const out = await converged(ds, remote);
      console.log(
        "OBS moved",
        JSON.stringify(
          out.transactions.map((t) => [t.id, t.status, t.accountId, t.memo]),
        ),
      );
      assert.equal(
        new Set(out.transactions.map((t) => t.status)).size,
        1,
        "memo or prior un-clear changed result",
      );
      assert.ok(
        out.transactions.every(
          (t) => t.status === "uncleared" && t.accountId === "savings",
        ),
      );
    },
  );
}
