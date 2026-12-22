/**
 * The engine's `reimbursements` read (crates/urbudget-core/src/reimburse.rs `overview`) for the
 * budgets tests show a register of, recorded from the engine
 * (`node scripts/record-engine.mjs src/reimbursements.fixture.ts`).
 */
import searchRegister from "../../shared/fixtures/search-register.json";
import { demoBudget } from "./demo.fixture";
import recorded from "./reimbursements.recorded.json";
import type { ReimbursementMarks } from "./reimbursements";
import type { Budget } from "./types";

const marks = (budget: Budget) => ({ budget, reads: [{ method: "reimbursements", params: {} }] });
/** What the recorder asks the engine: the demo budget (no money back), and the shared register sample. */
export const recordings = { demo: marks(demoBudget()), searchRegister: marks(searchRegister.budget as unknown as Budget) };

/** The engine's money-back marks for a recorded budget. */
export const marksOf = (name: keyof typeof recordings) => recorded.answers[name][0] as ReimbursementMarks;
