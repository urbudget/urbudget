import { defineConfig } from "vitest/config";
export default defineConfig({
  test: { environment: "jsdom", clearMocks: true, setupFiles: ["src/testSetup.ts"] },
});
