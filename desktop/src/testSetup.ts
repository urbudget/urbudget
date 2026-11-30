import { afterEach } from "vitest";

// Pages keep what they showed for as long as the window is open (ui/page.tsx). Each test is a
// window of its own, so none finds the last one's figures. Imported only once a test is done, so
// what a test mocks (the native side, the bridge) is what the keep's own imports see.
afterEach(async () => {
  const { forgetPages } = await import("./ui/page");
  forgetPages();
});
