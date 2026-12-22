// Headless check of the QA budgets (Requests 35 and 36): the plain control and the labeled
// variant, each made in a fresh temporary folder, both read through the real Rust store
// (crates/urbudget-core/examples/qa_labeled.rs `check`).
// Usage: node --test scripts/qa/check-qa-budget.mjs   (needs Node 22.5+ and cargo)
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = fileURLToPath(new URL(".", import.meta.url));
const root = resolve(here, "../../..");
const generator = join(here, "make-qa-budget.mjs");

function run(command, args) {
  const r = spawnSync(command, args, { encoding: "utf8", maxBuffer: 1 << 26 });
  assert.equal(r.status, 0, `${command} ${args.join(" ")}\n${r.stderr}`);
  return r.stdout;
}
const lastJson = (text) => JSON.parse(text.trim().split("\n").at(-1));
const facts = (db) =>
  lastJson(run("cargo", ["run", "--quiet", "--locked", "--manifest-path", join(root, "crates/Cargo.toml"), "-p", "urbudget-core", "--example", "qa_labeled", "--", "check", db]));

test("the plain control opens as budget schema 2 and the labeled variant as schema 3 / storage protocol 4", () => {
  const dir = mkdtempSync(join(tmpdir(), "urbudget-qa-"));
  try {
    const plainDb = lastJson(run(process.execPath, [generator, join(dir, "plain")])).dbPath;
    const plain = facts(plainDb);
    // As written: legacy storage, schema 2. Opened through the store (on a copy), still schema 2.
    assert.deepEqual([plain.storage, plain.schema, plain.budgetSchema, plain.updateRequired, plain.valid], [2, 2, 2, false, true]);
    assert.deepEqual(plain.copyOpenedThroughStore, { storage: 3, schema: 2 });
    assert.equal(plain.subcategories, 0);
    assert.equal(plain.labeledLines, 0);

    const out = run(process.execPath, [generator, join(dir, "labeled"), "--labeled"]);
    const made = lastJson(out);
    // The upgrade commits without asking (the owner's decision of 19 December 2026).
    assert.deepEqual(made.approvals, []);
    assert.deepEqual([made.upgrade.from, made.upgrade.to, made.upgrade.storageTo], [2, 3, 4]);
    const labeled = facts(join(dir, "labeled", "budget.sqlite3"));
    assert.deepEqual(labeled, made.after);
    assert.deepEqual([labeled.storage, labeled.schema, labeled.budgetSchema, labeled.updateRequired, labeled.valid], [4, 3, 3, false, true]);
    assert.equal(labeled.copyOpenedThroughStore, null);
    assert.equal(labeled.transactions, plain.transactions + 7, "A4's three, two refunds, a payment and its charge");
    for (const key of ["labeledLines", "payeeDefaultsWithChild", "payeeRulesWithChild", "scheduleLinesWithChild", "loanPlans", "loanCharges", "reconciledProtection", "forecastTreatments"])
      assert.ok(labeled[key] > 0, key);
    assert.equal(labeled.subcategories, 7);
    // A4's figures, as the shared fixture has them: spending by child and the parent's own.
    const expected = JSON.parse(readFileSync(join(root, "shared/fixtures/subcategories-expected.json"), "utf8")).cases.A4.spending;
    assert.deepEqual(labeled.foodAndDrinksOctober, expected);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
