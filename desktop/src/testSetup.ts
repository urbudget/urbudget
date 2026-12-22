import { afterEach, beforeEach, vi } from "vitest";

// Pages keep what they showed for as long as the window is open (ui/page.tsx). Each test is a
// window of its own, so none finds the last one's figures. Imported only once a test is done, so
// what a test mocks (the native side, the bridge) is what the keep's own imports see.
afterEach(async () => {
  const { forgetPages } = await import("./ui/page");
  forgetPages();
});
// The bridge's engine reads go to the real engine (testEngine.ts) when a test mocks neither the
// bridge nor Tauri; a test that mocks the bridge gives its mock them with `withEngine`.
beforeEach(async () => {
  const tauri = await import("@tauri-apps/api/core");
  if (tauri !== (await vi.importActual("@tauri-apps/api/core"))) return;
  const [bridge, actual, { engineApi }] = await Promise.all([import("./bridge"), vi.importActual("./bridge"), import("./testEngine")]);
  if (bridge !== actual) return;
  for (const [name, read] of Object.entries(engineApi)) vi.spyOn(bridge.api, name as keyof typeof engineApi).mockImplementation(read as never);
});
// The fields a target editor opens on, the engine's (`targetFields`), answered at once.
beforeEach(async () => {
  const [{ standInTargetFields, paramsOf }, { engineReadNow }] = await Promise.all([import("./TargetFields"), import("./testEngine")]);
  standInTargetFields((b, request) => engineReadNow(b, "targetFields", paramsOf(request)));
});
// And the accounts as the engine reads them (`accountView`), answered at once.
beforeEach(async () => {
  const [{ standInAccountView }, { engineReadNow }] = await Promise.all([import("./accountView"), import("./testEngine")]);
  standInAccountView((b, purchase) => engineReadNow(b, "accountView", purchase ? { purchase } : {}));
});
// And the register's matches, the engine's (search::register), answered at once. A test can stand in
// reads that answer later (`registerStandIn({ later: true })`).
beforeEach(async () => {
  const [{ standInRegisterReads }, { registerStandIn }] = await Promise.all([import("./registerReads"), import("./testEngine")]);
  standInRegisterReads(registerStandIn());
});
