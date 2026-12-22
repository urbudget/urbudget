// Stable entry point for the original audit commands. The regression suite now runs in CI.
process.argv.push("--structural");
await import("../../../../web/scripts/sync-v2-checks.mjs");
