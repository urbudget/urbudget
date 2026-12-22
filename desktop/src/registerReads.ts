/**
 * The register's matcher (Search UrBudget, Request 57): Rust's `search::register` behind the
 * Tauri commands `register_prepare`, `register_query` and `register_release`
 * (docs/plans/2026-12-17-search-review/register-contract.md, section 3). The register prepares an
 * index once per budget revision, through the bridge's queue so it reads the draft the window
 * shows, and asks it on each keystroke outside the queue, so typing never waits for a save.
 */
import type { SubcategorySelector } from "./categories";
import type { Budget, Status } from "./types";

/** A chip as the shared query keeps it (search::query::Term). Amounts are hundredths. */
export type QueryTerm =
  | { field: "text" | "memo"; value: string }
  /** `exact`: the stored spelling (Payee is); otherwise its folded text contains `value`. */
  | { field: "payee"; value: string; exact?: boolean }
  | { field: "category"; value: string; id?: string; subcategory?: SubcategorySelector; detail?: string }
  | { field: "account"; value: string; id?: string }
  /** `>` and `<` exclude the bound; `=`, `>=` and `<=` include it. `scope` split reads one line. */
  | { field: "amount"; op: "=" | ">" | "<" | ">=" | "<="; value: number; scope?: "receipt" | "split" }
  | { field: "flag"; value: string }
  | { field: "status"; value: Status | "unreconciled" }
  | { field: "approval"; value: "needed" }
  | { field: "categorization"; value: "needed" }
  | { field: "kind"; value: "split" | "transfer" | "inflow" | "outflow"; scope?: "receipt" | "split" };
export type QueryDates = { preset: string; from?: string; to?: string };
/** search::query::Query, the wire form a schema 2 saved view keeps too. */
export type RegisterQuery = { text: string; terms: QueryTerm[]; dates?: QueryDates };

export type RegisterPrepared = { handle: string; revision: string; count: number; ids: string[]; schedules: string[] };
export type RegisterMatches = {
  handle: string;
  count: number;
  /** Matched legs on sides where split legs reach the account: the desktop's own rows for them. */
  receivingRows: number;
  /** Base64 bitset, least significant bit first: bit i is `ids[i]` of the prepare. */
  members: string;
  /** Receipts that matched on some of their lines only: place in `ids` to the lines' ordinals. */
  lines: Record<string, number[]>;
  scheduleCount: number;
  scheduleMembers: string;
  scheduleLines: Record<string, number[]>;
};
export type RegisterReads = {
  prepare(budget: Budget, signal?: AbortSignal): Promise<RegisterPrepared>;
  query(handle: string, query: RegisterQuery, account: string, today: string): Promise<RegisterMatches>;
  release(handle: string): void;
  /** Answers at once: tests only (testEngine.ts `registerStandIn`), never through the bridge. */
  now?: {
    prepare(budget: Budget): RegisterPrepared;
    query(handle: string, query: RegisterQuery, account: string, today: string): RegisterMatches;
  };
};

/** The reads as tests have them (testSetup.ts); null for the engine through the bridge. */
let standIn: RegisterReads | null = null;
export function standInRegisterReads(reads: RegisterReads | null) {
  standIn = reads;
}
/** The engine's reads through the bridge (passed in, so a test's stand-in needs no bridge). */
type Bridge = Pick<typeof import("./bridge").api, "registerPrepare" | "registerQuery" | "registerRelease">;
export const registerReads = (api: Bridge): RegisterReads =>
  standIn ?? {
    prepare: (budget, signal) => api.registerPrepare(budget, signal),
    query: (handle, query, account, today) => api.registerQuery(handle, query, account, today),
    release: (handle) => void api.registerRelease(handle).catch(() => {}),
  };

/** The places a bitset holds, in order. */
export function members(base64: string): number[] {
  const bytes = atob(base64);
  const out: number[] = [];
  for (let i = 0; i < bytes.length; i++) {
    let byte = bytes.charCodeAt(i);
    while (byte) {
      const bit = 31 - Math.clz32(byte & -byte);
      out.push(i * 8 + bit);
      byte &= byte - 1;
    }
  }
  return out;
}
