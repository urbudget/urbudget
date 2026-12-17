import { afterEach, beforeEach } from "vitest";

// Pages keep what they showed for as long as the window is open (ui/page.tsx). Each test is a
// window of its own, so none finds the last one's figures. Imported only once a test is done, so
// what a test mocks (the native side, the bridge) is what the keep's own imports see.
afterEach(async () => {
  const { forgetPages } = await import("./ui/page");
  forgetPages();
});
// There's no engine in a test: editors get their payees' categories from its stand-in, answered at
// once (payeeChoice.fixture.ts). A test can stand in its own, such as one that answers late.
beforeEach(async () => {
  const [{ standInPayeeChoices }, { engineChoices }] = await Promise.all([import("./payeeChoice"), import("./payeeChoice.fixture")]);
  standInPayeeChoices(engineChoices);
});
// The register's matcher too (registerQuery.fixture.ts): Rust's rules over the test's budget,
// answered at once. A test can stand in one that answers later.
beforeEach(async () => {
  const [{ standInRegisterReads }, { registerStandIn }] = await Promise.all([import("./registerReads"), import("./registerQuery.fixture")]);
  standInRegisterReads(registerStandIn());
});
