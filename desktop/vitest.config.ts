import { defineConfig } from "vitest/config";
export default defineConfig({
  // The real engine some tests read (scripts/test-engine.mjs) is built once, before the workers start.
  test: { environment: "jsdom", clearMocks: true, setupFiles: ["src/testSetup.ts"], globalSetup: ["scripts/test-engine.mjs"] },
});
