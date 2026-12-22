// The review scenarios now run from the maintained local Worker suite.
process.argv.push("--structural","--decisions");
await import("../../../../web/scripts/sync-v2-checks.mjs");
