// Records the engine's answers for the desktop's tests, so a test shows what the engine works out
// rather than a TypeScript copy of its rules. A fixture module (src/*.fixture.ts) exports
// `recordings`: for each name, a budget and the engine reads to ask of it. Each budget is read by
// crates/urbudget-core/examples/seed_apply.rs (`commands::read`, as the window's `query_budget`),
// and the answers are written beside it, `x.fixture.ts` into `x.recorded.json`, with the month they
// were recorded in (budgets made from this month, like the demo's, give this month's dates).
// Usage, from desktop/: node scripts/record-engine.mjs src/categoryActivity.fixture.ts   (needs cargo)
// A new fixture's x.recorded.json can start as `{}`: the module is read before its answers are.
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { build } from "esbuild";

const module = resolve(process.argv[2] ?? "");
const crates = resolve(import.meta.dirname, "../../crates/Cargo.toml");
const dir = mkdtempSync(join(tmpdir(), "urbudget-record-"));
try {
  const bundle = join(dir, "fixture.mjs");
  await build({ entryPoints: [module], bundle: true, platform: "node", format: "esm", outfile: bundle, logLevel: "error" });
  const { recordings } = await import(pathToFileURL(bundle).href);
  const answers = {};
  for (const [name, { budget, reads }] of Object.entries(recordings)) {
    writeFileSync(join(dir, "budget.json"), JSON.stringify(budget));
    writeFileSync(join(dir, "steps.json"), JSON.stringify(reads));
    const run = spawnSync(
      "cargo",
      ["run", "--quiet", "--manifest-path", crates, "-p", "urbudget-core", "--example", "seed_apply", "--", "--in", join(dir, "budget.json"), "--steps", join(dir, "steps.json")],
      { encoding: "utf8", maxBuffer: 1 << 26 },
    );
    // Each read prints `read <method>: <answer>`; a budget a test made up may fail validation after.
    const got = run.stderr.split("\n").filter((line) => line.startsWith("read ")).map((line) => JSON.parse(line.slice(line.indexOf(": ") + 2)));
    if (got.length !== reads.length) throw new Error(`${name}: ${run.stderr}`);
    answers[name] = got;
  }
  const out = module.replace(/(\.fixture)?\.tsx?$/, ".recorded.json");
  const now = new Date();
  const month = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`;
  writeFileSync(out, `${JSON.stringify({ month, answers }, null, 2)}\n`);
  console.log(`recorded ${Object.keys(answers).length} budgets into ${out}`);
} finally {
  rmSync(dir, { recursive: true, force: true });
}
