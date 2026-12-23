import { describe, it, expect, vi } from "vitest";
vi.mock("./bridge", () => ({desktop:false, api:{}}));
import { syncInvalidatesActive, syncCanReconcile } from "./cloud";
describe("sync invalidations", () => {
  it("catches a background update after an idle sync without invalidating another file", () => {
    const report = {openChanged:false,changedBudgets:[],activeRevision:"a:2:1"};
    expect(syncInvalidatesActive(report,"a","a:1:1","a")).toBe(true);
    expect(syncInvalidatesActive(report,"a","a:2:1","a")).toBe(false);
    expect(syncInvalidatesActive(report,"b","b:1:1","b")).toBe(false);
  });
  it("reconciles locked v2 catalogs, and asks for an account still on protocol 1 only where its key is", () => {
    const status = {email:"qa@example.test",sync:{protocol:2,unlocked:false,last:null}};
    expect(syncCanReconcile(status)).toBe(true);
    expect(syncCanReconcile({...status,email:null})).toBe(false);
    expect(syncCanReconcile({...status,sync:{...status.sync,protocol:1}})).toBe(false);
    expect(syncCanReconcile({...status,sync:{...status.sync,protocol:1,unlocked:true}})).toBe(true);
  });
  it("does not apply another identity's legacy openChanged when targeted changes exist", () => {
    expect(syncInvalidatesActive({openChanged:true,changedBudgets:[{id:"former",revision:"next"}]},"current","current-revision","current")).toBe(false);
  });
  it("reloads only a newer active revision and still handles deletion to empty", () => {
    const report = {openChanged:false,changedBudgets:[{id:"current",revision:"next"}]};
    expect(syncInvalidatesActive(report,"current","old","current")).toBe(true);
    expect(syncInvalidatesActive(report,"current","next","current")).toBe(false);
    expect(syncInvalidatesActive({openChanged:false,changedBudgets:[]},"current","next",null)).toBe(true);
  });
  it("falls back to openChanged only when the targeted field is absent", () => {
    expect(syncInvalidatesActive({openChanged:true},"current","old")).toBe(true);
    expect(syncInvalidatesActive({openChanged:true,changedBudgets:[]},"current","old")).toBe(false);
  });
});

it("refreshes access without a financial change",()=>{
  const report={openChanged:false,changedBudgets:[],accessChanges:[{id:"current",accessRevision:"5",canRead:true,canWrite:false,canManage:false}]};
  expect(syncInvalidatesActive(report,"current","same")).toBe(true);
  expect(syncInvalidatesActive(report,"other","same")).toBe(false);
});
