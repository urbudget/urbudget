// Keep the review's original reproduction command usable.
if (process.argv.includes("--v1")) throw Error("Protocol 1 is migration-only. Use the X02 migration test.");
process.argv.push("--atomic");
await import("../../../web/scripts/sync-v2-checks.mjs");
