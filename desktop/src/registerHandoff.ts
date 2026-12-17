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
 * - **query** (`transactions.query`): a temporary register view, never restored or saved. When
 *   ids are given (an answer's contributions, `[]` for none) they win: text and chips only narrow
 *   within them, so an answer never widens into a filter query. Without ids, its members are what
 *   the text and chips match (See all). With no ids, text or chips it is an empty view, never the
 *   whole register.
 */
import { READY_TO_ASSIGN } from "./ui";
import { subcategoryIndex } from "./categories";
import type { RegisterFilter } from "./Register";
import type { QueryTerm } from "./registerReads";
import type { Budget } from "./types";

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
  // Ids win, an explicit [] included. Without ids, text or chips: none, never the whole register.
  const ids = args.transactionIds ?? (!text.trim() && !chips.length ? [] : undefined);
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

/**
 * Search's chips as the register's own filters: terms its search bar shows, and the days of a
 * date chip. Names come from the budget, so the chips read as the register's do.
 */
export function handoffFilters(chips: HandoffChip[], b: Budget): { terms: QueryTerm[]; from?: string; to?: string } {
  const terms: QueryTerm[] = [];
  let from: string | undefined;
  let to: string | undefined;
  const children = subcategoryIndex(b);
  for (const c of chips)
    switch (c.kind) {
      case "dateRange":
        [from, to] = [c.from, c.to];
        break;
      case "account":
        terms.push({ field: "account", id: c.accountId, value: b.accounts.find((a) => a.id === c.accountId)?.name ?? c.accountId });
        break;
      case "category": {
        const value = c.categoryId === READY_TO_ASSIGN ? "Unassigned" : (b.categories.find((x) => x.id === c.categoryId)?.name ?? c.categoryId);
        const child = c.subcategoryId ? children.get(c.subcategoryId) : undefined;
        terms.push({
          field: "category",
          id: c.categoryId,
          value,
          ...(c.plain ? { subcategory: { mode: "none" as const } } : c.subcategoryId ? { subcategory: { mode: "id" as const, id: c.subcategoryId }, detail: child?.name ?? c.subcategoryId } : {}),
        });
        break;
      }
      case "payeeIs":
        terms.push({ field: "payee", value: c.payee, exact: true });
        break;
      case "inflow":
      case "outflow":
      case "split":
      case "transfer":
        terms.push({ field: "kind", value: c.kind });
        break;
      case "needsCategory":
        terms.push({ field: "categorization", value: "needed" });
        break;
      case "unapproved":
        terms.push({ field: "approval", value: "needed" });
        break;
      case "flagged":
        terms.push({ field: "flag", value: "any" });
        break;
    }
  return { terms, from, to };
}
