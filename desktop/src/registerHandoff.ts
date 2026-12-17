/**
 * Search's handoff to Transactions on the desktop (Request 57): the one entry point global search
 * calls to open the register on a result. It takes the engine contract's `transactions.focus` and
 * `transactions.query` destinations (docs/plans/2026-12-17-search-review/contract.md, section 4)
 * and turns them into the register's own `RegisterFilter`. Search never edits the register's
 * files; the register owns what the filter does (docs/plans/2026-12-17-search-review/register-contract.md).
 *
 * - **focus** (`transactions.focus`): inspection only. The register scrolls to the receipt,
 *   highlights it for a moment and expands its lines (`lineKeys`), on the account's side when
 *   `accountId` is given. It never selects the row, starts bulk selection or opens an editor.
 * - **query** (`transactions.query`): a temporary register view, never restored or saved. Its
 *   members are the ids given (an answer's contributions), or else what the text and chips match.
 *   With no ids, text or chips, it is an empty view, never the whole register.
 */
import type { RegisterFilter } from "./Register";

/** Search's filter chips (contract `FilterChip`), as the engine sends them. */
export type HandoffChip =
  | { kind: "dateRange"; from: string; to: string }
  | { kind: "account"; accountId: string }
  | { kind: "category"; categoryId: string; subcategoryId?: string; plain?: boolean }
  | { kind: "payeeIs"; payee: string }
  | { kind: "inflow" | "outflow" | "split" | "transfer" | "needsCategory" | "unapproved" | "flagged" };

/** The contract's `DestinationArgs` fields these destinations read; others are ignored. */
export type HandoffArgs = {
  accountId?: string;
  transactionId?: string;
  /** `{transaction id}:{ordinal}`, valid within `revision`. */
  lineKeys?: string[];
  transactionIds?: string[];
  text?: string;
  filters?: HandoffChip[];
  /** The budget token the ids were read at. */
  revision?: string;
};

export type RegisterHandoff =
  | { kind: "focus"; args: HandoffArgs & { transactionId: string } }
  | { kind: "query"; args: HandoffArgs };

/** Where the register opens: an account ("all" for every account) and what it shows. */
export type RegisterOpen = { accountId: string; filter: RegisterFilter };

/** The register page and filter a handoff opens. Pure: the caller navigates. */
export function registerHandoff(handoff: RegisterHandoff): RegisterOpen {
  const { args } = handoff;
  const accountId = args.accountId || "all";
  if (handoff.kind === "focus")
    return {
      accountId,
      filter: { inspect: { id: handoff.args.transactionId, lines: args.lineKeys ?? [], revision: args.revision } },
    };
  const text = args.text ?? "";
  const chips = args.filters ?? [];
  // The engine leaves an empty list out: without text or chips, no ids means none, never "all".
  const ids = args.transactionIds?.length ? args.transactionIds : !text.trim() && !chips.length ? [] : undefined;
  return {
    accountId,
    filter: { transient: { text, chips, ids, lines: args.lineKeys ?? [], revision: args.revision } },
  };
}

/**
 * Opens the register on a search result. `open` is the app's navigation to a register with a
 * filter (App.tsx: set the account, the register filter and the Transactions page).
 */
export function openRegisterHandoff(handoff: RegisterHandoff, open: (accountId: string, filter: RegisterFilter) => void) {
  const { accountId, filter } = registerHandoff(handoff);
  open(accountId, filter);
}
