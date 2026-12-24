import { it, expect } from "vitest";
import { budgetAccess, groupedBudgets } from "./budgetAccess";
import type { BudgetListing } from "./bridge";
import { purchaseDraft } from "./editorCheckpoint";

const personal: BudgetListing = {id:"mine", current:false, name:"Family", path:"mine", currency:"USD", missing:false, lastOpened:null, group:"mine"};
const invited = (role:"editor"|"viewer"): BudgetListing => ({ ...personal, current:true, id:"guest", path:"guest", group:"guest",
  access:{role, accessRevision:role === "editor" ? "2" : "1", canRead:true, canManage:false, canWrite:role==="editor"} });
it("uses the current local ID even when names and financial versions match", () => {
  const library = {activeId:"guest", version:"same", entries:[invited("viewer"),personal]};
  expect(budgetAccess(library,"guest")).toMatchObject({canManage:false,readOnly:true});
  library.entries[0]=invited("editor");
  expect(budgetAccess(library,"guest")).toMatchObject({canManage:false,readOnly:false,access:{role:"editor"}});
  library.activeId="mine";
  expect(budgetAccess(library,"guest").readOnly).toBe(true);
  expect(budgetAccess(library,"mine")).toMatchObject({canManage:true,readOnly:false});
  expect(groupedBudgets(library.entries).map(b=>b.id)).toEqual(["mine","guest"]);
});
it("preserves an unfinished amount and never interprets it as zero", () => {
  const input = {purchaseId:"new", date:"2026-12-24", account:"a", amountExpression:"8+", direction:"out" as const, category:"", child:"",
    unassigned:false, status:"uncleared", payee:"Coffee", memo:"", flag:"", repeat:"never"};
  expect(purchaseDraft(input,()=>{throw Error()})).toMatchObject({cents:null, amountExpression:"8+"});
  expect(purchaseDraft({...input,amountExpression:"0.08"},()=>8)).toMatchObject({cents:8,purchaseId:"new",draftVersion:1});
});
