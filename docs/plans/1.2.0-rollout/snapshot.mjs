// Run only on an authorized, offline backup. All outputs are aggregates.
import { DatabaseSync } from "node:sqlite";
import { readFileSync } from "node:fs";

const usage = "Use --demo or --snapshot FILE YYYY-MM-DDTHH:mm:ss.sssZ";
const [mode, file, timestamp, ...extra] = process.argv.slice(2);
const demo = mode === "--demo" && file === undefined;
const asOf = demo ? "2026-12-28T12:00:00.000Z" : timestamp;
if (!demo && (mode !== "--snapshot" || !file || !timestamp || extra.length ||
    !Number.isFinite(Date.parse(timestamp)) || new Date(timestamp).toISOString() !== timestamp)) {
  console.error(usage);
  process.exit(1);
}

function share(n, d) {
  return d ? `${n} / ${d} (${(100 * n / d).toFixed(1)}%)` : "No data";
}

function summarize(db) {
  db.exec("PRAGMA query_only = ON");
  const sql = readFileSync(new URL("./readiness.sql", import.meta.url), "utf8");
  const m = db.prepare(sql).get({ $asOf: asOf });
  // Admin uses the first voluntary report per installation each Monday–Sunday UTC.
  const week = new Date(asOf);
  week.setUTCDate(week.getUTCDate() - (week.getUTCDay() + 6) % 7);
  const end = week.toISOString().slice(0, 10);
  week.setUTCDate(week.getUTCDate() - 7);
  const start = week.toISOString().slice(0, 10);
  const rows = db.prepare(`SELECT version, SUM(count) AS n FROM app_usage
    WHERE platform='windows' AND channel='store' AND kind='week'
      AND day >= ? AND day < ? GROUP BY version`).all(start, end);
  let total = 0, compatible = 0, current = 0;
  for (const { version, n } of rows) {
    total += n;
    if (version === "1.2.0") current += n;
    if (!/^\d{1,6}\.\d{1,6}\.\d{1,6}$/.test(version)) continue;
    const [major, minor, patch] = version.split(".").map(Number);
    if (major > 1 || (major === 1 && (minor > 1 || (minor === 1 && patch >= 1)))) compatible += n;
  }
  const output = [
    ["Windows Store reports at 1.1.1 or later", share(compatible, total)],
    ["Windows Store reports at exactly 1.2.0", share(current, total)],
    ["Private readers among recent registrations", share(m.recent_capable, m.recent_installations)],
    ["Multi-device accounts with all recent readers capable", share(m.recent_multi_capable, m.recent_multi)],
    ["Multi-device accounts with all registered readers capable", share(m.all_multi_capable, m.all_multi)],
    ["v2 accounts with at least one registration and all readers capable", share(m.v2_all_readers, m.v2_accounts)],
    ["v2 accounts with no active registration", m.v2_without_registrations],
    ["Accounts waiting on a reader", `${m.accounts_waiting} (${m.hidden_by_recent_window} hidden by the recent window)`],
    ["Unconfirmed devices", `${m.unconfirmed} (${m.dormant_unconfirmed} dormant)`],
    ["Registrations reporting exactly 1.2.0", share(m.reports_120, m.active_registrations)],
    ["Unknown versions", m.unknown_versions],
    ["Protocol 1 accounts with keys or files", `${m.legacy_accounts_with_key_or_snapshots} (${m.legacy_accounts_with_snapshots} with files)`],
    ["Budget heads missing identity", m.heads_without_identity],
    ["Active heads missing object reference", m.active_missing_ledger_reference],
    ["Active newer streams", m.promoted_active],
    ["Active shared budgets", m.shared_active],
    ["Outstanding conversion reservations", m.pending_grants],
    ["Unexpired invitations", m.unexpired_invitations],
    ["Accepted members awaiting keys", m.accepted_members_awaiting_keys],
    ["Active memberships", m.active_memberships],
    ["Staged uploads", `${m.staged} (${m.expired_staging} expired)`],
    ["Files held for recovery", m.recovery_holds],
  ];
  console.log(`## ${demo ? "Synthetic example" : "Offline snapshot"} · ${asOf}`);
  console.log(`\nStore week beginning ${start} UTC. Recent means the preceding 30 days.\n`);
  console.log("| Observation | Count or share |\n|---|---:|");
  for (const [label, value] of output) console.log(`| ${label} | ${value} |`);
  console.log("\nFeature eligibility, exposure, peer delivery and release approval require separate evidence.");
}

let db;
try {
  db = demo ? new DatabaseSync(":memory:") : new DatabaseSync(file, { readOnly: true });
  if (demo) (await import("./synthetic.mjs")).seed(db, asOf);
  summarize(db);
} catch {
  console.error("No report. Check the offline file, schema through 0038 and snapshot integrity.");
  process.exitCode = 1;
} finally {
  db?.close();
}
