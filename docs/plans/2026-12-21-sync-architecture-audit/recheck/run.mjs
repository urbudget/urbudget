// Use the existing local-only fleet and select this review's cases for this process.
import { registerHooks } from "node:module";
const scripts = new URL("../../../../web/scripts/", import.meta.url);
const suite = new URL("sync-v2-structural.mjs", scripts).href;
registerHooks({
  resolve(name, ctx, next) {
    const result = next(name, ctx);
    if (result.url === suite)
      return {
        url: new URL("cases.mjs", import.meta.url).href,
        shortCircuit: true,
      };
    return result;
  },
});
process.argv.push("--structural");
await import(new URL("sync-v2-checks.mjs", scripts));
