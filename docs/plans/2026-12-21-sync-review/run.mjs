// Keep the review's original command working against the production QA harness.
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";
const path = fileURLToPath(new URL("../../../web/scripts/sync-v2-checks.mjs", import.meta.url));
const child = spawnSync(process.execPath, [path, "--ordered", ...process.argv.slice(2)], {
  stdio: "inherit",
  env: { ...process.env, SYNC_V2_CHECKS_PORT: process.env.SYNC_V2_CHECKS_PORT ?? "19482" },
});
if (child.error) throw child.error;
process.exitCode = child.status ?? 1;
