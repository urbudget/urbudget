// No network access. Run in a private scratch directory with reports-ids.json
// containing only {summaries,erasures} from the two reporting databases.
import { build } from "esbuild";
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { reportingConfig } from "./reporting-config.mjs";

const web = fileURLToPath(new URL("../", import.meta.url));
const { summaries, erasures } = JSON.parse(
  readFileSync("reports-ids.json", "utf8"),
);
// The deployment decision must be explicit. No shell variables or stored
// flags can silently opt a new bundle into accepting uploads.
if (process.argv.length > 3) throw Error("Expected one reporting mode");
const mode = process.argv[2] ?? "closed";
const config = reportingConfig({ summaries, erasures, mode });
const { outputFiles, metafile } = await build({
  absWorkingDir: web,
  entryPoints: [config.main],
  bundle: true,
  write: false,
  metafile: true,
  format: "esm",
  platform: "browser",
  target: "es2022",
});
const allowed = new Set([
  "reporting/catalog.json",
  "src/reporting-worker.ts",
  "src/reporting.ts",
  "src/reporting-page.ts",
  "src/reporting-recovery.ts",
  "src/access.ts",
  "src/util.ts",
]);
for (const file of Object.keys(metafile.inputs)) {
  if (!allowed.has(file) && !file.startsWith("node_modules/hono/"))
    throw Error("Unexpected dependency in reporting bundle: " + file);
}
if (outputFiles.length !== 1) throw Error("Expected a standalone bundle");
writeFileSync("reports.mjs", outputFiles[0].contents, { mode: 0o600 });
writeFileSync(
  "reports.json",
  JSON.stringify(
    {
      ...config,
      main: "reports.mjs",
      no_bundle: true,
    },
    null,
    2,
  ),
  { mode: 0o600 },
);
console.log("Built standalone reporting Worker. Mode", mode);
