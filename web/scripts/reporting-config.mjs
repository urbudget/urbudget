// Shared reporting settings for isolated tests and packaging. No network access.
import { readFileSync } from "node:fs";
import ts from "typescript";

const source = readFileSync(
  new URL("../wrangler.jsonc", import.meta.url),
  "utf8",
);
const site = ts.parseConfigFileTextToJson("wrangler.jsonc", source);
if (site.error || !site.config.d1_databases?.length)
  throw Error("Cannot verify existing database bindings");

export function reportingConfig({ summaries, erasures, mode = "closed" }) {
  const ids = [summaries, erasures];
  const reserved = new Set(
    site.config.d1_databases.map((d) => d.database_id.toLowerCase()),
  );
  if (
    !ids.every(
      (id) =>
        typeof id === "string" &&
        /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/.test(id) &&
        !reserved.has(id),
    ) ||
    summaries === erasures
  )
    throw Error("Supply two distinct reporting database IDs outside the site");
  if (!["closed", "collect", "open"].includes(mode))
    throw Error("Invalid reporting mode");
  const { APP_URL, ACCESS_AUD, ACCESS_TEAM_DOMAIN } = site.config.vars;
  if (APP_URL !== "https://urbudget.app" || !ACCESS_AUD || !ACCESS_TEAM_DOMAIN)
    throw Error("Missing Admin access configuration");
  return {
    name: "urbudget-reports",
    main: "src/reporting-worker.ts",
    compatibility_date: site.config.compatibility_date,
    workers_dev: false,
    preview_urls: false,
    observability: { enabled: false },
    routes: ["/api/v1/reports/v1/*", "/api/v1/admin/insights"].map((path) => ({
      pattern: "urbudget.app" + path,
      zone_name: "urbudget.app",
    })),
    triggers: { crons: ["37 * * * *"] },
    d1_databases: [
      {
        binding: "REPORT_DB",
        database_name: "urbudget-reports",
        database_id: summaries,
      },
      {
        binding: "REPORT_ERASURES",
        database_name: "urbudget-report-erasures",
        database_id: erasures,
      },
    ],
    ratelimits: [
      {
        name: "REPORT_LIMIT",
        namespace_id: "12101",
        simple: { limit: 120, period: 60 },
      },
      {
        name: "REPORT_DELETE_LIMIT",
        namespace_id: "12102",
        simple: { limit: 120, period: 60 },
      },
      {
        name: "REPORT_POLICY_LIMIT",
        namespace_id: "12103",
        simple: { limit: 240, period: 60 },
      },
    ],
    vars: {
      APP_URL,
      ACCESS_AUD,
      ACCESS_TEAM_DOMAIN,
      REPORT_COLLECT: mode === "closed" ? "0" : "1",
      REPORT_UPLOAD: mode === "open" ? "1" : "0",
    },
  };
}
