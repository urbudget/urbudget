import { SuggestedNotice } from "./BankCategories";
import { supportsDeposits } from "./budgetFeatures";
import {
  cloneElement,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
} from "react";
import { ArrowDown, ArrowLeftRight, ArrowUp, CalendarClock, CheckCheck, ChevronDown, ChevronRight, CircleCheck, Copy, CornerDownLeft, CreditCard, HandCoins, Info, Landmark, Pause, Pencil, Play, SkipForward, Trash2 } from "lucide-react";
import { transferView, type TransferView } from "./transfers";
import { api } from "./bridge";
import { enterDueStep, schedulesStep, step, transactionStep, workflow, type Step } from "./steps";
import type { Transform } from "./useBudget";
import { errorText, exactMoney, formatDate, money, tone } from "./format";
import { Menu, SLOW_MS, SlowSpinner, Tabs, startEdge, useExit, useFlip, usePinned, useToast, type MenuItem } from "./ui";
import { useLasted } from "./useSteady";
import { useLearnPayee } from "./useLearnPayee";
import { useCategoryCreator } from "./NewCategory";
import { textWidth, useColumns } from "./ui/columns";
import { useAmountsHidden } from "./ui/privacy";
import { useRegisterMatch } from "./useRegisterMatch";
import type { RegisterQuery } from "./registerReads";
import { byAdded } from "./order";
import { getPref, usePref } from "./prefs";
import { frequencies, useLoanActions } from "./Planning";
import { isLoanEstimate, plannedLoanPaid } from "./loanQuote";
import { isSavingsAccount, onBudget as inBudget } from "./accounts";
import { DepositAccount } from "./TermDeposits";
import { LoanHeader } from "./LoanHeader";
import { HoldingsHeader, holdingsOf } from "./Investments";
import { accountIn, useAccountView } from "./accountView";
import { lineCategoryName, subcategoryIndex, subcategoryName, type SubcategorySelector } from "./categories";
import { useReportTransactionIds, type LineQuery } from "./reports/TransactionsDialog";
import { BulkBar, RegisterToolbar, anyFilter, emptyFilters, type Filters } from "./RegisterToolbar";
import { SavedViewsButton, useToday } from "./SavedViewsButton";
import { relativePreset, type ViewScope, type ViewState } from "./savedViews";
import { handoffFilters, type HandoffChip } from "./registerHandoff";
import { rangeFor } from "./ui/DatePickers";
import {
  ClearedMark,
  FlagIcon,
  FlagTag,
  TransactionEditor,
  flagName,
  flagsOf,
  inlineEditable,
  type EditorField,
} from "./TransactionRow";
import { FlagNamesDialog } from "./FlagNames";
import { ScheduleDialog, type ScheduleStart } from "./forms";
import { RepeatingPayments, useRepeatingReady } from "./Repeating";
import { SchedulesModal, useScheduledFigures } from "./SchedulesModal";
import { withoutHint } from "./payeeChoice";
import { NEEDS_CATEGORY, uncategorizedTest } from "./uncategorized";
import { lineBudgetAmount } from "./accounting";
import { ReimburseForm } from "./Reimburse";
import { paysBack, reimbursable, reimbursedOf, useReimbursementMarks } from "./reimbursements";
import { keyLabel } from "./platform";
import {
  scheduledAhead,
  today,
  type Account,
  type Budget,
  type Schedule,
  type Split,
  type Status,
  type Summary,
  type Transaction,
} from "./types";
import { formatCount, msg, t, tn, useLanguage } from "./i18n";
import "./register.css";

/** A report scope whose transactions aren't in yet shows none. */
const NO_REPORT_IDS: ReadonlySet<string> = new Set();

/** What the register opens on when another page sends you there (dates are ISO days). */
export type RegisterFilter = {
  reportQuery?: LineQuery;
  accountIds?: string[];
  category?: string;
  /** With `category`: only its lines with this detail (the budget's Activity by subcategory). */
  subcategory?: SubcategorySelector;
  payee?: string;
  from?: string;
  to?: string;
  /** A transaction to select and scroll to: a transfer opened from its other account. */
  focus?: string;
  /** Transactions to select, the first of them in the register's order scrolled to: the ones an assistant's card names. */
  select?: string[];
  /** Only spending that needs a category (the budget page's month row): dated later or scheduled too. */
  uncategorized?: boolean;
  /**
   * Exactly what a Needs-a-category count counts on this local day (needsCategory.ts): the chip,
   * dated through the day, entered only.
   */
  needsCategoryOn?: string;
  /** A saved view opened from another account's register (savedViews.ts). */
  view?: { id: string; state: ViewState };
  /**
   * Search's Transaction row (registerHandoff.ts): scroll to it, highlight it for a moment and
   * expand these lines (`{id}:{ordinal}`). Never selects it or opens an editor.
   */
  inspect?: { id: string; lines: string[]; revision?: string };
  /**
   * Search's temporary view (registerHandoff.ts), never restored or saved. With `ids` (`[]`: an
   * empty view), those of them `text` and `chips` match; without, what `text` and `chips` match.
   */
  transient?: {
    text: string;
    chips: HandoffChip[];
    ids?: string[];
    lines: string[];
    revision?: string;
    /** Entered transactions only, no scheduled ones: a count's list (search's dated Unapproved and Flagged). */
    entered?: boolean;
  };
};
type Edit = (fn: (b: Budget) => void) => void;
const ROW = 34;
/** Height of the sticky column header. */
const HEAD = 36;
/**
 * The edit row's height: 4px of padding, a 40px line for its fields plus one per split line, a
 * 48px footer, and the row's 1px border (see .reg-editor in register.css).
 */
const editHeight = (lines: number) => 4 + 40 * (1 + lines) + 48 + 1;
const OVERSCAN = 12;

type Entry = {
  key: string;
  t: Transaction;
  amount: number;
  status: Status;
  reverse: boolean;
  part?: number;
  balance: number;
};

export function registerEntries(b: Budget, account: string) {
  const rows: Entry[] = [];
  for (const t of b.transactions) {
    if (account === "all" || account === t.accountId)
      rows.push({
        balance: 0,
        key: t.id,
        t,
        amount: t.amount,
        status: t.status,
        reverse: false,
      });
    else if (t.transferAccountId === account)
      rows.push({
        balance: 0,
        key: t.id,
        t,
        amount: -t.amount,
        status: t.transferStatus ?? "uncleared",
        reverse: true,
      });
    else
      t.splits.forEach((s, i) => {
        if (s.transferAccountId === account)
          rows.push({
            balance: 0,
            key: `${t.id}:part:${i}`,
            t,
            amount: -s.amount,
            status: s.transferStatus ?? "uncleared",
            reverse: true,
            part: i,
          });
      });
  }
  // Oldest first, in the order they were added. Ties and split parts keep their original order.
  rows.sort((a, b) => byAdded(a.t, b.t));
  let balance = b.accounts.find((a) => a.id === account)?.openingBalance ?? 0;
  for (const row of rows) {
    balance += row.amount;
    row.balance = balance;
  }
  return rows.reverse();
}

/**
 * Saves a transaction. Scheduled transactions are one system with the rest: the engine makes one
 * dated ahead a scheduled transaction, entered on its date (schedules.rs `schedule_future`), so an
 * existing one moved ahead leaves the register until then. With `repeat` it's also a schedule
 * from its date, in the same edit, as the phones save one: when that date has come, this occurrence
 * is entered and the schedule moves on past it.
 */
export function saveTransaction(t: Transaction, repeat?: string, original?: Transaction): Step[] {
  if (!repeat) return [transactionStep(t, original)];
  // The save-time hint (`keepCategory`) is for this save only, never a schedule's template.
  const schedule: Schedule = { id: t.id, transaction: withoutHint({ ...t }), nextDate: t.date, anchorDate: t.date, frequency: repeat, paused: false };
  const saved = workflow({ type: "saveSchedule", schedule });
  if (scheduledAhead(t)) return [saved];
  return [saved, transactionStep(t), schedulesStep(t.date, schedule.id, true)];
}
/**
 * Saves a schedule (ScheduleDialog). One that's due, dated today or earlier, is entered at
 * once, on its own dates; a one-time one is then done.
 */
export function saveSchedule(s: Schedule): Step[] {
  const saved = workflow({ type: "saveSchedule", schedule: s });
  if (s.paused || !s.nextDate || s.nextDate > today()) return [saved];
  return [saved, enterDueStep(s.id)];
}
/** A scheduled transaction's toast: when it's entered, and how often (`repeat`). */
const scheduledFor = (date: string, repeat?: string) => {
  const often = repeat && t(frequencies[repeat] ?? repeat).toLowerCase();
  return often
    ? t("Scheduled {often} from {date}.", { often, date: formatDate(date) })
    : getPref("enterDue")
      ? t("Scheduled for {date}. It's entered on that day.", { date: formatDate(date) })
      : t("Scheduled for {date}.", { date: formatDate(date) });
};
/** What saving `tx` scheduled, for its toast; empty when it was simply saved. */
export function scheduledMessage(tx: Transaction, repeat?: string) {
  if (scheduledAhead(tx)) return scheduledFor(tx.date, repeat);
  return repeat ? t("Saved. It repeats {often}.", { often: t(frequencies[repeat] ?? repeat).toLowerCase() }) : "";
}

type SortKey = "date" | "payee" | "account" | "category" | "flag" | "memo" | "outflow" | "inflow";
type ColumnKey = "select" | "date" | "payee" | "account" | "category" | "flag" | "memo" | "outflow" | "inflow" | "balance" | "cleared";
/**
 * The register's columns size themselves three ways (see `track` in Register):
 * - Icon columns (Flag, Cleared) hold an icon, and show names once dragged wider (.icon-col in
 *   register.css).
 * - Date and the amounts are as wide as the widest thing they show (`fitted`).
 * - Text columns share whatever is left, in these proportions, down to a minimum; one dragged to
 *   a width keeps it while there's room. Memo always takes a share.
 */
const ICON_WIDTHS = { select: 36, flag: 40, cleared: 56 };
const TEXT_COLUMNS: Partial<Record<ColumnKey, { min: number; share: number }>> = {
  payee: { min: 120, share: 1.2 },
  account: { min: 90, share: 0.8 },
  category: { min: 120, share: 1.3 },
  memo: { min: 100, share: 1 },
};
type Fitted = "date" | "outflow" | "inflow" | "balance";
/** Room for a heading's sort arrow. */
const SORT_ARROW = 15;
/** A text cell's padding on each side: less when the window is tight. */
const pad = (compact: boolean) => (compact ? 6 : 10);
/** A heading's width: 11px capitals, spaced 0.04em (.reg-head). */
const headingWidth = (label: string) => textWidth(label.toUpperCase(), 11, 600) + label.length * 0.44;
const columnsFor = (all: boolean): ColumnKey[] =>
  all
    ? ["select", "flag", "date", "payee", "account", "category", "memo", "outflow", "inflow", "cleared"]
    : ["select", "flag", "date", "payee", "category", "memo", "outflow", "inflow", "balance", "cleared"];
type Sort = { key: SortKey; desc: boolean };
const collator = new Intl.Collator(undefined, { sensitivity: "base", numeric: true });
const amountKeys: SortKey[] = ["date", "outflow", "inflow"];

/** What a transfer between budget accounts has in place of a category. */
const TRANSFER_CATEGORY = msg("No Category (Transfer)");
/** A cleared mark's state, as its button names it. */
const STATUS_NAMES: Record<Status, string> = {
  uncleared: msg("Uncleared"),
  cleared: msg("Cleared"),
  reconciled: msg("Reconciled"),
};
/**
 * A transfer's payee cell: "To: Savings" or "From: Checking", after a button that opens the
 * transfer in the other account's register.
 */
function TransferPayee({ view, onOpen }: { view: TransferView; onOpen?: () => void }) {
  const Icon = view.card ? CreditCard : ArrowLeftRight;
  return (
    <>
      <button
        type="button"
        className="transfer-link"
        aria-label={t("Show in {account}", { account: view.peer })}
        title={onOpen ? t("Show in {account}", { account: view.peer }) : undefined}
        disabled={!onOpen}
        onClick={(e) => {
          e.stopPropagation();
          onOpen?.();
        }}
        onDoubleClick={(e) => e.stopPropagation()}
      >
        <Icon size={13} aria-hidden />
      </button>
      <span>{view.label}</span>
    </>
  );
}
/**
 * A line with no category, by what it does: money into or out of Unassigned, seen from the
 * budget side (`budgetAmount`), or nothing at all off budget (null).
 */
const noCategory = (budgetAmount: number | null) =>
  budgetAmount === null ? t("No Category (Tracking)") : budgetAmount < 0 ? t("From Unassigned") : t("To Unassigned");

/** Spending with no category yet, as YNAB marks it: a filled label in the attention colour. */
const NeedsCategory = () => (
  <span className="needs-pill">
    <Info size={13} aria-hidden />
    {t(NEEDS_CATEGORY)}
  </span>
);
/** A line's category as the register shows it: "Food & Drinks › Coffee" with a subcategory. */
type LineName = (tx: Transaction, s: Split) => string | undefined;
const categoryLabel = (tx: Transaction, nameOf: LineName, none: string) =>
  tx.transferAccountId && !tx.splits.length
    ? t("Transfer")
    : tx.splits.length > 1
      ? t("Split ({count})", { count: tx.splits.length })
      : tx.splits[0]?.transferAccountId
        ? t("Transfer")
        : ((tx.splits[0] && nameOf(tx, tx.splits[0])) ?? none);
/** The editor field for a clicked cell. */
const fieldOf = (target: HTMLElement) =>
  (target.closest("[data-field]")?.getAttribute("data-field") as EditorField | null) ?? undefined;
const filterRange = (filters: Filters) => {
  const r = filters.range;
  // Month-granularity bounds never reach the register, but accept them anyway.
  return { from: r.from.length === 7 ? `${r.from}-01` : r.from, to: r.to.length === 7 ? `${r.to}-31` : r.to };
};
/** A child's name as lists show it (archived ones too), or its id when it's gone. */
const childName = (b: Budget, id: string) => {
  const index = subcategoryIndex(b);
  const child = index.get(id);
  return child ? subcategoryName(index, child) : id;
};
const fromInitial = (initial: RegisterFilter | undefined, b: Budget): Filters => initial?.view ? {
  ...emptyFilters(), text: initial.view.state.text, terms: initial.view.state.terms, range: initial.view.state.range,
} : initial?.transient ? fromSearch(initial.transient, b) : ({
  ...emptyFilters(),
  reportQuery: initial?.reportQuery,
  terms: [
    ...(initial?.accountIds ?? []).map((id) => ({ field: "account" as const, id: id || "__no_account", value: b.accounts.find((a) => a.id === id)?.name ?? t("No accounts") })),
    ...(initial?.category
      ? [
          {
            field: "category" as const,
            id: initial.category,
            value: b.categories.find((c) => c.id === initial.category)?.name ?? "Unassigned",
            // A child chosen in the budget's Activity: the chip names it, as search's does.
            ...(initial.subcategory
              ? { subcategory: initial.subcategory, ...(initial.subcategory.mode === "id" ? { detail: childName(b, initial.subcategory.id) } : {}) }
              : {}),
          },
        ]
      : []),
    ...(initial?.payee ? [{ field: "payee" as const, value: initial.payee }] : []),
    ...(initial?.uncategorized || initial?.needsCategoryOn ? [{ field: "categorization" as const, value: "needed" as const }] : []),
  ],
  range:
    initial?.needsCategoryOn
      ? { preset: "custom", from: "", to: initial.needsCategoryOn }
      : initial?.from || initial?.to
        ? { preset: "custom", from: initial.from ?? "", to: initial.to ?? "" }
        : emptyFilters().range,
  ...(initial?.needsCategoryOn ? { entered: true } : {}),
});

/** Search's temporary view (registerHandoff.ts) as the register's own text, chips and days. */
const fromSearch = (view: NonNullable<RegisterFilter["transient"]>, b: Budget): Filters => {
  const { terms, from, to } = handoffFilters(view.chips, b);
  return {
    ...emptyFilters(),
    text: view.text,
    terms,
    range: from || to ? { preset: "custom", from: from ?? "", to: to ?? "" } : emptyFilters().range,
    ...(view.entered ? { entered: true } : {}),
  };
};
/** Line keys (`{id}:{ordinal}`) by transaction. */
const linesById = (keys: string[]) => {
  const out = new Map<string, number[]>();
  for (const key of keys) {
    const at = key.lastIndexOf(":");
    const ordinal = Number(key.slice(at + 1));
    if (at > 0 && Number.isInteger(ordinal)) out.set(key.slice(0, at), [...(out.get(key.slice(0, at)) ?? []), ordinal]);
  }
  return out;
};
/** Each row's place in a prepared index's ids, kept per rows and index: clearing the search and
 * typing again finds them here instead of looking every row up by id again. */
const rowPlaces = new WeakMap<readonly { t: Transaction }[], { of: Map<string, number>; at: Int32Array }>();
const placesOf = (rows: readonly { t: Transaction }[], of: Map<string, number>) => {
  const kept = rowPlaces.get(rows);
  if (kept?.of === of) return kept.at;
  const at = Int32Array.from(rows, (r) => of.get(r.t.id) ?? -1);
  rowPlaces.set(rows, { of, at });
  return at;
};

export function TransactionsPage({
  budget,
  accountId,
  account,
  summary,
  netWorth,
  onEditAccount,
  onReconcile,
  onImport,
  onPayCard,
  onSync,
  ...register
}: {
  budget: Budget;
  accountId: string;
  account?: Account;
  summary?: Summary["accounts"][number];
  netWorth: number;
  edit: Edit;
  transform: Transform;
  initialFilter?: RegisterFilter;
  available?: Map<string, number>;
  undo?: () => void;
  onEditAccount: (a: Account) => void;
  onReconcile: (a: Account) => void;
  onImport: (a: Account) => void;
  /** Pays a credit card from a budget account (CardPayment.tsx). */
  onPayCard?: (a: Account) => void;
  /** Opens the other account's register on a transfer. */
  onOpenTransfer?: (accountId: string, transactionId: string) => void;
  /** Syncs an account linked to its bank. */
  onSync: (a: Account) => void;
  onEdit: (t: Transaction) => void;
  onAddDialog: (draft?: Transaction, repeat?: string) => void;
  onEditorChange?: (open: boolean) => void;
  /** Opens the assistant with these transactions attached. */
  onAsk?: (ids: string[]) => void;
  onNeedsCategory?: () => void;
  views?: ViewScope | null;
  onOpenView?: (accountId: string, filter: RegisterFilter) => void;
}) {
  const balance = summary?.balance ?? netWorth;
  // A card with a limit: what's left to spend, from its working balance (the engine's `creditLeft`).
  const left = summary?.creditLeft ?? undefined;
  // A card the Make payment shortcut pays: open, in the budget and with its payment category (the engine's).
  const payable = !!accountIn(useAccountView(budget), account?.id)?.cardDestination;
  // An account a broker fills opens on what it holds, in a view of its own that scrolls; its
  // transactions are a tab away. Coming here for particular transactions opens on them.
  const deposits = account?.accountType === "termDeposit";
  const savings = supportsDeposits(budget) && !!account && isSavingsAccount(account);
  const held = savings || deposits || (!!account && !!holdingsOf(budget, account.id));
  const [view, setView] = useState<"holdings" | "transactions">(savings || register.initialFilter ? "transactions" : "holdings");
  // Before the frame is drawn, so another account never shows a frame of the last one's view.
  useLayoutEffect(() => setView(savings || register.initialFilter ? "transactions" : "holdings"), [accountId, register.initialFilter, savings]);
  const views = held && (
    <Tabs<"holdings" | "transactions">
      label={t("View")}
      value={view}
      onChange={setView}
      tabs={[
        { id: "holdings", label: savings ? t("Savings") : deposits ? t("Term deposits") : t("Holdings") },
        { id: "transactions", label: t("Transactions") },
      ]}
      className="account-views"
    />
  );
  // The balances share the widest one's width, so one gaining a digit doesn't push the rest along.
  const statWidth = {
    "--stat-width": `${Math.max(...[balance, summary?.cleared ?? 0, summary?.uncleared ?? 0, left ?? 0].map((n) => textWidth(money(n), 16, 600, true)))}px`,
  } as CSSProperties;
  const balances = (
            <div className="register-summary" style={statWidth}>
              <div className="stat">
                <span>{account ? t("Working balance") : t("Net Worth")}</span>
                <strong className={tone(balance)}>
                  {money(balance)}
                </strong>
              </div>
              {summary && (
                <>
                  <div className="stat">
                    <span>{t("Cleared")}</span>
                    <strong>{money(summary.cleared)}</strong>
                  </div>
                  <div className="stat">
                    <span>{t("Uncleared")}</span>
                    <strong>{money(summary.uncleared)}</strong>
                  </div>
                </>
              )}
              {left !== undefined && (
                <div className="stat">
                  <span>{t("Credit left")}</span>
                  <strong className={left < 0 ? "negative" : undefined}>{money(left)}</strong>
                </div>
              )}
              <div className="spacer" />
              {account && (
                <>
                  {payable && onPayCard && (
                    <button className="primary" onClick={() => onPayCard(account)}>
                      <CreditCard size={15} /> {t("Make payment")}
                    </button>
                  )}
                  <button className="secondary" onClick={() => onReconcile(account)}>
                    <CheckCheck size={15} /> {t("Reconcile")}
                  </button>
                  <button
                    className="icon-button bordered"
                    title={t("Edit account")}
                    aria-label={t("Edit account")}
                    onClick={() => onEditAccount(account)}
                  >
                    <Pencil size={15} />
                  </button>
                </>
              )}
            </div>
  );
  if (held && account && view === "holdings")
    return (
      <div className="register-page">
        {/* Not in the register's pinned header, which stays put: this scrolls as one page. */}
        <div className="holdings-page">
          {balances}
          {deposits || savings ? <DepositAccount key={account.id} savings={savings} budget={budget} accountId={account.id} transform={register.transform} views={views} /> :
            <HoldingsHeader budget={budget} account={account} balance={summary?.balance ?? account.openingBalance} views={views} />}
        </div>
      </div>
    );
  return (
    <div className="register-page">
      <Register
        budget={budget}
        accountId={accountId}
        onImport={account && !account.archived ? () => onImport(account) : undefined}
        onSync={account?.simplefin && !account.archived ? () => onSync(account) : undefined}
        lead={
          <>
            {balances}
            {views}
            {/* A loan's figures and payoff planner (LoanHeader.tsx), or a debt's prompt to add them. */}
            {account && <LoanHeader budget={budget} account={account} />}
            {/* An investment account nothing fills yet is offered the connection (Investments.tsx). */}
            {account && !held && <HoldingsHeader budget={budget} account={account} balance={summary?.balance ?? account.openingBalance} />}
          </>
        }
        {...register}
      />
    </div>
  );
}

export type Upcoming = {
  s: Schedule;
  amount: number;
  date: string;
  transfer: TransferView | null;
  payee: string;
  category: string;
  /** A transfer that needs no category: `category` says what it is instead. */
  noCategory: boolean;
  memo: string;
  account: string;
};
type Item<R> =
  | { kind: "row"; key: string; r: R }
  | { kind: "split"; key: string; r: R; s: Split; part: number }
  | { kind: "upcoming"; key: string; u: Upcoming }
  /** The heading over a computer's scheduled entries, which folds them away. */
  | { kind: "schedules"; key: string }
  /** The account's balance before its first transaction, where the running balance starts. */
  | { kind: "opening"; key: string; amount: number };

// Remounting a tab loses React's memoized values. Keep only immutable transaction data here.
// Account metadata affects the index through its opening balance alone. Labels, privacy,
// matches, reimbursement marks and selection always belong to the current render.
type RegisterData = {
  accounts: Map<string, { opening: number; entries: Entry[] }>;
  existing: Map<string, Transaction>;
};
const registers = new WeakMap<Budget["transactions"], RegisterData>();

export function registerData(budget: Budget, account: string) {
  const transactions = budget.transactions;
  let data = registers.get(transactions);
  if (!data) {
    const existing = new Map<string, Transaction>();
    for (const t of transactions) existing.set(t.id, t);
    data = { accounts: new Map(), existing };
    registers.set(transactions, data);
  }
  const opening = budget.accounts.find((a) => a.id === account)?.openingBalance ?? 0;
  const held = data.accounts.get(account);
  const entries = held?.opening === opening ? held.entries : registerEntries(budget, account);
  data.accounts.delete(account);
  data.accounts.set(account, { opening, entries });
  if (data.accounts.size > 2) data.accounts.delete(data.accounts.keys().next().value!);
  return { entries, existing: data.existing };
}

// Filtered and reordered lists have independent lifetimes. Reuse the common date order's
// positions, distinct receipt IDs and collapsed rows without retaining any past searches.
function rowIndex(rows: Entry[]) {
  const position = new Map<string, number>();
  const ids = new Set<string>();
  let receivingRows = 0;
  const collapsed = rows.map((r, i): Extract<Item<Entry>, { kind: "row" }> => {
    position.set(r.key, i);
    ids.add(r.t.id);
    if (r.part !== undefined) receivingRows++;
    return { kind: "row", key: r.key, r };
  });
  return { position, ids: [...ids], receivingRows, collapsed };
}
const rowIndexes = new WeakMap<Entry[], ReturnType<typeof rowIndex>>();
function indexFor(rows: Entry[]) {
  const prior = rowIndexes.get(rows);
  if (prior) return prior;
  const index = rowIndex(rows);
  rowIndexes.set(rows, index);
  return index;
}

import { useBudgetAccess } from "./budgetAccess";

export function Register({
  budget,
  accountId,
  edit,
  transform,
  onEdit,
  onAddDialog,
  onImport,
  onSync,
  onEditorChange,
  initialFilter,
  available,
  undo,
  onAsk,
  onNeedsCategory,
  lead,
  onOpenTransfer,
  views,
  onOpenView,
}: {
  budget: Budget;
  accountId: string;
  edit: Edit;
  transform: Transform;
  onAsk?: (ids: string[]) => void;
  /** Opens the purchases that need a category, to file them together. */
  onNeedsCategory?: () => void;
  /** Opens the full dialog for a transaction the row editor can't handle. */
  onEdit: (t: Transaction) => void;
  /** Opens the full dialog for a new transaction, with its draft and repeat choice. */
  onAddDialog?: (draft?: Transaction, repeat?: string) => void;
  onImport?: () => void;
  onSync?: () => void;
  onEditorChange?: (open: boolean) => void;
  initialFilter?: RegisterFilter;
  available?: Map<string, number>;
  undo?: () => void;
  /** Shown above the toolbar and pinned with it (the page's balances). */
  lead?: ReactNode;
  /** Opens the other account's register on this transfer (see `RegisterFilter.focus`). */
  onOpenTransfer?: (accountId: string, transactionId: string) => void;
  /** Where saved views are kept: the open budget and profile (null until the profile is known). */
  views?: ViewScope | null;
  /** Opens another account's register on a saved view. */
  onOpenView?: (accountId: string, filter: RegisterFilter) => void;
}) {
  const toast = useToast();
  // Rows' labels (Transfer, Split, No payee) are worked out ahead, in the language in use.
  const language = useLanguage();
  // Hide amounts: columns fit what they show, the mask or the figures.
  const hidden = useAmountsHidden();
  const learn = useLearnPayee(transform, undo);
  const categories = useCategoryCreator(budget, transform);
  const [filters, setFilters] = useState(() => fromInitial(initialFilter, budget));
  const [sort, setSort] = useState<Sort>(() => (initialFilter?.view?.state.order as Sort | undefined) ?? { key: "date", desc: true });
  const [showUpcoming, setShowUpcoming] = useState(() => getPref("showUpcoming"));
  const [runningBalance] = usePref("runningBalance");
  const [flagColumn] = usePref("flagColumn");
  // The flag picker opened from a row's Flag cell, and the dialog that names the flags.
  const [flagMenu, setFlagMenu] = useState<{ key: string; x: number; y: number } | null>(null);
  // A schedule's menu, from its row's calendar button or a right-click on the row.
  const [scheduleMenu, setScheduleMenu] = useState<{ id: string; x: number; y: number } | null>(null);
  // The Scheduled button's list, and the editor for one schedule (`schedule` left out: a new one).
  const [schedulesOpen, setSchedulesOpen] = useState(false);
  const { readOnly, canManage } = useBudgetAccess();
  const [scheduleEditor, setScheduleEditor] = useState<{ schedule?: Schedule; start?: ScheduleStart } | null>(null);
  const onEditSchedule = (schedule?: Schedule) => { if (!readOnly) setScheduleEditor({ schedule }); };
  const [namingFlags, setNamingFlags] = useState(false);
  // The expense whose Reimburse dialog is open, and a row's right-click menu.
  const [reimbursing, setReimbursing] = useState<string | null>(null);
  const [rowMenu, setRowMenu] = useState<{ key: string; x: number; y: number } | null>(null);
  const loanActions = useLoanActions();
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const [selected, setSelected] = useState<Set<string>>(() => new Set());
  const [cursor, setCursor] = useState<string | null>(null);
  // The cursor's bar shows while the keyboard moves it; a click puts it away (the selection's
  // tint says enough for the mouse).
  const [keyed, setKeyed] = useState(false);
  const anchor = useRef<string | null>(null);
  const [editing, setEditing] = useState<{ key: string; focus?: EditorField } | null>(null);
  const [adding, setAdding] = useState(false);
  useLayoutEffect(() => {
    if (readOnly) {
      setEditing(null); setAdding(false); setScheduleEditor(null);
      setFlagMenu(null); setScheduleMenu(null); setRowMenu(null);
      setReimbursing(null); setNamingFlags(false);
    }
  }, [readOnly]);
  const [editLines, setEditLines] = useState(0);
  const scroller = useRef<HTMLDivElement>(null);
  const pinned = usePinned(accountId);
  const rowsStart = useRef<HTMLDivElement>(null);
  const [rowsTop, setRowsTop] = useState(HEAD);
  const [scrollTop, setScrollTop] = useState(0);
  const [areaWidth, setAreaWidth] = useState(0);
  const [viewport, setViewport] = useState(800);
  const all = accountId === "all";
  const rowHeight = ROW;
  const head = HEAD;
  const change = (patch: Partial<Filters>) => setFilters((f) => ({ ...f, ...patch }));

  // The filters a change of account (or of initialFilter) resets to, and a transaction to show
  // once they apply: see the focus effect below.
  const reset = useRef<Filters | null>(null);
  const focus = useRef<string[] | null>(null);
  // Search's handoffs (registerHandoff.ts): a receipt to show without selecting it, and the ids a
  // temporary view is limited to. Neither is saved or restored.
  const inspect = useRef<{ id: string; lines: number[] } | null>(null);
  const [inspected, setInspected] = useState<{ key: string; lines: Set<number> } | null>(null);
  const [scope, setScope] = useState<{ ids: Set<string>; lines: Map<string, number[]> } | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  // These and the scroll below are put back before the frame is drawn: another account showed a
  // frame of the last one's filters and scroll (often an empty register) first.
  useLayoutEffect(() => {
    reset.current = fromInitial(initialFilter, budget);
    if (initialFilter?.view) setSort(initialFilter.view.state.order as Sort);
    focus.current = initialFilter?.select?.length ? initialFilter.select : initialFilter?.focus ? [initialFilter.focus] : null;
    inspect.current = initialFilter?.inspect
      ? { id: initialFilter.inspect.id, lines: linesById(initialFilter.inspect.lines).get(initialFilter.inspect.id) ?? [] }
      : null;
    const view = initialFilter?.transient;
    setScope(view?.ids ? { ids: new Set(view.ids), lines: linesById(view.lines) } : null);
    const gone = view?.ids ? view.ids.filter((id) => !budget.transactions.some((t) => t.id === id)).length : 0;
    setNotice(
      gone
        ? tn(gone, "{count} of these transactions is no longer in the budget.", "{count} of these transactions are no longer in the budget.", { count: formatCount(gone) })
        : null,
    );
    setInspected(null);
    setFilters(reset.current);
    setSelected(new Set());
    setEditing(null);
    setAdding(false);
    setCursor(null);
    setExpanded(new Set());
  }, [accountId, initialFilter]);
  // A relative range (this month, the last 3 months) moves on as the date does: after midnight
  // on the 1st, or on coming back to the window, as a saved view's would on opening.
  const day = useToday();
  useEffect(() => {
    setFilters((f) => {
      if (!relativePreset(f.range.preset)) return f;
      const range = rangeFor(f.range.preset as Exclude<typeof f.range.preset, "custom">, "day", new Date());
      return range.from === f.range.from && range.to === f.range.to ? f : { ...f, range };
    });
  }, [day]);
  const { from, to } = filterRange(filters);
  // Which receipts and lines the text, chips and days match: the shared matcher's answer
  // (useRegisterMatch.ts), the same as the phones' and global search's. The field's text is asked
  // as it changes; the list changes once the answer is in (the hook keeps the last one till then).
  const matcherQuery = useMemo(
    (): RegisterQuery | null =>
      !filters.text.trim() && !filters.terms.length && !from && !to
        ? null
        : { text: filters.text, terms: filters.terms, ...(from || to ? { dates: { preset: "custom", ...(from ? { from } : {}), ...(to ? { to } : {}) } } : {}) },
    [filters.text, filters.terms, from, to],
  );
  // Today as of this render, so spending posted after midnight needs a category straight away.
  // Filters it opened with, rather than ones typed over the rows on screen (`reset`).
  const match = useRegisterMatch(budget, accountId, matcherQuery, today(), filters === reset.current);
  const stale = match.state === "stale" || match.state === "loading" || !match.current;
  // Another list of rows (another query's matches) starts at the top with nothing selected.
  useLayoutEffect(() => {
    setSelected((s) => (s.size ? new Set() : s));
    scroller.current?.scrollTo?.({ top: 0 });
    setScrollTop(0);
  }, [match.key, accountId, sort]);
  useEffect(() => {
    onEditorChange?.(adding || !!editing || !!scheduleEditor || namingFlags || !!reimbursing);
  }, [adding, !!editing, !!scheduleEditor, namingFlags, !!reimbursing, onEditorChange]);
  useEffect(() => () => onEditorChange?.(false), [onEditorChange]);
  useLayoutEffect(() => {
    const at = rowsStart.current?.offsetTop;
    if (at !== undefined && at !== rowsTop) setRowsTop(at);
  });
  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const measure = () => {
      setViewport(el.clientHeight || 800);
      // The table's room: the scroll area less its padding (the margin beside the table).
      const style = getComputedStyle(el);
      setAreaWidth(Math.max(0, el.clientWidth - (parseFloat(style.paddingLeft) || 0) - (parseFloat(style.paddingRight) || 0)));
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const categoryNames = useMemo(
    () => new Map(budget.categories.map((c) => [c.id, c.name])),
    [budget.categories],
  );
  // What it reads (categories, accounts, subcategories) is what it changes with.
  const lineName = useCallback<LineName>(
    (tx, s) => lineCategoryName(budget, tx, s, categoryNames),
    [budget.categories, budget.accounts, budget.subcategories, categoryNames],
  );
  // Spending with no category yet (uncategorized.ts): it says "Needs a category", dated later or
  // scheduled too (the counts wait until it's happened; what it is doesn't).
  const needsCategory = useMemo(() => uncategorizedTest(budget, "9999-12-31"), [budget.accounts, budget.categories]);
  const accountNames = useMemo(
    () => new Map(budget.accounts.map((a) => [a.id, a.name])),
    [budget.accounts],
  );
  const accountsById = useMemo(() => new Map(budget.accounts.map((a) => [a.id, a])), [budget.accounts]);
  const onBudget = useCallback(
    (id: string | null | undefined) => {
      const a = id ? accountsById.get(id) : undefined;
      return !!a && inBudget(a);
    },
    [accountsById],
  );
  const { entries, existing } = useMemo(
    () => registerData(budget, accountId),
    [budget.transactions, budget.accounts, accountId],
  );
  const sampleMoney = exactMoney(-123456789);
  // Which expenses have had money back and which deposits pay one back: the engine's.
  const marks = useReimbursementMarks(budget);
  // The list is virtual. Describe only rendered rows and rows needed for a text sort.
  const describe = useCallback(
    (r: Entry) => {
      const tx = r.t;
      const part = r.part === undefined ? undefined : tx.splits[r.part];
      const source = r.reverse ? (part?.transferSource ?? tx.transferSource) : undefined;
      const memo = String(source?.memo ?? tx.memo ?? "");
      const peer = r.reverse ? tx.accountId : tx.transferAccountId;
      const self = r.reverse ? (part?.transferAccountId ?? tx.transferAccountId) : tx.accountId;
      const budgetAmount = onBudget(self) ? r.amount : onBudget(peer) ? -r.amount : null;
      const uncategorized = needsCategory(tx);
      // One line with no category that needs one says so; a split says so on the line.
      const categoryName =
        uncategorized && tx.splits.length < 2 ? t(NEEDS_CATEGORY) : categoryLabel(tx, lineName, noCategory(budgetAmount));
      const flag = r.reverse ? source?.flag_color : tx.flag;
      const payee = peer ? t("Transfer: {account}", { account: accountNames.get(peer) ?? "" }) : tx.payee || t("No payee");
      const account = accountNames.get(r.reverse ? accountId : tx.accountId) ?? "";
      // A transfer names the other account from this row's side ("To: Savings"); one between
      // budget accounts needs no category and says so quietly.
      const transfer = transferView(accountsById, self, peer, r.amount);
      const isTransfer = !!part || categoryName === t("Transfer");
      // Money that came back for it, or what it pays back (the engine's marks), on its own side only.
      const reimbursed = r.reverse ? null : reimbursedOf(marks, tx);
      const pays = r.reverse ? [] : paysBack(marks, tx);
      return {
        ...r,
        memo,
        reimbursed,
        pays,
        flag: typeof flag === "string" && flag ? flag : "",
        category: isTransfer ? t(TRANSFER_CATEGORY) : categoryName,
        noCategory: isTransfer,
        uncategorized,
        transfer,
        payee,
        account,
        approved: tx.approved !== false,
      };
    },
    [lineName, accountNames, accountsById, accountId, onBudget, needsCategory, language, marks],
  );
  type Row = ReturnType<typeof describe>;
  // A report figure's transactions within the register's dates (the engine's reportDetails): none
  // until they're in.
  const reportScope = useReportTransactionIds(budget, filters.reportQuery, from, to);
  const reportIds = filters.reportQuery ? (reportScope ?? NO_REPORT_IDS) : null;
  // What it opened on is still being found: said once that's slow, and never as "none match".
  const finding = match.state === "loading" || (!!filters.reportQuery && !reportScope);
  const slowFinding = useLasted(finding, SLOW_MS);
  // Each row's place in the matcher's answers, worked out once per prepare rather than looked up
  // by id on every keystroke (placesOf keeps them while the search is empty).
  const places = useMemo(() => (match.places ? placesOf(entries, match.places) : null), [entries, match.places]);
  // A receiving leg's row shows when its own line matched; other rows when their receipt did.
  const rows = useMemo(
    () => {
      if (!reportIds && !scope && !from && !to && match.state === "off") return entries;
      return entries.filter((r, i) => {
        if (reportIds && !reportIds.has(r.t.id)) return false;
        if (scope && (!scope.ids.has(r.t.id) || (r.part !== undefined && scope.lines.has(r.t.id) && !scope.lines.get(r.t.id)!.includes(r.part))))
          return false;
        if ((from && r.t.date < from) || (to && r.t.date > to)) return false;
        if (match.state === "off") return true;
        const lines = places ? match.receipts.at(places[i]) : undefined;
        return lines !== undefined && (r.part === undefined || lines === null || lines.includes(r.part));
      });
    },
    // The matches' parts, not the object: it changes when they stop being current, and the rows don't.
    [entries, from, to, match.state, match.receipts, places, reportIds, scope],
  );
  const sorted = useMemo(() => {
    if (sort.key === "date") return sort.desc ? rows : [...rows].reverse();
    const sign = sort.desc ? -1 : 1;
    if (sort.key === "outflow" || sort.key === "inflow") {
      const value = (r: Entry) => (sort.key === "outflow" ? Math.max(0, -r.amount) : Math.max(0, r.amount));
      return [...rows].sort((a, b) => sign * (value(a) - value(b)));
    }
    const key = sort.key;
    const keyed = rows.map((r) => {
      const value = describe(r)[key];
      return { r, name: key === "flag" && value ? flagName(value, budget) : value, flagged: !!value };
    });
    keyed.sort((a, b) => {
      if (key === "flag" && a.flagged !== b.flagged) return a.flagged ? -1 : 1;
      return sign * collator.compare(a.name, b.name);
    });
    return keyed.map(({ r }) => r);
  }, [rows, sort, budget.flagNames, describe]);
  const { position, ids, receivingRows, collapsed } = useMemo(() => indexFor(sorted), [sorted]);

  const upcoming = useMemo(() => {
    const list: Upcoming[] = [];
    // Paused ones too, so they can be resumed here; finished ones have no next date to list.
    for (const s of budget.schedules ?? []) {
      if (!s.nextDate) continue;
      const tx = s.transaction;
      const own = all || tx.accountId === accountId;
      const part = tx.splits.find((p) => p.transferAccountId === accountId);
      const value = own ? tx.amount : tx.transferAccountId === accountId ? -tx.amount : part ? -part.amount : null;
      if (value === null) continue;
      const peer = own ? tx.transferAccountId : tx.accountId;
      const self = own ? tx.accountId : accountId;
      const transfer = transferView(accountsById, self, peer, value);
      const budgetAmount = onBudget(self) ? value : onBudget(peer) ? -value : null;
      // Spending with no category posts needing one; only taken from Unassigned on purpose is its.
      const category = tx.splits.length < 2 && needsCategory(tx) ? t(NEEDS_CATEGORY) : categoryLabel(tx, lineName, noCategory(budgetAmount));
      const isTransfer = !!transfer && category === t("Transfer");
      list.push({
        s,
        amount: value,
        date: s.nextDate,
        transfer,
        payee: peer ? t("Transfer: {account}", { account: accountNames.get(peer) ?? "" }) : tx.payee || t("No payee"),
        category: isTransfer ? t(TRANSFER_CATEGORY) : category,
        noCategory: isTransfer,
        memo: tx.memo,
        account: accountNames.get(tx.accountId) ?? "",
      });
    }
    return list.sort((a, b) => b.date.localeCompare(a.date));
  }, [budget.schedules, accountId, all, accountNames, accountsById, lineName, onBudget, needsCategory, language]);
  // What the date and amount columns need, without their padding: their widest value (over the
  // whole register, so filtering doesn't change them) or their heading, whichever is wider.
  const sampleDate = formatDate("2026-12-28");
  const fitted = useMemo((): Record<Fitted, number> => {
    // The starting balance shows as an amount and as the first running balance.
    const opening = all ? 0 : (accountsById.get(accountId)?.openingBalance ?? 0);
    let amount = Math.abs(opening);
    let high = Math.max(0, opening);
    let low = Math.min(0, opening);
    for (const r of entries) {
      amount = Math.max(amount, Math.abs(r.amount));
      high = Math.max(high, r.balance);
      low = Math.min(low, r.balance);
    }
    for (const u of upcoming) amount = Math.max(amount, Math.abs(u.amount));
    const figures = (n: number) => textWidth(money(n), 13, 400, true);
    // The longest date this format makes (month names differ), bold as an unapproved one is,
    // and the row editor's date field: 12.5px text, 8px and 24px of padding and its border, in a
    // cell padded 6px less than others on each side (.date-field).
    let date = 0;
    let field = 0;
    for (let m = 1; m <= 12; m++) {
      const text = formatDate(`2026-${String(m).padStart(2, "0")}-28`);
      date = Math.max(date, textWidth(text, 13, 600));
      field = Math.max(field, textWidth(text, 12.5) + 34 - 12);
    }
    // Outflow and Inflow match, so the two read as a pair.
    const amounts = Math.max(figures(amount), headingWidth(t("Outflow")) + SORT_ARROW);
    return {
      date: Math.max(date, field, headingWidth(t("Date")) + SORT_ARROW),
      outflow: amounts,
      inflow: amounts,
      balance: Math.max(figures(high), figures(low), headingWidth(t("Balance"))),
    };
    // Samples change with the date and currency display formats, headings with the language.
  }, [entries, upcoming, all, accountId, accountsById, sampleDate, sampleMoney, language, hidden]);
  // Its padding and the 1px line on its left.
  const fittedWidth = (k: Fitted, compact = false) => Math.ceil(fitted[k]) + 2 * pad(compact) + 1;
  const columns = useColumns(
    "register-v3",
    {
      flag: ICON_WIDTHS.flag,
      cleared: ICON_WIDTHS.cleared,
      date: fittedWidth("date"),
      outflow: fittedWidth("outflow"),
      inflow: fittedWidth("inflow"),
      balance: fittedWidth("balance"),
      payee: TEXT_COLUMNS.payee!.min,
      account: TEXT_COLUMNS.account!.min,
      category: TEXT_COLUMNS.category!.min,
      memo: TEXT_COLUMNS.memo!.min,
    },
    // The date column always leaves room for the date field and its calendar button.
    { date: fittedWidth("date", true) },
  );
  // Upcoming entries follow the same search chips as the rows below them, and sit above them
  // while the list is newest first.
  const matchingUpcoming = useMemo(() => {
    if (filters.reportQuery || filters.entered || scope) return [];
    if (sort.key !== "date" || !sort.desc) return [];
    return upcoming.filter(
      (u) => (!to || u.date <= to) && (!from || u.date >= from) && (match.state === "off" || match.schedules.has(u.s.id)),
    );
  }, [upcoming, sort, from, to, match.state, match.schedules, filters.reportQuery, filters.entered, scope]);
  // The heading's figures, the engine's: what's due in the next 30 days for this register's
  // account(s), every occurrence. Shown only while no search narrows the schedules listed.
  const scheduled = useScheduledFigures(budget, accountId);
  const repeating = useRepeatingReady(budget, schedulesOpen && !readOnly);
  const dueSoon = matchingUpcoming.length === upcoming.length ? { in: scheduled?.comingIn ?? 0, out: scheduled?.goingOut ?? 0 } : { in: 0, out: 0 };
  // An account's register starts from its opening balance, so that's listed too (as YNAB's
  // "Starting Balance"), oldest, when the list is in date order and nothing is filtered out.
  const opening = useMemo(
    () => (all || sort.key !== "date" || anyFilter(filters) || scope ? 0 : (budget.accounts.find((a) => a.id === accountId)?.openingBalance ?? 0)),
    [all, sort.key, filters, budget.accounts, accountId, scope],
  );
  const items = useMemo(() => {
    if (!matchingUpcoming.length && !expanded.size && !opening) return collapsed;
    const list: Item<Entry>[] = [];
    if (matchingUpcoming.length) list.push({ kind: "schedules", key: "schedules" });
    if (showUpcoming) for (const u of matchingUpcoming) list.push({ kind: "upcoming", key: `upcoming:${u.s.id}`, u });
    // A header, starting balance or expanded split changes the layout, not the other receipts.
    for (const item of collapsed) {
      list.push(item);
      const { r } = item;
      if (expanded.size && expanded.has(r.key) && !r.reverse && r.t.splits.length > 1)
        r.t.splits.forEach((s, part) => list.push({ kind: "split", key: `${r.key}:line:${part}`, r, s, part }));
    }
    if (opening) {
      const start: Item<Entry> = { kind: "opening", key: "opening", amount: opening };
      if (sort.desc) list.push(start);
      else list.unshift(start);
    }
    return list;
  }, [showUpcoming, matchingUpcoming, expanded, opening, sort.desc, collapsed]);

  // A split's line search matched on its own, or the one search's row pointed at.
  const litLine = (key: string, id: string, part: number) =>
    (inspected?.key === key && inspected.lines.has(part)) || !!match.receipts.get(id)?.includes(part);
  // Selection changes infrequently compared with scrolling the virtual list. Keep the
  // full-selection scans out of scroll renders, especially when all rows are selected.
  const chosen = useMemo(() => [...selected].filter((id) => existing.has(id)), [selected, existing]);
  const isChosen = (id: string) => selected.has(id) && existing.has(id);
  const needsApproval = useMemo(() => chosen.some((id) => existing.get(id)?.approved === false), [chosen, existing]);
  // Whether every entry chosen can take a subcategory: unsplit spending from a budget account.
  const chosenCarry = useMemo(() => {
    const index = subcategoryIndex(budget);
    return chosen.length > 0 && chosen.every((id) => {
      const tx = existing.get(id);
      return !!tx && tx.splits.length === 1 && !tx.splits[0].transferAccountId && index.carries(tx);
    });
  }, [chosen, existing, budget.accounts]);
  // What the selection adds up to, as this register's Outflow and Inflow columns show it.
  const chosenTotals = useMemo(() => {
    let outflow = 0;
    let inflow = 0;
    if (!selected.size) return { outflow, inflow };
    for (const r of entries)
      if (selected.has(r.t.id)) {
        if (r.amount < 0) outflow -= r.amount;
        else inflow += r.amount;
      }
    return { outflow, inflow };
  }, [entries, selected]);
  const someChosen = useMemo(() => selected.size > 0 && ids.some((id) => selected.has(id) && existing.has(id)), [ids, selected, existing]);
  const allChosen = useMemo(
    () => ids.length > 0 && ids.every((id) => selected.has(id) && existing.has(id)),
    [ids, selected, existing],
  );
  const earliest = useMemo(
    () => entries.reduce((min, r) => (!min || r.t.date < min ? r.t.date : min), ""),
    [entries],
  );

  const fail = (e: unknown) => toast({ message: errorText(e), tone: "error" });
  const undoable = (message: string) =>
    toast({ message, action: undo ? { label: t("Undo"), onClick: undo } : undefined });
  const run = async (operation: string, value: string | null, message: string, subcategoryId?: string | null, on = chosen) => {
    if (readOnly) return;
    try {
      await transform([workflow({ type: "bulk", ids: on, operation, value, accountId, ...(subcategoryId ? { subcategoryId } : {}) })]);
      undoable(message);
      if (operation === "duplicate") setSelected(new Set());
    } catch (e) {
      fail(e);
    }
  };
  // While Needs approval lists what's waiting: all of it, not only the rows chosen.
  const waiting = useMemo(
    () => (!readOnly && filters.terms.some((term) => term.field === "approval") ? ids.filter((id) => existing.get(id)?.approved === false) : []),
    [readOnly, filters.terms, ids, existing],
  );
  const approveAll = () =>
    void run("approve", "", t("Approved {transactions}.", {
      transactions: tn(waiting.length, "{count} transaction", "{count} transactions", { count: formatCount(waiting.length) }),
    }), null, waiting);
  const exportListed = async () => {
    if (!canManage) return;
    if (stale) return;
    try {
      // Filtered, or search's list of transactions: just what's listed.
      const filtered = anyFilter(filters) || !!scope;
      const listed = filtered ? [...new Set(rows.map((r) => r.t.id))] : null;
      const path = await api.exportTransactions(budget, all ? null : accountId, listed);
      if (!path) return;
      const n = listed ? listed.length : null;
      toast({
        message:
          n === null
            ? t("Transactions exported.")
            : tn(n, "Exported {count} listed transaction.", "Exported {count} listed transactions."),
        action: { label: t("Show in folder"), onClick: () => void api.reveal(path).catch(fail) },
      });
    } catch (e) {
      fail(e);
    }
  };
  const remove = async (list: string[]) => {
    if (readOnly) return;
    if (!list.length) return;
    // One planned loan's estimated charge asks first, and is waived when still needed (brief 06).
    const only = list.length === 1 ? budget.transactions.find((x) => x.id === list[0]) : undefined;
    if (only && isLoanEstimate(budget, only) && loanActions?.removeEstimate) {
      loanActions.removeEstimate(only.id, only.accountId);
      return;
    }
    try {
      await transform([workflow({ type: "bulk", ids: list, operation: "delete", value: "", accountId })]);
      setSelected(new Set());
      setEditing(null);
      undoable(
        list.length === 1
          ? t("Transaction deleted.")
          : tn(list.length, "{count} transactions deleted.", "{count} transactions deleted.", { count: formatCount(list.length) }),
      );
    } catch (e) {
      fail(e);
    }
  };
  const save = async (t: Transaction, repeat?: string) => {
    let before: Budget | undefined;
    await transform((b) => {
      before = b;
      return saveTransaction(t, repeat, budget.transactions.find(row => row.id === t.id));
    });
    if (before) learn(before, t);
    const message = scheduledMessage(t, repeat);
    if (message) undoable(message);
  };
  // Paused, resumed or deleted by the engine (schedule_edits.rs), each one Undo step.
  const pauseSchedule = (s: Schedule, paused: boolean) =>
    void transform([workflow({ type: "setSchedulePaused", id: s.id, paused })]).catch(fail);
  const deleteSchedule = (u: Upcoming) =>
    void transform([workflow({ type: "deleteSchedule", id: u.s.id })]).then(
      () => undoable(t("Deleted the schedule for {payee}.", { payee: u.payee })),
      fail,
    );
  const storeSchedule = async (s: Schedule, isNew: boolean) => {
    await transform(saveSchedule(s));
    const tx = s.transaction;
    const name =
      tx.payee ||
      t("the transfer to {account}", { account: accountNames.get(tx.transferAccountId ?? "") ?? t("another account") });
    const repeat = s.frequency === "never" ? undefined : s.frequency;
    const message =
      s.nextDate && s.nextDate <= today() && !s.paused
        ? repeat
          ? t("Entered {name}. It repeats {often}.", { name, often: t(frequencies[repeat] ?? repeat).toLowerCase() })
          : t("Entered {name}.", { name })
        : isNew && s.nextDate
          ? scheduledFor(s.nextDate, repeat)
          : "";
    if (message) undoable(message);
  };
  const schedule = async (u: Upcoming, skip: boolean) => {
    try {
      await transform([schedulesStep(today(), u.s.id, skip)]);
      undoable(
        !skip
          ? t("Entered {name}.", { name: u.payee })
          : u.s.frequency === "never"
            ? t("Skipped {name}. It won't be entered.", { name: u.payee })
            : t("Skipped {name} on {date}.", { name: u.payee, date: formatDate(u.date) }),
      );
    } catch (e) {
      fail(e);
    }
  };

  const focusGrid = () => requestAnimationFrame(() => scroller.current?.focus({ preventScroll: true }));
  const startEdit = (r: Entry, focus?: EditorField) => {
    if (readOnly) return;
    if (!inlineEditable(r.t, r.reverse, r.part) || !r.t.id) return onEdit(r.t);
    setAdding(false);
    setEditLines(0);
    setEditing({ key: r.key, focus });
  };
  const toggle = (id: string) =>
    setSelected((s) => {
      const next = new Set(s);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  const rangeIds = (a: string, b: string) => {
    const i = position.get(a) ?? 0,
      j = position.get(b) ?? 0;
    return sorted.slice(Math.min(i, j), Math.max(i, j) + 1).map((r) => r.t.id);
  };
  const pick = (r: Row, e: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean }) => {
    const add = e.ctrlKey || e.metaKey;
    if (e.shiftKey && anchor.current && position.has(anchor.current)) {
      const range = rangeIds(anchor.current, r.key);
      setSelected((s) => new Set(add ? [...s, ...range] : range));
    } else {
      if (add) toggle(r.t.id);
      else setSelected(new Set([r.t.id]));
      anchor.current = r.key;
    }
    setCursor(r.key);
  };
  /**
   * A row's checkbox, or anywhere in its cell: adds or removes the row and keeps the rest of the
   * selection. With Shift, every row from the last one checked to this one follows it.
   */
  const check = (r: Row, shift: boolean) => {
    const on = !isChosen(r.t.id);
    if (shift && anchor.current && position.has(anchor.current)) {
      const range = rangeIds(anchor.current, r.key);
      setSelected((s) => {
        const next = new Set(s);
        for (const id of range) {
          if (on) next.add(id);
          else next.delete(id);
        }
        return next;
      });
    } else toggle(r.t.id);
    anchor.current = r.key;
    setCursor(r.key);
  };

  // Item positions, with the taller edit row accounted for.
  const editIndex = editing ? items.findIndex((i) => i.key === editing.key) : -1;
  const extra = editHeight(editLines) - rowHeight;
  const topOf = (index: number) => index * rowHeight + (editIndex >= 0 && index > editIndex ? extra : 0);
  const reveal = (key: string) => {
    const el = scroller.current;
    const index = items.findIndex((i) => i.key === key);
    if (!el || index < 0) return;
    // The pinned toolbar and the sticky header cover the top of the scroll area.
    const top = rowsTop + topOf(index);
    const covered = pinned.height.current + head;
    if (top < el.scrollTop + covered) el.scrollTop = top - covered;
    else if (top + rowHeight > el.scrollTop + viewport) el.scrollTop = top + rowHeight - viewport;
  };
  // A transfer's link from the other account opens this register on its transaction, selected and
  // mid-screen; an assistant's card opens it on the transactions it names, all selected, the
  // first of them mid-screen. The account change resets the filters and scroll a render or two
  // later (the matches come from the engine), so they're shown again each time until those have settled.
  const settled = filters === reset.current && match.current;
  useEffect(() => {
    const ids = focus.current;
    const el = scroller.current;
    if (!ids || !el) return;
    const wanted = new Set(ids);
    const index = items.findIndex((i) => i.kind === "row" && wanted.has(i.r.t.id));
    if (index < 0) return;
    const key = items[index].key;
    setSelected(new Set(items.flatMap((i) => (i.kind === "row" && wanted.has(i.r.t.id) ? [i.r.t.id] : []))));
    setCursor(key);
    anchor.current = key;
    el.scrollTop = Math.max(0, rowsTop + topOf(index) - viewport / 2);
    if (settled) focus.current = null;
  }, [items, settled]);
  // Search's Transaction row: shown mid-screen with its lines open and lit for a moment, and
  // nothing selected or opened (registerHandoff.ts). One that isn't here any more says so.
  useEffect(() => {
    const want = inspect.current;
    const el = scroller.current;
    if (!want || !el) return;
    const index = items.findIndex(
      (i) => i.kind === "row" && i.r.t.id === want.id && (i.r.part === undefined || !want.lines.length || want.lines.includes(i.r.part)),
    );
    if (index < 0) {
      if (settled) {
        inspect.current = null;
        setNotice(t("This transaction is no longer in this register."));
      }
      return;
    }
    const item = items[index] as Extract<(typeof items)[number], { kind: "row" }>;
    if (!item.r.reverse && item.r.t.splits.length > 1 && !expanded.has(item.key)) setExpanded((x) => new Set(x).add(item.key));
    el.scrollTop = Math.max(0, rowsTop + topOf(index) - viewport / 2);
    setInspected({ key: item.key, lines: new Set(want.lines) });
    if (settled) inspect.current = null;
  }, [items, settled]);
  useEffect(() => {
    if (!inspected) return;
    const timer = setTimeout(() => setInspected(null), 2400);
    return () => clearTimeout(timer);
  }, [inspected]);
  const keys = (e: KeyboardEvent<HTMLDivElement>) => {
    const target = e.target as HTMLElement;
    // A focused action owns Enter/Space; grid shortcuts must not swallow its native click.
    if (stale || target.closest("button,a")) return;
    // Keys belong to the field being typed in; a row's checkbox lets them through.
    const checkbox = target instanceof HTMLInputElement && target.type === "checkbox";
    if (target.closest(".reg-editor, select, textarea") || (target.closest("input") && !checkbox)) return;
    const plain = !e.ctrlKey && !e.metaKey && !e.altKey;
    const n = tn(chosen.length, "{count} transaction", "{count} transactions", { count: formatCount(chosen.length) });
    const index = cursor ? (position.get(cursor) ?? -1) : -1;
    const move = (to: number) => {
      const next = sorted[Math.min(sorted.length - 1, Math.max(0, to))];
      if (!next) return;
      e.preventDefault();
      if (e.shiftKey) {
        anchor.current ??= cursor ?? next.key;
        setSelected(new Set(rangeIds(anchor.current, next.key)));
      } else {
        setSelected(new Set([next.t.id]));
        anchor.current = next.key;
      }
      setCursor(next.key);
      setKeyed(true);
      reveal(next.key);
    };
    const page = Math.max(1, Math.floor(viewport / rowHeight) - 1);
    if (e.key === "ArrowDown") move(index + 1);
    else if (e.key === "ArrowUp") move(index < 0 ? 0 : index - 1);
    else if (e.key === "PageDown") move(index + page);
    else if (e.key === "PageUp") move(index - page);
    else if (e.key === "Home") move(0);
    else if (e.key === "End") move(sorted.length - 1);
    else if ((e.key === "Enter" || e.key === "F2") && index >= 0) {
      e.preventDefault();
      startEdit(sorted[index]);
    } else if (e.key === " " && index >= 0 && !checkbox) {
      e.preventDefault();
      setKeyed(true);
      toggle(sorted[index].t.id);
    } else if ((e.key === "Delete" || e.key === "Backspace") && chosen.length) {
      e.preventDefault();
      void remove(chosen);
    } else if (e.key === "Escape" && chosen.length) {
      e.preventDefault();
      setSelected(new Set());
      anchor.current = null;
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
      e.preventDefault();
      setSelected(new Set(ids));
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "d" && chosen.length) {
      e.preventDefault();
      void run("duplicate", "", t("Duplicated {transactions}.", { transactions: n }));
    } else if (plain && e.key.toLowerCase() === "c" && chosen.length) {
      // Clears the selection, or unclears it when it's all cleared already.
      e.preventDefault();
      const uncleared = sorted.some((r) => selected.has(r.t.id) && r.status === "uncleared");
      void run(
        "status",
        uncleared ? "cleared" : "uncleared",
        uncleared
          ? t("Marked {transactions} cleared.", { transactions: n })
          : t("Marked {transactions} uncleared.", { transactions: n }),
      );
    } else if (plain && e.key.toLowerCase() === "a" && chosen.length && needsApproval) {
      e.preventDefault();
      void run("approve", "", t("Approved {transactions}.", { transactions: n }));
    } else if (plain && (e.key.toLowerCase() === "n" || e.key === "Insert") && canAdd) {
      e.preventDefault();
      setEditing(null);
      setAdding(true);
    } else if (e.key === "/" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f")) {
      e.preventDefault();
      document.querySelector<HTMLInputElement>(`[aria-label="${t("Search transactions")}"]`)?.focus();
    }
  };
  // Esc clears the selection from anywhere on the page, unless it belongs to a field, a dialog or
  // a popover.
  useEffect(() => {
    if (!chosen.length) return;
    const escape = (e: globalThis.KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      const target = e.target as HTMLElement;
      const typing =
        target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement ||
        (target instanceof HTMLInputElement && target.type !== "checkbox");
      if (typing || target.closest?.(".reg-editor") || document.querySelector(".modal-shade, .popover")) return;
      setSelected(new Set());
      anchor.current = null;
    };
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [chosen.length]);
  const rowClick = (r: Row) => (e: MouseEvent<HTMLDivElement>) => {
    const target = e.target as HTMLElement;
    if (target.closest("button,input,select,a")) return;
    // Beside the checkbox counts as on it, so a click that just misses keeps the selection.
    if (target.closest(".select-cell")) return check(r, e.shiftKey);
    const plain = !e.shiftKey && !e.ctrlKey && !e.metaKey;
    // A second click on the only selected row edits it, starting in the clicked column.
    if (plain && cursor === r.key && chosen.length === 1 && selected.has(r.t.id))
      startEdit(r, fieldOf(target));
    else pick(r, e);
  };
  const toggleSort = (key: SortKey) =>
    setSort((s) => (s.key === key ? { key, desc: !s.desc } : { key, desc: amountKeys.includes(key) }));
  /** A sortable heading; one with an `icon` shows it instead of its label until dragged wider. */
  const header = (key: SortKey, label: string, className = "", resizable = true, icon?: ReactNode) => (
    <span
      role="columnheader"
      className={className}
      aria-sort={sort.key === key ? (sort.desc ? "descending" : "ascending") : undefined}
    >
      <button className="sort-button" onClick={() => toggleSort(key)} title={icon ? label : undefined}>
        {icon ? (
          <>
            <span className="col-icon" aria-hidden>
              {icon}
            </span>
            <span className="col-label">{label}</span>
          </>
        ) : (
          label
        )}
        {sort.key === key && (sort.desc ? <ArrowDown size={12} /> : <ArrowUp size={12} />)}
      </button>
      {resizable ? columns.grip(key, label) : <span className="col-divider" aria-hidden />}
    </span>
  );
  // Like the budget table, the table fills its area. Icon, date and amount columns keep their
  // widths; the text columns share what's left, down to their minimums, and Memo is hidden when
  // even those don't fit. Only then does the table scroll sideways. Text cells are padded on both
  // sides (less when space is tight), icon cells a little.
  const custom = columns.set as Partial<Record<ColumnKey, number>>;
  const widthOf = (k: ColumnKey, compact: boolean) =>
    k === "select"
      ? ICON_WIDTHS.select
      : k in fitted && custom[k] === undefined
        ? fittedWidth(k as Fitted, compact)
        : columns.widths[k as keyof typeof columns.widths];
  const textMin = (k: ColumnKey) => Math.min(TEXT_COLUMNS[k]!.min, custom[k] ?? Infinity);
  const minOf = (k: ColumnKey, compact: boolean) => (TEXT_COLUMNS[k] ? textMin(k) : widthOf(k, compact));
  const track = (k: ColumnKey, compact: boolean) => {
    const text = TEXT_COLUMNS[k];
    if (!text) return `${widthOf(k, compact)}px`;
    const set = k === "memo" ? undefined : custom[k];
    return `minmax(${textMin(k)}px, ${set === undefined ? `${text.share}fr` : `${set}px`})`;
  };
  // Narrowest the table can be: every column at its minimum, plus the border.
  const tableMin = (keys: ColumnKey[], compact: boolean) => keys.reduce((n, k) => n + minOf(k, compact), 0) + 2;
  // When it doesn't fit: drop Memo and tighten the padding, then Flag (the bar at the row's edge
  // shows flags instead), then (in an account) the running balance. Flag also goes when it's
  // turned off in Settings.
  let shownColumns = columnsFor(all).filter((k) => flagColumn || k !== "flag");
  let compact = false;
  const fits = () => !areaWidth || areaWidth >= tableMin(shownColumns, compact);
  if (!fits()) {
    shownColumns = shownColumns.filter((k) => k !== "memo");
    compact = true;
  }
  if (!fits()) shownColumns = shownColumns.filter((k) => k !== "flag");
  // No running balance when it's turned off in Settings, or when nothing else makes room.
  if (!runningBalance || !fits()) shownColumns = shownColumns.filter((k) => k !== "balance");
  const showMemo = shownColumns.includes("memo");
  const showFlag = shownColumns.includes("flag");
  const showBalance = !all && sort.key === "date" && shownColumns.includes("balance");
  // Where the starting balance went: a budget account's adds to (or takes from) Unassigned; a
  // card's debt and a tracking account's balance don't touch it.
  const account = accountsById.get(accountId);
  const openingNote =
    !onBudget(accountId) || (account?.kind === "credit" && opening < 0) ? "" : noCategory(opening);
  const cols = shownColumns.map((k) => track(k, compact)).join(" ");
  const minWidth = tableMin(shownColumns, compact);

  // The edit row is taller, so items after it start lower.
  const local = Math.max(0, scrollTop - rowsTop);
  const shifted = editIndex >= 0 && local > topOf(editIndex) ? local - extra : local;
  const start = Math.max(0, Math.floor(shifted / rowHeight) - OVERSCAN);
  const end = Math.min(items.length, Math.ceil((shifted + viewport) / rowHeight) + OVERSCAN);

  const canAdd = !readOnly && budget.accounts.some((a) => !a.archived);
  const empty = !entries.length && !upcoming.length;
  const add = () => {
    if (readOnly) return;
    setEditing(null);
    setAdding(true);
  };
  // Once approved, the dot shrinks away (.approve.gone) rather than vanishing: the same element
  // stays, out of reach and out of the accessibility tree, so its change can be animated.
  const approveButton = (r: Row) => {
    const waiting = !readOnly && r.t.approved === false;
    return (
      <button
        className={`approve${waiting ? "" : " gone"}`}
        disabled={!waiting}
        tabIndex={waiting ? undefined : -1}
        aria-hidden={waiting ? undefined : true}
        title={waiting ? t("Waiting for approval: click to approve (A)") : undefined}
        aria-label={waiting ? t("Approve {payee} {date}", { payee: r.payee, date: r.t.date }) : undefined}
        onClick={
          waiting
            ? () =>
                edit((b) => {
                  b.transactions.find((x) => x.id === r.t.id)!.approved = true;
                })
            : undefined
        }
      />
    );
  };
  const clearButton = (r: Row) => (
    <button
      className={`clear-button ${r.status}`}
      disabled={readOnly || r.status === "reconciled"}
      title={r.status === "reconciled" ? t("Reconciled") : t("{status} (C)", { status: t(STATUS_NAMES[r.status]) })}
      aria-label={t("{status}: {payee} {date}", { status: t(STATUS_NAMES[r.status]), payee: r.payee, date: r.t.date })}
      onClick={() =>
        edit((b) => {
          const row = b.transactions.find((x) => x.id === r.t.id)!;
          const next: Status = r.status === "uncleared" ? "cleared" : "uncleared";
          if (r.part !== undefined) row.splits[r.part].transferStatus = next;
          else if (r.reverse) row.transferStatus = next;
          else row.status = next;
        })
      }
    >
      <ClearedMark status={r.status} />
    </button>
  );
  const closeEditor = () => {
    setEditing(null);
    focusGrid();
  };
  const editor = (initial?: Transaction, focus?: EditorField, reverse = false) => (
    <TransactionEditor
      key={initial?.id ?? "new"}
      budget={budget}
      accountId={accountId}
      initial={initial}
      reverse={reverse}
      onLines={initial ? setEditLines : undefined}
      openFrom={initial ? rowHeight : 0}
      focus={focus}
      available={available}
      onCreateCategory={categories.create}
      onSave={save}
      onCancel={
        initial
          ? closeEditor
          : () => {
              setAdding(false);
              focusGrid();
            }
      }
      onMore={(draft, repeat) => {
        if (initial) {
          setEditing(null);
          onEdit({ ...initial, ...draft });
        } else {
          setAdding(false);
          onAddDialog?.(draft, repeat);
        }
      }}
    />
  );
  // The one expense selected, when money can come back for it (the bar's Reimburse…).
  const chosenExpense = useMemo(() => {
    if (chosen.length !== 1) return null;
    const tx = existing.get(chosen[0]);
    return tx && reimbursable(budget, tx) ? tx : null;
  }, [chosen, existing, budget.accounts]);
  /** How a reimbursement names the expense it pays back: its payee, or without one its date and
   * amount; null once it's gone. */
  const payeeOf = (expense: string) => {
    const tx = existing.get(expense);
    return tx ? tx.payee || `${formatDate(tx.date)} · ${money(tx.amount)}` : null;
  };
  /** Opens the expense a reimbursement pays back, in its own account's register. */
  const openExpense = (expense: string) => {
    const tx = budget.transactions.find((x) => x.id === expense);
    if (tx && onOpenTransfer) onOpenTransfer(tx.accountId, tx.id);
  };
  // Beside the category: what has come back for an expense (opens Reimburse), or that a deposit
  // is money back for one (opens that).
  const reimbursePill = (r: Row) => {
    if (readOnly) return null;
    if (r.reimbursed) {
      const { full, reimbursed, spent } = r.reimbursed;
      return (
        <button
          type="button"
          className={`reimburse-pill${full ? "" : " part"}`}
          title={t("{reimbursed} of {spent} reimbursed", { reimbursed: money(reimbursed), spent: money(spent) })}
          aria-label={t("{reimbursed} of {spent} reimbursed", { reimbursed: money(reimbursed), spent: money(spent) })}
          onClick={(e) => {
            e.stopPropagation();
            setReimbursing(r.t.id);
          }}
          onDoubleClick={(e) => e.stopPropagation()}
        >
          <HandCoins size={12} aria-hidden />
          {/* The words where there's room for them beside the category; else the amount, or the icon. */}
          <span className="pill-long">{full ? t("Reimbursed") : t("{amount} reimbursed", { amount: money(reimbursed) })}</span>
          {!full && <span className="pill-short">{money(reimbursed)}</span>}
        </button>
      );
    }
    if (!r.pays.length) return null;
    const payee = payeeOf(r.pays[0]);
    const title = payee === null ? t("Reimbursement") : t("Reimbursement for {payee}", { payee });
    return (
      <button
        type="button"
        className="reimburse-pill"
        title={title}
        aria-label={title}
        disabled={payee === null || !onOpenTransfer}
        onClick={(e) => {
          e.stopPropagation();
          openExpense(r.pays[0]);
        }}
        onDoubleClick={(e) => e.stopPropagation()}
      >
        <HandCoins size={12} aria-hidden />
        <span className="pill-long">{t("Reimbursement")}</span>
      </button>
    );
  };
  const bulkBar = (
    <BulkBar
      key="bulk"
      budget={budget}
      count={chosen.length}
      totals={chosenTotals}
      needsApproval={needsApproval}
      available={available}
      onRun={(operation, value, message, subcategoryId) => void run(operation, value, message, subcategoryId)}
      subcategories={chosenCarry}
      onDelete={() => void remove(chosen)}
      onClear={() => setSelected(new Set())}
      onAsk={onAsk && (() => onAsk(chosen))}
      onReimburse={chosenExpense ? () => setReimbursing(chosenExpense.id) : undefined}
    />
  );
  // A change to the transactions or schedules (one entered, skipped, added, deleted or saved from
  // the editor) moves rows: they glide to their new places. Another account, filter or order
  // just shows its rows.
  const seen = useRef({ transactions: budget.transactions, schedules: budget.schedules, filters, sort, accountId });
  const edited =
    (seen.current.transactions !== budget.transactions || seen.current.schedules !== budget.schedules) &&
    seen.current.filters === filters &&
    seen.current.sort === sort &&
    seen.current.accountId === accountId;
  useFlip(scroller, edited);
  // What was on screen, once it is (a render can run twice before it shows).
  useLayoutEffect(() => {
    seen.current = { transactions: budget.transactions, schedules: budget.schedules, filters, sort, accountId };
  });
  // When the selection ends, the bar as it last was drops away rather than vanishing.
  // Bulk actions wait while the matches are read again after an edit.
  const barShown = useExit(chosen.length > 0 && !stale);
  const lastBar = useRef<typeof bulkBar | null>(null);
  if (chosen.length && !stale) lastBar.current = bulkBar;
  return (
    <section
      className={`register${all ? " all" : ""}${chosen.length ? " has-selection" : ""}${showMemo ? "" : " no-memo"}${showFlag ? "" : " no-flag"}${compact ? " compact" : ""}${!all && !shownColumns.includes("balance") ? " no-balance" : ""}`}
      style={{ "--cols": cols, "--select": `${minOf("select", compact)}px` } as CSSProperties}
    >
      <div className="register-pinned" ref={pinned.ref}>
        {lead}
        <RegisterToolbar
          budget={budget}
          filters={filters}
          onChange={change}
          earliest={earliest}
          count={ids.length}
          receivingRows={receivingRows}
          pending={stale || finding}
          unknown={finding}
          // Search's list and what it said about it go together.
          scope={scope ? { onClear: () => (setScope(null), setNotice(null)) } : undefined}
          exportable={!stale}
          canAdd={canAdd}
          onAdd={add}
          onImport={onImport}
          onSync={onSync}
          onExport={() => void exportListed()}
          upcoming={upcoming.length}
          onApproveAll={waiting.length ? approveAll : undefined}
          onSchedules={() => setSchedulesOpen(true)}
          showUpcoming={showUpcoming}
          onShowUpcoming={setShowUpcoming}
          notice={notice}
          views={views !== undefined && (
            <SavedViewsButton
              scope={views}
              budget={budget}
              state={{ account: accountId, text: filters.text, terms: filters.terms, range: filters.range, order: sort }}
              savable={!filters.reportQuery}
              refusal={scope ? t("A view keeps filters, not a list of transactions from search.") : undefined}
              opened={initialFilter?.view?.id}
              elsewhere={!!onOpenView}
              onApply={(id, state) => {
                if (state.account !== accountId) {
                  onOpenView?.(state.account, { view: { id, state } });
                  return;
                }
                // A view opens whole, as from another account: not within search's list, which a
                // report's transactions aren't either (emptyFilters).
                setScope(null);
                setNotice(null);
                setFilters({ ...emptyFilters(), text: state.text, terms: state.terms, range: state.range });
                setSort(state.order as Sort);
              }}
            />
          )}
        />
        {onNeedsCategory && (
          <SuggestedNotice budget={budget} wanted={all && !readOnly && filters.terms.some((term) => term.field === "categorization")} onOpen={onNeedsCategory} />
        )}
      </div>
      {/* The scroll area runs from the top of the page to the window's edge, under the pinned
          balances and toolbar, so its scrollbar runs the page's full height outside the table. */}
      <div
        className={`register-scroll${keyed ? " keyed" : ""}`}
        ref={scroller}
        onPointerDown={() => setKeyed(false)}
        tabIndex={0}
        aria-activedescendant={cursor && position.has(cursor) ? `reg-${cursor}` : undefined}
        onKeyDown={keys}
        onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
      >
      <div
        className="register-table"
        style={{ minWidth }}
        role="grid"
        aria-label={t("Transactions")}
        aria-rowcount={items.length + 1}
        aria-multiselectable
      >
        <div className="reg-row reg-head" role="row">
          <span
            role="columnheader"
            className="select-cell"
            onClick={(e) => {
              if (!(e.target as HTMLElement).closest("input")) setSelected(new Set(allChosen ? [] : ids));
            }}
          >
            <input
              type="checkbox"
              aria-label={t("Select all filtered transactions")}
              checked={allChosen}
              ref={(el) => {
                if (el) el.indeterminate = someChosen && !allChosen;
              }}
              onChange={() => setSelected(new Set(allChosen ? [] : ids))}
            />
          </span>
          {header("flag", t("Flag"), "flag-cell icon-col", true, <FlagIcon size={13} />)}
          {header("date", t("Date"))}
          {header("payee", t("Payee"))}
          {all && header("account", t("Account"))}
          {header("category", t("Category"))}
          {header("memo", t("Memo"), "memo", false)}
          {header("outflow", t("Outflow"), "num")}
          {header("inflow", t("Inflow"), "num")}
          {!all && (
            <span
              role="columnheader"
              className="num balance"
              title={showBalance ? undefined : t("Running balances show when sorted by date")}
            >
              {showBalance ? t("Balance") : ""}
              {columns.grip("balance", t("Balance"))}
            </span>
          )}
          <span role="columnheader" className="icon-col" title={t("Cleared")}>
            <span className="col-icon" aria-hidden>
              <CircleCheck size={14} />
            </span>
            <span className="col-label">{t("Cleared")}</span>
            {columns.grip("cleared", t("Cleared"))}
          </span>
        </div>
        {adding && editor()}
          <div ref={rowsStart} style={{ height: topOf(start) }} aria-hidden />
          {items.slice(start, end).map((item) => {
            if (item.kind === "schedules") {
              const paused = matchingUpcoming.filter((u) => u.s.paused).length;
              return (
                <div key={item.key} role="row" className="reg-row schedules-head">
                  <span role="cell" aria-colspan={shownColumns.length}>
                    <button
                      className="schedules-toggle"
                      aria-expanded={showUpcoming}
                      onClick={() => setShowUpcoming(!showUpcoming)}
                    >
                      {showUpcoming ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                      {t("Scheduled")}
                      <span className="schedules-count">{matchingUpcoming.length}</span>
                    </button>
                    {paused > 0 && <span className="schedules-note">{tn(paused, "{count} paused", "{count} paused")}</span>}
                    <span className="spacer" />
                    {(dueSoon.out > 0 || dueSoon.in > 0) && (
                      <span className="schedules-note" title={t("Due in 30 days")}>
                        {t("Next 30 days")}
                        {dueSoon.out > 0 && <strong>{t("{amount} out", { amount: money(dueSoon.out) })}</strong>}
                        {dueSoon.in > 0 && <strong className="positive">{t("{amount} in", { amount: money(dueSoon.in) })}</strong>}
                      </span>
                    )}
                  </span>
                </div>
              );
            }
            if (item.kind === "upcoming") {
              const u = item.u;
              const often = t(frequencies[u.s.frequency] ?? u.s.frequency);
              return (
                <div
                  key={item.key}
                  data-flip={item.key}
                  role="row"
                  className={`reg-row upcoming${u.s.paused ? " paused" : ""}`}
                  title={u.s.paused ? t("Scheduled · {often} · Paused", { often }) : t("Scheduled · {often}", { often })}
                  onDoubleClick={(e) => {
                    if (!(e.target as HTMLElement).closest("button")) onEditSchedule?.(u.s);
                  }}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setScheduleMenu({ id: u.s.id, x: e.clientX, y: e.clientY });
                  }}
                >
                  <span role="cell">
                    <button
                      className="schedule-menu-button"
                      aria-label={t("Schedule options: {payee}", { payee: u.payee })}
                      title={t("Schedule options")}
                      onClick={(e) => {
                        const box = e.currentTarget.getBoundingClientRect();
                        setScheduleMenu({ id: u.s.id, x: startEdge(box), y: box.bottom + 2 });
                      }}
                    >
                      <CalendarClock size={13} aria-hidden />
                    </button>
                  </span>
                  <span role="cell" className="flag-cell icon-col">
                    {u.s.transaction.flag && (
                      <FlagTag flag={u.s.transaction.flag} name={flagName(u.s.transaction.flag, budget)} />
                    )}
                  </span>
                  <span role="cell" className="date">
                    {formatDate(u.date)}
                  </span>
                  <span role="cell" title={u.transfer?.label ?? u.payee} className={u.transfer ? "transfer-payee" : undefined}>
                    {u.transfer ? <TransferPayee view={u.transfer} /> : u.payee}
                  </span>
                  {all && (
                    <span role="cell" title={u.account}>
                      {u.account}
                    </span>
                  )}
                  <span role="cell" title={u.category} className={u.noCategory ? "transfer-note" : undefined}>
                    {u.category}
                  </span>
                  {/* How often it repeats leads the memo cell, which is empty on most schedules. */}
                  <span role="cell" className="memo" title={[often, u.s.paused && t("Paused"), u.memo].filter(Boolean).join(" · ")}>
                    {u.s.paused && <span className="repeat-label paused-label">{t("Paused")}</span>}
                    <span className="repeat-label">{often}</span>
                    {u.memo}
                  </span>
                  <span role="cell" className="num">
                    {u.amount < 0 ? money(-u.amount) : ""}
                  </span>
                  <span role="cell" className="num">
                    {u.amount > 0 ? money(u.amount) : ""}
                  </span>
                  {!all && <span role="cell" className="balance" />}
                  {/* Enter posts this occurrence now, dated today; Skip moves the schedule on to
                      its next date without posting. Either way the schedule carries on. */}
                  <span role="cell" className="upcoming-actions icon-col">
                    <span className="schedule-actions">
                      <button
                        className="row-action"
                        onClick={() => void schedule(u, false)}
                        title={t("Enter now: adds it to the register dated today")}
                      >
                        <CornerDownLeft size={14} aria-hidden />
                        <span className="action-label">{t("Enter")}</span>
                      </button>
                      <button
                        className="row-action"
                        onClick={() => void schedule(u, true)}
                        title={t("Skip {date}: the schedule moves on to its next date", { date: formatDate(u.date) })}
                      >
                        <SkipForward size={13} aria-hidden />
                        <span className="action-label">{t("Skip")}</span>
                      </button>
                    </span>
                  </span>
                </div>
              );
            }
            if (item.kind === "opening")
              return (
                <div
                  key={item.key}
                  role="row"
                  className="reg-row opening"
                  title={t("The account's balance when it was added, before any transaction here. Change it from Edit account.")}
                >
                  <span role="cell" />
                  <span role="cell" className="flag-cell" />
                  <span role="cell" className="date" />
                  <span role="cell">{t("Starting balance")}</span>
                  <span role="cell">{openingNote}</span>
                  <span role="cell" className="memo" />
                  <span role="cell" className="num">
                    {item.amount < 0 ? money(-item.amount) : ""}
                  </span>
                  <span role="cell" className="num positive">
                    {item.amount > 0 ? money(item.amount) : ""}
                  </span>
                  <span role="cell" className={`num balance ${item.amount < 0 ? "negative" : ""}`}>
                    {showBalance ? money(item.amount) : ""}
                  </span>
                  <span role="cell" />
                </div>
              );
            if (item.kind === "split") {
              const s = item.s;
              const uncategorized = needsCategory(item.r.t, s);
              const name = s.transferAccountId
                ? t("Transfer: {account}", { account: accountNames.get(s.transferAccountId) ?? "" })
                : uncategorized
                  ? t(NEEDS_CATEGORY)
                  : (lineName(item.r.t, s) ?? noCategory(lineBudgetAmount(item.r.t, s, onBudget)));
              return (
                <div key={item.key} data-flip={item.key} role="row" className={`reg-row split-line${litLine(item.r.key, item.r.t.id, item.part) ? " matched" : ""}`}>
                  <span role="cell" />
                  <span role="cell" className="flag-cell" />
                  <span role="cell" />
                  <span role="cell" className="muted" title={s.payee ?? ""}>
                    {s.payee ?? ""}
                  </span>
                  {all && <span role="cell" />}
                  <span role="cell" title={name} className={uncategorized ? "needs-category" : undefined}>
                    {uncategorized ? <NeedsCategory /> : name}
                  </span>
                  <span role="cell" className="memo muted" title={s.memo ?? ""}>
                    {s.memo ?? ""}
                  </span>
                  <span role="cell" className="num">
                    {s.amount < 0 ? money(-s.amount) : ""}
                  </span>
                  <span role="cell" className="num positive">
                    {s.amount > 0 ? money(s.amount) : ""}
                  </span>
                  {!all && <span role="cell" className="balance" />}
                  <span role="cell" />
                </div>
              );
            }
            const r = describe(item.r);
            const tx = r.t;
            if (editing?.key === r.key) return editor(tx, editing.focus, r.reverse);
            const picked = isChosen(tx.id);
            const split = !r.reverse && tx.splits.length > 1;
            // Dated after today: it hasn't happened yet, so it reads quieter.
            const future = tx.date > today();
            return (
              <div
                key={r.key}
                id={`reg-${r.key}`}
                data-flip={r.key}
                role="row"
                aria-selected={picked}
                className={`reg-row${picked ? " selected" : ""}${inspected?.key === r.key ? " inspected" : ""}${cursor === r.key ? " cursor" : ""}${tx.approved === false ? " unapproved" : ""}${future ? " future" : ""}`}
                onClick={rowClick(r)}
                onDoubleClick={(e) => {
                  const target = e.target as HTMLElement;
                  if (!target.closest("button,input,.select-cell")) startEdit(r, fieldOf(target));
                }}
                onContextMenu={(e) => {
                  e.preventDefault();
                  if (!isChosen(tx.id)) {
                    setSelected(new Set([tx.id]));
                    anchor.current = r.key;
                  }
                  setCursor(r.key);
                  setRowMenu({ key: r.key, x: e.clientX, y: e.clientY });
                }}
              >
                <span role="cell" className="select-cell">
                  <input
                    type="checkbox"
                    aria-label={t("Select {payee} {date}", { payee: r.payee, date: tx.date })}
                    checked={picked}
                    onChange={(e) => check(r, (e.nativeEvent as globalThis.MouseEvent).shiftKey)}
                  />
                  {/* In the margin beside the row (.reg-row .approve). */}
                  {approveButton(r)}
                </span>
                {r.flag && <i className="flag-bar" data-flag={r.flag} title={t("{name} flag", { name: flagName(r.flag, budget) })} aria-hidden />}
                <span role="cell" className="flag-cell icon-col">
                  <button
                    className={`flag-pick${r.flag ? "" : " empty"}`}
                    aria-label={
                      r.flag
                        ? t("{name} flag: change", { name: flagName(r.flag, budget) })
                        : t("Flag {payee} {date}", { payee: r.payee, date: tx.date })
                    }
                    title={r.flag ? t("{name} flag", { name: flagName(r.flag, budget) }) : t("Add a flag")}
                    onClick={(e) => {
                      const box = e.currentTarget.getBoundingClientRect();
                      setFlagMenu({ key: r.key, x: startEdge(box), y: box.bottom + 2 });
                    }}
                  >
                    {r.flag ? <FlagTag flag={r.flag} name={flagName(r.flag, budget)} /> : <FlagIcon size={11} outline />}
                  </button>
                </span>
                <span role="cell" className="date" data-field="Date" title={future ? t("Dated in the future") : undefined}>
                  {r.flag && <span className="sr-only">{t("{name} flag, ", { name: flagName(r.flag, budget) })}</span>}
                  {formatDate(tx.date)}
                </span>
                <span role="cell" data-field="Payee" title={r.transfer?.label ?? r.payee} className={r.transfer ? "transfer-payee" : undefined}>
                  {r.transfer ? (
                    <TransferPayee
                      view={r.transfer}
                      onOpen={onOpenTransfer && (() => onOpenTransfer(r.transfer!.account, tx.id))}
                    />
                  ) : (
                    r.payee
                  )}
                </span>
                {all && (
                  <span role="cell" className="muted" title={r.account}>
                    {r.account}
                  </span>
                )}
                <span
                  role="cell"
                  data-field="Category"
                  title={r.category}
                  className={`${r.noCategory ? "transfer-note" : r.uncategorized ? "needs-category" : ""}${r.reimbursed || r.pays.length ? " with-pill" : ""}`.trim() || undefined}
                >
                  {split ? (
                    <button
                      className="split-toggle"
                      aria-expanded={expanded.has(r.key)}
                      onClick={() =>
                        setExpanded((x) => {
                          const next = new Set(x);
                          if (next.has(r.key)) next.delete(r.key);
                          else next.add(r.key);
                          return next;
                        })
                      }
                    >
                      {expanded.has(r.key) ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                      {r.category}
                    </button>
                  ) : r.uncategorized ? (
                    <NeedsCategory />
                  ) : r.reimbursed || r.pays.length ? (
                    <span className="cell-text">{r.category}</span>
                  ) : (
                    r.category
                  )}
                  {reimbursePill(r)}
                </span>
                <span role="cell" className="memo muted" data-field="Memo" title={r.memo}>
                  {r.memo}
                </span>
                <span role="cell" className="num" data-field="Outflow">
                  {r.amount < 0 ? money(-r.amount) : ""}
                </span>
                <span role="cell" className="num positive" data-field="Inflow">
                  {r.amount > 0 ? money(r.amount) : ""}
                </span>
                {!all && (
                  <span role="cell" className={`num balance ${r.balance < 0 ? "negative" : ""}`}>
                    {showBalance ? money(r.balance) : ""}
                  </span>
                )}
                <span role="cell" className="status-cell icon-col">
                  {clearButton(r)}
                </span>
              </div>
            );
          })}
          <div
            style={{ height: Math.max(0, topOf(items.length) - topOf(end)) }}
            aria-hidden
          />
          {adding ? null : empty ? (
            <div className="register-empty">
              <h3>{t("No transactions yet")}</h3>
              <p>
                {all
                  ? t("Add a transaction, or open an account to import a file from your bank.")
                  : t("Add a transaction, or import a file from your bank.")}
              </p>
              <div className="button-row">
                <button className="primary" disabled={!canAdd} onClick={add}>
                  {t("Add transaction")}
                </button>
                {onImport && (
                  <button className="secondary" onClick={onImport}>
                    {t("Import file")}
                  </button>
                )}
              </div>
            </div>
          ) : (
            !items.length && (!finding || slowFinding) && (
              <div className="register-empty">
                {finding ? (
                  <SlowSpinner>{t("Finding matching transactions…")}</SlowSpinner>
                ) : (
                  <h3>{t("No transactions match these filters.")}</h3>
                )}
                {(anyFilter(filters) || scope) && (
                  <button className="secondary" onClick={() => (setScope(null), setNotice(null), setFilters(emptyFilters()))}>
                    {t("Clear filters")}
                  </button>
                )}
              </div>
            )
          )}
        </div>
      </div>
      {schedulesOpen && (
        <SchedulesModal
          title={all ? t("Scheduled transactions") : t("Scheduled · {account}", { account: accountNames.get(accountId) ?? "" })}
          items={upcoming}
          figures={scheduled}
          ready={!!scheduled && (readOnly || repeating)}
          showAccount={all}
          close={() => setSchedulesOpen(false)}
          onEdit={onEditSchedule}
          onEnter={(u) => void schedule(u, false)}
          onSkip={(u) => void schedule(u, true)}
          onPause={pauseSchedule}
          onDelete={deleteSchedule}
          found={!readOnly && <RepeatingPayments budget={budget} accountId={all ? undefined : accountId} onSchedule={(start) => setScheduleEditor({ start })} />}
        />
      )}
      {scheduleEditor && (
        <ScheduleDialog
          budget={budget}
          schedule={scheduleEditor.schedule}
          start={scheduleEditor.start}
          defaultAccount={all ? undefined : accountId}
          save={(s) => storeSchedule(s, !scheduleEditor.schedule)}
          close={() => setScheduleEditor(null)}
          onCreateCategory={categories.create}
        />
      )}
      {!readOnly && scheduleMenu &&
        (() => {
          const u = upcoming.find((x) => x.s.id === scheduleMenu.id);
          if (!u) return null;
          const items: MenuItem[] = [
            { label: t("Enter now"), icon: <CornerDownLeft size={14} />, onSelect: () => void schedule(u, false) },
            { label: t("Skip {date}", { date: formatDate(u.date) }), icon: <SkipForward size={14} />, onSelect: () => void schedule(u, true) },
            u.s.paused
              ? { label: t("Resume"), icon: <Play size={14} />, onSelect: () => pauseSchedule(u.s, false) }
              : { label: t("Pause"), icon: <Pause size={14} />, onSelect: () => pauseSchedule(u.s, true) },
            "separator",
            { label: t("Delete schedule"), icon: <Trash2 size={14} />, danger: true, onSelect: () => deleteSchedule(u) },
          ];
          if (onEditSchedule)
            items.unshift({ label: t("Edit schedule…"), icon: <Pencil size={14} />, onSelect: () => onEditSchedule(u.s) });
          return (
            <Menu
              open
              onClose={() => setScheduleMenu(null)}
              anchor={{ x: scheduleMenu.x, y: scheduleMenu.y }}
              label={t("Schedule for {payee}", { payee: u.payee })}
              items={items}
            />
          );
        })()}
      {!readOnly && flagMenu &&
        (() => {
          const entry = entries.find((x) => x.key === flagMenu.key);
          if (!entry) return null;
          const r = describe(entry);
          const set = (flag: string | null) =>
            edit((b) => {
              const row = b.transactions.find((x) => x.id === r.t.id);
              if (!row) return;
              // A transfer seen from its other account carries that side's flag.
              if (r.reverse) {
                const side = r.part !== undefined ? row.splits[r.part] : row;
                side.transferSource = { ...(side.transferSource ?? {}), flag_color: flag };
              } else row.flag = flag;
            });
          return (
            <Menu
              open
              onClose={() => setFlagMenu(null)}
              anchor={{ x: flagMenu.x, y: flagMenu.y }}
              label={t("Flag")}
              items={[
                ...flagsOf(budget).map(([flag, name]) => ({
                  label: name,
                  icon: <FlagIcon flag={flag} size={11} />,
                  hint: r.flag === flag ? "✓" : undefined,
                  onSelect: () => set(flag),
                })),
                "separator" as const,
                { label: t("No flag"), disabled: !r.flag, onSelect: () => set(null) },
                { label: t("Name the flags…"), onSelect: () => setNamingFlags(true) },
              ]}
            />
          );
        })()}
      {!readOnly && rowMenu &&
        (() => {
          const entry = entries.find((x) => x.key === rowMenu.key);
          if (!entry) return null;
          const r = describe(entry);
          const tx = r.t;
          const items: MenuItem[] = [{ label: t("Edit"), icon: <Pencil size={14} />, hint: "Enter", onSelect: () => startEdit(r) }];
          if (!r.reverse && reimbursable(budget, tx))
            items.push({ label: t("Reimburse…"), icon: <HandCoins size={14} />, onSelect: () => setReimbursing(tx.id) });
          // A planned loan payment's lines change shape only in the payment-lines review (brief 06).
          const paidLoan = plannedLoanPaid(budget, tx);
          if (paidLoan && loanActions?.reshape)
            items.push({ label: t("Review payment lines…"), icon: <Landmark size={14} />, onSelect: () => loanActions.reshape!(tx.id, paidLoan) });
          for (const expense of r.pays) {
            const payee = payeeOf(expense);
            if (payee !== null && onOpenTransfer)
              items.push({ label: t("Go to {payee}", { payee }), icon: <CornerDownLeft size={14} />, onSelect: () => openExpense(expense) });
          }
          items.push(
            "separator",
            { label: t("Duplicate"), icon: <Copy size={14} />, hint: keyLabel("Ctrl+D"), onSelect: () => void run("duplicate", "", t("Duplicated {transactions}.", { transactions: tn(chosen.length || 1, "{count} transaction", "{count} transactions", { count: formatCount(chosen.length || 1) }) })) },
            { label: chosen.length > 1 ? t("Delete selected") : t("Delete"), icon: <Trash2 size={14} />, hint: "Del", danger: true, onSelect: () => void remove(chosen.length ? chosen : [tx.id]) },
          );
          return (
            <Menu
              open
              onClose={() => setRowMenu(null)}
              anchor={{ x: rowMenu.x, y: rowMenu.y }}
              label={t("Transaction: {payee}", { payee: r.payee })}
              items={items}
            />
          );
        })()}
      {reimbursing &&
        (() => {
          const expense = budget.transactions.find((x) => x.id === reimbursing);
          if (!expense) return null;
          return (
            <ReimburseForm
              budget={budget}
              expense={expense}
              load={(signal) => api.reimbursement(budget, expense.id, signal)}
              preview={(request) => api.reimbursementPreview(budget, request)}
              record={async (request) => {
                await transform([step("reimburse", request)]);
                setReimbursing(null);
                const amount = money(request.amount);
                undoable(expense.payee ? t("Recorded {amount} back for {payee}.", { amount, payee: expense.payee }) : t("Recorded {amount} back.", { amount }));
              }}
              reverse={async (transactionId, deleteTransaction) => {
                await transform([step("unreimburse", { transactionId, expenseId: expense.id, deleteTransaction })]);
                undoable(deleteTransaction ? t("Transaction deleted.") : t("Unlinked the reimbursement."));
              }}
              close={() => setReimbursing(null)}
            />
          );
        })()}
      {namingFlags && (
        <FlagNamesDialog
          budget={budget}
          close={() => setNamingFlags(false)}
          save={(flagNames) => void transform([workflow({ type: "setBudgetSettings", flagNames })]).catch(fail)}
        />
      )}
      {!readOnly && barShown && (chosen.length > 0 && !stale ? bulkBar : lastBar.current && cloneElement(lastBar.current, { leaving: true }))}
      {categories.dialog}
    </section>
  );
}
