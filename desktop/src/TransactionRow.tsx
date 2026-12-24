import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { flushSync } from "react-dom";
import { Lock, MoreHorizontal, Plus, Repeat, Split as SplitIcon, X } from "lucide-react";
import { CategoryPicker, DateInput, PayeeInput, READY_TO_ASSIGN, growFrom, transferPayee } from "./ui";
import { editableAmount, errorText, evaluateAmount, flowAmountChange, money } from "./format";
import { id, scheduledAhead, today, type Budget, type Split, type Status, type Transaction } from "./types";
import { getPref } from "./prefs";
import { uncategorizedTest } from "./uncategorized";
import { frequencies } from "./Planning";
import { payeeHabits } from "./payees";
import {
  collapsed,
  committed,
  contextOf,
  handChoice,
  keepingCleared,
  lookupKey,
  opening,
  passes,
  picked,
  reevaluated,
  reset as freshChoice,
  saving as savedChoice,
  typed,
  type CategoryChoice,
} from "./payeeChoice";
import { usePayeeChoices } from "./usePayeeChoices";
import { publishEditorChoice, purchaseDraft } from "./editorCheckpoint";
import { keyLabel, os } from "./platform";
import { msg, t, tn } from "./i18n";
import { useAccountView } from "./accountView";
import { childToSave, subcategoryIndex } from "./categories";
import { PrivateAmountInput, useMasked } from "./ui/privacy";
import { MASK } from "./privacy";

/** The flags and their colors' names (translate a name with t() when showing it). */
export const FLAGS: [string, string][] = [
  ["red", msg("Red")],
  ["orange", msg("Orange")],
  ["yellow", msg("Yellow")],
  ["green", msg("Green")],
  ["blue", msg("Blue")],
  ["purple", msg("Purple")],
];
/** A flag's name: what this budget calls it, or its color in the language in use. */
export const flagName = (flag: string, b?: Pick<Budget, "flagNames"> | null) =>
  b?.flagNames?.[flag]?.trim() || t(FLAGS.find(([f]) => f === flag)?.[1] ?? flag);
/** The flags in order, each with this budget's name for it. */
export const flagsOf = (b?: Pick<Budget, "flagNames"> | null): [string, string][] =>
  FLAGS.map(([f]) => [f, flagName(f, b)]);
/**
 * A flag drawn in its color: a banner with a notched tail, a third wider than it is tall (`size`
 * is its height). Without a flag it takes the text's color. `outline` draws its edge only, for
 * "no flag yet" and the Flag heading.
 */
export const FlagIcon = ({ flag, size = 12, outline = false }: { flag?: string; size?: number; outline?: boolean }) => (
  <svg
    className="flag-icon"
    data-flag={flag}
    width={Math.round((size * 4) / 3)}
    height={size}
    viewBox={outline ? "-0.5 -0.5 17 13" : "0 0 16 12"}
    aria-hidden
  >
    <path
      d="M.75 2.25A2 2 0 0 1 2.75.25h11.9a.75.75 0 0 1 .62 1.17L12.35 6l2.92 4.58a.75.75 0 0 1-.62 1.17H2.75a2 2 0 0 1-2-2z"
      fill={outline ? "none" : "currentColor"}
      stroke={outline ? "currentColor" : undefined}
      strokeWidth={outline ? 1.4 : undefined}
      strokeLinejoin="round"
    />
  </svg>
);
/** A flag as a label tinted in its color, with its name. */
export const FlagTag = ({ flag, name }: { flag: string; name: string }) => (
  <span className="flag-tag" data-flag={flag}>
    <FlagIcon flag={flag} size={11} />
    <span>{name}</span>
  </span>
);

/**
 * A transaction's cleared state: a dashed ring while uncleared, a solid check once cleared, a
 * lock once reconciled. Drawn as SVG so it sits exactly in the middle at any size.
 */
export function ClearedMark({ status }: { status: Status }) {
  if (status === "reconciled")
    return (
      <span className="status-icon reconciled" aria-hidden>
        <Lock size={10} strokeWidth={2.5} />
      </span>
    );
  return (
    <svg className={`status-icon ${status}`} viewBox="0 0 18 18" width={18} height={18} aria-hidden>
      {status === "cleared" ? <circle cx="9" cy="9" r="8" className="disc" /> : <circle cx="9" cy="9" r="7.25" className="ring" />}
      <path d="M5.6 9.3l2.2 2.2 4.6-4.8" className="tick" />
    </svg>
  );
}

/**
 * Whether a register row can be edited in place: ordinary transactions and splits, and
 * transfers (from either side) with at most one category. Split lines that are themselves
 * transfers still need the full dialog.
 */
export const inlineEditable = (t: Transaction, reverse = false, part?: number) => {
  if (part !== undefined || t.splits.some((s) => s.transferAccountId)) return false;
  if (t.transferAccountId) return t.splits.length <= 1;
  return !reverse;
};
/** New transactions start cleared or not, as set in Settings › Transactions. */
const newStatus = (): Status => (getPref("newCleared") ? "cleared" : "uncleared");
const cents = (n: number) => (n === 0 ? "" : editableAmount(Math.abs(n)));
/** The editor's fields, by the label of their input. */
export type EditorField = "Date" | "Payee" | "Category" | "Memo" | "Outflow" | "Inflow";
/** A split line being edited. `from` is the saved line it came from, whose other fields it keeps
 * (its id, what it pays back, its bank ids): removing or adding a line mustn't hand them to
 * another, and a new line starts with none. `key` names its row whatever its place. */
type Line = {
  key: string;
  categoryId: string | null;
  /** The line's subcategory: chosen with its category, and the saved line's own until changed. */
  subcategoryId: string | null;
  memo: string;
  outflow: string;
  inflow: string;
  from?: Partial<Split>;
};
/** A saved line for editing. With no category it opens on Unassigned, unless it still `needs` one. */
const lineOf = (s: Split, needs: boolean): Line => ({
  key: id(),
  categoryId: s.categoryId ?? (needs ? null : READY_TO_ASSIGN),
  subcategoryId: typeof s.subcategoryId === "string" ? s.subcategoryId : null,
  memo: s.memo ?? "",
  outflow: s.amount < 0 ? cents(s.amount) : "",
  inflow: s.amount > 0 ? cents(s.amount) : "",
  from: s,
});
const newLine = (): Line => ({ key: id(), categoryId: null, subcategoryId: null, memo: "", outflow: "", inflow: "" });
const amountOf = (l: { outflow: string; inflow: string }) => evaluateAmount(l.inflow) - evaluateAmount(l.outflow);
/** Money in (an inflow typed, no outflow): its "no category" is income for Unassigned. */
const isIncome = (l: { outflow: string; inflow: string }) => !!l.inflow.trim() && !l.outflow.trim();
/** The picker's Unassigned, as the register says it: income goes to it. Spending isn't offered it,
 * as YNAB steers spending to a category; one already taken from it (a YNAB import, a deleted
 * category) still shows as that until it's given a category. */
export const INCOME = msg("To Unassigned");
export const FROM_UNASSIGNED = msg("From Unassigned");
const safeAmount = (l: { outflow: string; inflow: string }) => {
  try {
    return amountOf(l);
  } catch {
    return NaN;
  }
};
/** The fields Tab goes on from by the payee's habits, in order ("Another" and "Save" are the
 * Save & add another and Save buttons). */
const STOPS = ["Payee", "Account", "Category", "Memo", "Outflow", "Inflow", "Cleared", "Another", "Save"];
/** The fields ← and → move between, in the row's order. */
const ACROSS = ["Date", "Payee", "Account", "Category", "Memo", "Outflow", "Inflow", "Cleared"];
/** The C key, whatever the keyboard layout writes on it: its letter, or where a layout has none
 * there (Arabic), the key itself. */
const isC = (e: KeyboardEvent) => e.key.toLowerCase() === "c" || (e.code === "KeyC" && !/^[a-z]$/i.test(e.key));
const mac = os === "macos";
/** Clears the transaction from any field: Alt+C, or ⌃C on a Mac, where ⌥C types ç. */
const clearKey = (e: KeyboardEvent) =>
  isC(e) && !e.metaKey && !e.shiftKey && (mac ? e.ctrlKey && !e.altKey : e.altKey && !e.ctrlKey);
const CLEAR_KEY = mac ? "⌃C" : "Alt+C";
/** A saved line's fields without its subcategory, for a line that can't carry one any more. */
const withoutChild = ({ subcategoryId: _, ...rest }: Partial<Split>): Partial<Split> => rest;
/** Right to left, as the nearest `dir` says (the window's, in Arabic). */
const rtl = (el: Element | null) => el?.closest("[dir]")?.getAttribute("dir") === "rtl";

/**
 * The register's add/edit row. Enter saves, Escape cancels, Tab moves through the fields.
 * Choosing a payee fills in the category last used with it; choosing "Transfer: <account>"
 * makes it a transfer. "Split" divides it into lines that must add up to the total.
 * On a new row, Tab skips the memo and what the payee doesn't usually need (a category it fills
 * in, the other way from its money), and its last amount is suggested; Shift+Tab still steps
 * back through every field, and ← → move to the next field at the end of one's text. Once a
 * transaction is saved with Save & add another, Enter keeps adding them until Escape. Alt+C
 * clears it from any field.
 */
export function TransactionEditor({
  budget,
  accountId,
  initial,
  reverse = false,
  available,
  focus,
  onSave,
  onCancel,
  onMore,
  onLines,
  onCreateCategory,
  openFrom = 0,
}: {
  /** How tall it opens from: the row it replaces, or nothing for a new one. */
  openFrom?: number;
  budget: Budget;
  /** The register's account, or "all" to choose one per transaction. */
  accountId: string;
  initial?: Transaction;
  /** `initial` is a transfer seen from its receiving account (this register's). */
  reverse?: boolean;
  available?: Map<string, number>;
  /** The field to start in; new rows start at Payee, edits at Date. */
  focus?: EditorField;
  /** `repeat` is a schedule frequency, when a new transaction is to repeat (saveTransaction). */
  onSave: (t: Transaction, repeat?: string) => Promise<void>;
  onCancel: () => void;
  /** Opens the full dialog with the transaction and any repeat chosen for a new draft. */
  onMore: (draft: Transaction, repeat?: string) => void;
  /** Reports how many split lines are showing, so the register can size the row. */
  onLines?: (count: number) => void;
  /** Creates a category named in a category field; resolves to its id, or null if cancelled. */
  onCreateCategory?: (name: string) => Promise<string | null>;
}) {
  const all = accountId === "all";
  const accounts = budget.accounts.filter((a) => !a.archived || a.id === initial?.accountId);
  const names = useMemo(() => new Map(budget.accounts.map((a) => [a.id, a.name])), [budget.accounts]);
  const kindOf = (accountId: string | null) => budget.accounts.find((a) => a.id === accountId)?.kind;

  const startTransfer = initial ? (reverse ? initial.accountId : initial.transferAccountId) : null;
  const startAmount = initial ? (reverse ? -initial.amount : initial.amount) : 0;
  const [draftId, setDraftId] = useState(() => initial?.id ?? id());
  // In All transactions, a new one starts where the engine says a purchase does: the first budget
  // account, Cash then Credit (accounts.rs `purchase_account`).
  const purchase = useAccountView(all && !reverse && !initial ? budget : null)?.purchaseDefault;
  const [account, setAccount] = useState(reverse ? accountId : (initial?.accountId ?? (all ? (purchase ?? "") : accountId)));
  // One the engine answers after the row opened, while none is chosen yet.
  useEffect(() => {
    if (purchase && !account) setAccount(purchase);
  }, [purchase]);
  const [date, setDate] = useState(initial?.date ?? today());
  const [transfer, setTransfer] = useState<string | null>(startTransfer);
  const [payee, setPayee] = useState(
    startTransfer ? transferPayee(names.get(startTransfer) ?? "") : (initial?.payee ?? ""),
  );
  // Spending saved without a category opens with none chosen, not on Unassigned (whatever its
  // date: a scheduled one needs one as much).
  const needs = useMemo(() => uncategorizedTest(budget, "9999-12-31"), [budget.accounts, budget.categories]);
  // The category, and where it came from (payeeChoice.ts): on a new row, one the payee suggested
  // follows the payee until a category is chosen by hand; a saved transaction's stays its own.
  const [choice, setChoice] = useState<CategoryChoice>(() => {
    const first = initial?.splits[0];
    const own = !initial ? null : (first?.categoryId ?? (first && needs(initial, first) ? null : READY_TO_ASSIGN));
    const ownChild = typeof first?.subcategoryId === "string" ? first.subcategoryId : null;
    return opening(initial && !startTransfer ? initial : initial ? { splits: [] } : null, null, own, ownChild);
  });
  const category = choice.categoryId;
  // A category and its subcategory are one choice: picking the category alone clears the detail.
  const setCategory = (categoryId: string | null, subcategoryId: string | null = null) => setChoice(picked(categoryId, subcategoryId));
  const [memo, setMemo] = useState(
    initial ? (reverse ? String(initial.transferSource?.memo ?? initial.memo ?? "") : initial.memo) : "",
  );
  const [flag, setFlag] = useState(
    String((initial ? (reverse ? initial.transferSource?.flag_color : initial.flag) : "") ?? ""),
  );
  const [outflow, setOutflow] = useState(startAmount < 0 ? cents(startAmount) : "");
  const [inflow, setInflow] = useState(startAmount > 0 ? cents(startAmount) : "");
  // Until an inflow is typed it's taken to be spending: the category comes before the amount.
  const income = isIncome({ outflow, inflow });
  const [status, setStatus] = useState<Status>(
    initial ? (reverse ? (initial.transferStatus ?? "uncleared") : initial.status) : newStatus(),
  );
  const [lines, setLines] = useState<Line[] | null>(
    initial && !startTransfer && initial.splits.length > 1 ? initial.splits.map((s) => lineOf(s, needs(initial, s))) : null,
  );
  // Without lines, the saved line the one category keeps the other fields of (none for a new one):
  // after a split is taken back to one line, the line that's left.
  const [single, setSingle] = useState<Partial<Split> | undefined>(() => (initial && !reverse ? initial.splits[0] : undefined));
  // A new transaction can repeat: it's scheduled, and entered now unless it's dated ahead.
  const [repeat, setRepeat] = useState("never");
  // Dated ahead and not yet cleared, it's a scheduled transaction, entered on its date
  // (scheduledAhead, saveTransaction).
  const ahead = date > today() && status === "uncleared" &&
    (!initial || scheduledAhead({ ...initial, date, ...(reverse ? { transferStatus: status } : { status }) }));
  // Nothing dated ahead has cleared yet: a new one dated ahead starts uncleared, whatever
  // Settings says, until its cleared mark is set by hand.
  const statusSet = useRef(false);
  const pickDate = (next: string) => {
    setDate(next);
    if (!initial && !statusSet.current) setStatus(next > today() ? "uncleared" : newStatus());
  };
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const row = useRef<HTMLDivElement>(null);
  const tracking = kindOf(account) === "tracking";
  // A transfer needs a category only when it moves money in or out of the budget.
  const needsCategory = transfer ? tracking !== (kindOf(transfer) === "tracking") : !tracking;
  const payment = !!budget.categories.find((c) => c.id === category)?.paymentAccountId;
  const transfers = useMemo(
    () => budget.accounts.filter((a) => !a.archived && a.id !== account).map((a) => ({ id: a.id, name: a.name })),
    [budget.accounts, account],
  );

  /** A field's control by the name its cell carries (`data-field`, the same in any language):
   * "Another" and "Save" are the Save & add another and Save buttons. */
  const fieldOf = (field: string) =>
    row.current?.querySelector<HTMLInputElement>(
      field === "Another" || field === "Save"
        ? `[data-action="${field}"]`
        : `[data-field="${field}"] input, [data-field="${field}"] select, [data-field="${field}"] button`,
    );
  const focusField = (field: string) => requestAnimationFrame(() => fieldOf(field)?.focus());

  // A new row goes by what the payee's transactions are usually like (payeeHabits).
  const habits = useMemo(
    () => (initial ? null : payeeHabits(budget)),
    [budget.transactions, budget.categories, budget.payees, budget.accounts],
  );
  const known = transfer ? undefined : habits?.get(payee.trim());
  // Until an amount is typed, the payee's last one shows in the field its money usually goes to
  // (the mask while amounts are hidden: it's still taken with Tab or →, then masked until chosen).
  const masked = useMasked();
  const [amountTyped, setAmountTyped] = useState(false);
  const suggestion =
    known?.amount && !lines && !amountTyped && !outflow && !inflow
      ? { field: known.income ? "Inflow" : "Outflow", text: editableAmount(Math.abs(known.amount)) }
      : null;
  // Money coming in, or about to: before its amount, a payee whose money usually comes in. A
  // transfer edited from a tracking account brings into the budget what leaves this account.
  const budgetSide = tracking && !!transfer && kindOf(transfer) !== "tracking";
  const incomingFor = (name: string) =>
    budgetSide
      ? isIncome({ outflow: inflow, inflow: outflow })
      : income || (!outflow.trim() && !inflow.trim() && !transfer && !!habits?.get(name.trim())?.income);
  const incoming = incomingFor(payee);

  // A new row's category comes from the engine's suggestions for the payee (payeeChoice.ts),
  // looked up when a payee is committed: chosen in the list, typed and left, or saved. Its text,
  // as typed so far, is kept here at once, for Tab and Enter straight after a choice.
  const choices = usePayeeChoices(initial ? null : budget);
  const payeeText = useRef(payee);
  const [committedPayee, setCommittedPayee] = useState(payee);
  const context = contextOf(budget, account, transfer);
  const keyFor = (name: string) => lookupKey(context, incomingFor(name) ? "inflow" : "outflow", name);
  const commit = (name: string) => {
    setCommittedPayee(name);
    setChoice((c) => committed(c, keyFor(name), choices));
  };
  // The direction, the account or a transfer changed: look the committed payee up again.
  const lookup = keyFor(committedPayee);
  useEffect(() => setChoice((c) => reevaluated(c, lookup, choices)), [lookup]);
  // The engine answered: the lookup still waiting takes its answer.
  useEffect(() => {
    if (choices) setChoice((c) => (c.pending ? reevaluated(c, c.pending, choices) : c));
  }, [choices]);
  useEffect(() => publishEditorChoice("inline", initial ? null : { ...choice, payee: committedPayee,
    purchase: !transfer && !lines && !(inflow && outflow) ? purchaseDraft({
      purchaseId: draftId, account, date, payee, memo, status, flag, category: category ?? "",
      child: choice.subcategoryId ?? "", unassigned: category === READY_TO_ASSIGN, repeat,
      direction: inflow ? "in" : "out", amountExpression: inflow || outflow,
    }, () => evaluateAmount(inflow || outflow)) : undefined,
  }), [choice, committedPayee, initial, transfer, lines, inflow, outflow, draftId, account, date, payee, memo, status, flag, category, repeat]);
  useEffect(() => () => publishEditorChoice("inline", null), []);
  const takeSuggestion = () => {
    if (!suggestion) return;
    setAmountTyped(true);
    if (suggestion.field === "Inflow") setInflow(suggestion.text);
    else setOutflow(suggestion.text);
  };
  /**
   * Where Tab goes from `from` on a new row: the next field this payee is likely to need (Shift+Tab
   * and ← still reach the rest). The category is skipped when the payee filled it in and has had
   * only that one lately (or it's the payee's default), and for money the payee usually pays in
   * with none (it goes to Unassigned); the memo unless the payee usually has one; and the amount
   * field its money doesn't go to. After the cleared mark come Save & add another, then Save.
   */
  const nextStop = (from: string) => {
    const amount = !!(outflow.trim() || inflow.trim());
    const needed: Record<string, boolean> = {
      Account: true,
      Category: category === null ? !known?.income : !passes(choice),
      Memo: !memo.trim() && !!known?.memo,
      Outflow: !amount && !known?.income,
      // Tab from an empty Outflow is on its way to Inflow.
      Inflow: !amount && (!!known?.income || from === "Outflow"),
      Cleared: true,
      Another: true,
      Save: true,
    };
    return STOPS.slice(STOPS.indexOf(from) + 1).find((f) => needed[f] && fieldOf(f) && !fieldOf(f)!.disabled);
  };
  // Tab is decided after the row has rendered with the payee field's match (keys).
  const route = useRef(nextStop);
  route.current = nextStop;
  const toggleCleared = () => {
    if (status === "reconciled") return;
    statusSet.current = true;
    setStatus(status === "uncleared" ? "cleared" : "uncleared");
  };
  // The hint says what Space does while the cleared mark has focus.
  const [onMark, setOnMark] = useState(false);
  // How many were saved with Save & add another. Once one is, the row is adding several, and
  // Enter saves and adds another too.
  const [added, setAdded] = useState(0);
  // The hint's parts: what Space and the clear key do now, and what Enter does.
  const clears = status === "uncleared";
  const enters = added
    ? t("{key} saves & adds another", { key: <kbd>Enter</kbd> })
    : t("{key} saves", { key: <kbd>Enter</kbd> });
  const clearHint = (key: string) =>
    clears ? t("{key} clears", { key: <kbd>{key}</kbd> }) : t("{key} unclears", { key: <kbd>{key}</kbd> });
  useEffect(() => {
    focusField(focus ?? (initial ? "Date" : "Payee"));
  }, []);
  useLayoutEffect(() => {
    onLines?.(lines?.length ?? 0);
  }, [lines?.length]);
  // It opens from the row it replaces (or from nothing), and grows and shrinks as lines are added
  // and removed, so the rows below slide rather than jump.
  const height = useRef<number | null>(null);
  useLayoutEffect(() => {
    height.current = growFrom(row.current, height.current ?? openFrom);
  }, [lines?.length]);

  const total = () => amountOf({ outflow, inflow });
  // Whether this entry's lines can carry a subcategory: spending or a refund with a budget side.
  const carries = subcategoryIndex(budget).carries({ accountId: account, transferAccountId: transfer });
  /** A draft for the dialog keeps READY_TO_ASSIGN, so null there still means "not chosen". */
  const build = (amount: number, draft = false, pick: CategoryChoice = choice): Transaction => {
    const chosen = pick.categoryId;
    const categoryOf = (c: string | null) => (draft ? c : !c || c === READY_TO_ASSIGN ? null : c);
    const owner = { accountId: account, transferAccountId: transfer };
    // A line's category as chosen, with its subcategory. Unassigned is marked (Split.unassigned),
    // so it isn't mistaken for spending that still needs a category; any other choice drops the
    // mark. The detail is the one chosen with the category: a different parent, or the category
    // alone, leaves none, and a suggestion's is written only while it's active.
    const choose = (old: Partial<Split>, c: string | null, child: string | null | undefined, suggested = false): Partial<Split> & Pick<Split, "categoryId"> => {
      const { unassigned: _, subcategoryId: _old, ...rest } = old as Partial<Split> & { subcategoryId?: unknown };
      const categoryId = categoryOf(c);
      const line = { categoryId: categoryId === READY_TO_ASSIGN ? null : categoryId, subcategoryId: child ?? null };
      const kept = !line.categoryId || !child ? null : draft ? child : childToSave(budget, owner, line, old, { activeOnly: suggested });
      return { ...rest, ...(kept ? { subcategoryId: kept } : {}), categoryId, ...(!draft && c === READY_TO_ASSIGN ? { unassigned: true } : !c ? { unassigned: false } : {}) };
    };
    const chosenLine = (old: Partial<Split>) => choose(old, chosen, pick.subcategoryId, pick.provenance === "suggested");
    if (reverse && initial && transfer === initial.accountId) {
      // Same transfer, edited from the receiving side: keep it recorded from the sending side.
      return {
        ...initial,
        date,
        amount: -amount,
        transferStatus: status,
        transferSource: {
          ...(initial.transferSource ?? {}),
          memo,
          // Only when there is or was a flag, so an unflagged transfer stays as it was.
          ...(flag || initial.transferSource?.flag_color ? { flag_color: flag || null } : {}),
        },
        splits: needsCategory ? [{ ...chosenLine(initial.splits[0] ?? {}), amount: -amount }] : [],
      };
    }
    const base: Partial<Transaction> =
      initial && !reverse
        ? initial
        : { id: draftId, approved: initial?.approved ?? true, transferAccountId: null, transferStatus: null };
    // A saved line's other fields, unless it was a transfer's (which become a different record's).
    const old = (line: Partial<Split> | undefined): Partial<Split> => (base.transferAccountId || !line ? {} : line);
    const splits: Split[] = transfer
      ? needsCategory
        ? [{ ...chosenLine(base.splits?.[0] ?? {}), amount }]
        : []
      : lines
        ? lines.map((l) => ({ ...choose(old(l.from), l.categoryId, l.subcategoryId), memo: l.memo, amount: draft ? safeAmount(l) || 0 : amountOf(l) }))
        : [{ ...(tracking ? { ...withoutChild(old(single)), categoryId: null } : chosenLine(old(single))), amount }];
    const sameTransfer = !!transfer && base.transferAccountId === transfer;
    return {
      ...base,
      accountId: account,
      date,
      payee: transfer ? "" : payee.trim(),
      memo,
      ...(flag || base.flag ? { flag: flag || null } : {}),
      amount,
      status,
      transferAccountId: transfer,
      transferStatus: transfer ? (sameTransfer ? (base.transferStatus ?? "uncleared") : "uncleared") : null,
      transferSource: transfer ? (sameTransfer && base.transferSource ? base.transferSource : { memo }) : null,
      splits,
    } as Transaction;
  };
  const reset = () => {
    setDraftId(id());
    setPayee("");
    payeeText.current = "";
    setCommittedPayee("");
    setTransfer(null);
    setChoice(freshChoice());
    setSingle(undefined);
    setMemo("");
    setFlag("");
    setOutflow("");
    setInflow("");
    setAmountTyped(false);
    setStatus(date > today() ? "uncleared" : newStatus());
    statusSet.current = false;
    setLines(null);
    setRepeat("never");
    setError("");
    focusField("Payee");
  };
  const remaining = (() => {
    if (!lines) return 0;
    const sum = lines.reduce((n, l) => n + safeAmount(l), 0);
    const t = safeAmount({ outflow, inflow });
    return t - sum;
  })();
  const save = async (another = false) => {
    if (busy) return;
    const invalid = row.current?.querySelector<HTMLInputElement>("input:invalid");
    if (invalid) {
      invalid.reportValidity();
      return;
    }
    try {
      const amount = total();
      if (!account) throw new Error(t("Choose an account."));
      if (!date) throw new Error(t("Choose a date."));
      if (!amount) throw new Error(t("Enter an outflow or an inflow."));
      if (transfer && transfer === account) throw new Error(t("Choose a different account to transfer to."));
      if (lines) {
        const parts = lines.map(amountOf);
        const sum = parts.reduce((n, a) => n + a, 0);
        if (sum !== amount) {
          const difference = money(Math.abs(amount - sum));
          throw new Error(
            Math.abs(sum) > Math.abs(amount)
              ? t("The split lines must add up to the total ({amount} over).", { amount: difference })
              : t("The split lines must add up to the total ({amount} left).", { amount: difference }),
          );
        }
        // Spending can be saved with no category, as in YNAB: it says "Needs a category" until
        // it has one (uncategorized.ts).
      }
      // An untouched suggestion answers the payee as it is now (typed and saved straight away).
      const final = savedChoice(choice, keyFor(payeeText.current), choices);
      if (final !== choice) setChoice(final);
      setBusy(true);
      setError("");
      const frequency = !initial && repeat !== "never" ? repeat : undefined;
      // A new single-line entry whose category was cleared on purpose keeps it cleared (brief 03b).
      const saved = keepingCleared(build(amount, false, final), final, !initial && !lines && !transfer);
      await (frequency ? onSave(saved, frequency) : onSave(saved));
      setBusy(false);
      if (another) {
        setAdded((n) => n + 1);
        reset();
      } else onCancel();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  };
  const keys = (e: KeyboardEvent) => {
    // Keys typed into an input method's composition (Japanese, Chinese…) are its own.
    if (e.defaultPrevented || e.nativeEvent.isComposing || e.keyCode === 229) return;
    const target = e.target as HTMLElement;
    const from = target.closest<HTMLElement>("[data-field]")?.dataset.field ?? "";
    const mark = !!target.closest(".clear-button");
    const plain = !e.ctrlKey && !e.metaKey && !e.altKey;
    if (e.key === "Enter") {
      // A focused button takes Enter as its click. The cleared mark is part of the transaction,
      // like a field, so Enter there saves it.
      if (target.closest("button") && !mark) return;
      e.preventDefault();
      if (suggestion) {
        // The suggested amount is filled in to be seen before it's saved: the next Enter saves.
        flushSync(takeSuggestion);
        const field = fieldOf(suggestion.field);
        field?.focus();
        field?.select();
        return;
      }
      void save(!initial && (e.shiftKey || added > 0));
    } else if (e.key === "Escape") {
      e.preventDefault();
      onCancel();
    } else if (clearKey(e)) {
      e.preventDefault();
      toggleCleared();
    } else if (mark && plain && isC(e)) {
      e.preventDefault();
      toggleCleared();
    } else if (e.key === "ArrowRight" && plain && !e.shiftKey && suggestion?.field === from) {
      e.preventDefault();
      takeSuggestion();
    } else if (
      (e.key === "ArrowLeft" || e.key === "ArrowRight") &&
      plain &&
      !e.shiftKey &&
      ACROSS.includes(from) &&
      target.getAttribute("aria-expanded") !== "true"
    ) {
      // ← and → go on to the field beside once there's no more text that way, or it's all
      // selected; the field is then selected, as a spreadsheet's cell is. Right to left, the next
      // field is the one on the left, and a field's text ends on whichever side its own runs to.
      const right = e.key === "ArrowRight";
      if (target instanceof HTMLInputElement) {
        const { selectionStart: start, selectionEnd: end, value } = target;
        const all = start === 0 && end === value.length;
        if (!all && (right !== rtl(target) ? end !== value.length : start !== 0)) return;
      }
      const at = ACROSS.indexOf(from);
      const next = (right !== rtl(row.current) ? ACROSS.slice(at + 1) : ACROSS.slice(0, at).reverse())
        .map(fieldOf)
        .find((el) => el && !el.disabled);
      if (!next) return;
      e.preventDefault();
      next.focus();
      if (next.tagName === "INPUT") next.select();
    } else if (e.key === "Tab" && plain && !e.shiftKey && !initial && !lines && STOPS.includes(from)) {
      e.preventDefault();
      // Decided with the payee field's match and any amount taken in the row, and at once, so a
      // key typed straight after goes to the next field. Tab out of the suggested amount takes it.
      flushSync(() => {
        if (from === "Payee") commit(payeeText.current);
        if (suggestion?.field === from) takeSuggestion();
      });
      const to = route.current(from);
      if (to) fieldOf(to)?.focus();
    }
  };
  const more = () => {
    let amount = 0;
    try {
      amount = total();
    } catch {
      // Unparseable amounts are left for the dialog to ask about.
    }
    const draft = build(amount, true);
    if (!initial) handChoice(draft.id, lines ? { categoryId: null, provenance: "split" } : choice);
    onMore(draft, !initial && repeat !== "never" ? repeat : undefined);
  };
  const split = () => {
    let amount = "";
    try {
      amount = total() ? editableAmount(Math.abs(total())) : "";
    } catch {
      // Keep the lines empty.
    }
    const out = !inflow;
    // The first line is the saved one, with all it carries; the new one starts clean.
    setLines([
      { key: id(), categoryId: category, subcategoryId: choice.subcategoryId ?? null, memo: single?.memo ?? "", outflow: out ? amount : "", inflow: out ? "" : amount, from: single },
      newLine(),
    ]);
    setChoice({ categoryId: null, provenance: "split" });
    requestAnimationFrame(() =>
      row.current?.querySelectorAll<HTMLInputElement>(`.split-line [aria-label^='${t("Category")}']`)[1]?.focus(),
    );
  };
  const setLine = (index: number, patch: Partial<Line>) =>
    setLines((ls) => ls && ls.map((l, i) => (i === index ? { ...l, ...patch } : l)));
  /** A category named in a category field (by its label): create it, choose it, and carry on from that field. */
  const createCategory = (field: string, choose: (id: string) => void) =>
    onCreateCategory &&
    ((name: string) =>
      void onCreateCategory(name).then((created) => {
        if (created) choose(created);
        focusField(field);
      }));
  const removeLine = (index: number) => {
    if (!lines) return;
    const next = lines.filter((_, i) => i !== index);
    if (next.length > 1) return setLines(next);
    // One line left: back to a single category, kept as that line has it (even after the first
    // line was taken away), with what it carries and its own memo.
    const left = next[0];
    const categoryId = left?.categoryId ?? null;
    const subcategoryId = left?.subcategoryId ?? null;
    setChoice(initial ? { categoryId, ...(subcategoryId ? { subcategoryId } : {}), provenance: "existing" } : collapsed(categoryId, subcategoryId));
    setSingle(left && (left.from || left.memo) ? { ...left.from, ...(left.memo || left.from?.memo ? { memo: left.memo } : {}) } : undefined);
    setLines(null);
  };
  /** The suggested amount stands in for a field's placeholder. */
  const suggested = (field: string) =>
    suggestion?.field === field
      ? {
          placeholder: masked ? MASK : suggestion.text,
          className: "num-input suggested",
        }
      : null;
  /** The outflow and inflow fields, of the transaction or of split `line` (from 1). Money in typed
   * into Outflow ("+25") goes over to Inflow, and money out typed into Inflow ("-25") to Outflow. */
  const amountInputs = (
    value: { outflow: string; inflow: string },
    set: (patch: { outflow?: string; inflow?: string }) => void,
    line?: number,
  ) => {
    // The fields' names for Tab and the arrows (fieldOf), the same in any language.
    const label = line ? `Line ${line} ` : "";
    return (
    <>
      <span role="cell" data-field={`${label}Outflow`}>
        <PrivateAmountInput
          aria-label={line ? t("Line {number} Outflow", { number: line }) : t("Outflow")}
          inputMode="decimal"
          className="num-input"
          placeholder={t("Outflow")}
          {...(line ? null : suggested("Outflow"))}
          value={value.outflow}
          onChange={(e) => {
            const change = flowAmountChange("outflow", e.target.value);
            set(change.values);
            if (change.focus) fieldOf(`${label}Inflow`)?.focus();
          }}
        />
      </span>
      <span role="cell" data-field={`${label}Inflow`}>
        <PrivateAmountInput
          aria-label={line ? t("Line {number} Inflow", { number: line }) : t("Inflow")}
          inputMode="decimal"
          className="num-input"
          placeholder={t("Inflow")}
          {...(line ? null : suggested("Inflow"))}
          value={value.inflow}
          onChange={(e) => {
            const change = flowAmountChange("inflow", e.target.value);
            set(change.values);
            if (change.focus) fieldOf(`${label}Outflow`)?.focus();
          }}
        />
      </span>
    </>
    );
  };
  return (
    <div
      className="reg-row reg-editor"
      role="row"
      ref={row}
      onKeyDown={keys}
      aria-label={initial ? t("Edit transaction") : t("New transaction")}
    >
      <span role="cell" />
      {/* The flag's menu, drawn as the flag itself while the column is narrow. */}
      <span role="cell" className="flag-cell icon-col">
        <span className={`flag-select${flag ? "" : " empty"}`}>
          <FlagIcon flag={flag || undefined} size={11} outline={!flag} />
          <select aria-label={t("Flag")} value={flag} onChange={(e) => setFlag(e.target.value)}>
            <option value="">{t("No flag")}</option>
            {flagsOf(budget).map(([f, name]) => (
              <option key={f} value={f}>
                {name}
              </option>
            ))}
          </select>
        </span>
      </span>
      {/* Each field's cell names it for Tab and the arrows (fieldOf), whatever its label's language. */}
      <span role="cell" className="date-field" data-field="Date">
        <DateInput value={date} onChange={pickDate} />
      </span>
      <span
        role="cell"
        data-field="Payee"
        onBlur={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget as Node | null)) commit(payeeText.current);
        }}
      >
        <PayeeInput
          budget={budget}
          value={payee}
          transfers={transfers}
          onChange={(text) => {
            setPayee(text);
            payeeText.current = text;
            setChoice(typed);
            if (transfer && text !== transferPayee(names.get(transfer) ?? "")) setTransfer(null);
          }}
          onTransfer={(other) => {
            setTransfer(other);
            setLines(null);
          }}
          // Its saved default, else its latest category, for an untouched category; one with none
          // clears what an earlier payee suggested.
          onPick={(info) => commit(info.name)}
        />
      </span>
      {all && (
        <span role="cell" data-field="Account">
          <select aria-label={t("Account")} value={account} onChange={(e) => setAccount(e.target.value)} disabled={reverse}>
            {!account && <option value="">{t("Choose an account.")}</option>}
            {accounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
          </select>
        </span>
      )}
      <span role="cell" data-field="Category">
        {lines ? (
          <span className="muted">{tn(lines.length, "Split ({count} line)", "Split ({count} lines)")}</span>
        ) : !needsCategory ? (
          <span className="muted">{transfer ? t("No Category (Transfer)") : t("No Category (Tracking)")}</span>
        ) : (
          <CategoryPicker
            budget={budget}
            value={category}
            onChange={setCategory}
            subcategories={{ value: choice.subcategoryId, eligible: carries, onChange: setCategory }}
            onClear={() => setCategory(null)}
            onCreate={createCategory("Category", setCategory)}
            available={available}
            readyToAssign={incoming ? t(INCOME) : category === READY_TO_ASSIGN ? t(FROM_UNASSIGNED) : false}
            readyToAssignLast={!incoming}
            includeHidden
            includePayment={payment}
            placeholder={t("Category")}
          />
        )}
      </span>
      <span role="cell" className="memo" data-field="Memo">
        <input aria-label={t("Memo")} placeholder={t("Memo")} value={memo} onChange={(e) => setMemo(e.target.value)} />
      </span>
      {amountInputs({ outflow, inflow }, (patch) => {
        setAmountTyped(true);
        if (patch.outflow !== undefined) setOutflow(patch.outflow);
        if (patch.inflow !== undefined) setInflow(patch.inflow);
      })}
      {!all && <span role="cell" className="balance" />}
      <span role="cell" className="status-cell icon-col" data-field="Cleared">
        <button
          type="button"
          className={`clear-button ${status}`}
          aria-label={t("Cleared")}
          title={status === "reconciled" ? t("Reconciled") : t("Cleared")}
          aria-keyshortcuts={mac ? "Control+C" : "Alt+C"}
          aria-pressed={status !== "uncleared"}
          disabled={status === "reconciled"}
          onClick={toggleCleared}
          onFocus={() => setOnMark(true)}
          onBlur={() => setOnMark(false)}
        >
          <ClearedMark status={status} />
        </button>
      </span>
      {lines?.map((l, i) => (
        <div className="split-line" role="row" aria-label={t("Split line {number}", { number: i + 1 })} key={l.key}>
          <span role="cell" />
          <span role="cell" className="flag-cell" />
          <span role="cell" />
          <span role="cell" className="split-line-label muted">
            {t("Line {number}", { number: i + 1 })}
          </span>
          {all && <span role="cell" />}
          <span role="cell" data-field={`Category ${i + 1}`}>
            <CategoryPicker
              budget={budget}
              label={t("Category {number}", { number: i + 1 })}
              value={l.categoryId}
              onChange={(categoryId) => setLine(i, { categoryId, subcategoryId: null })}
              subcategories={{ value: l.subcategoryId, eligible: carries, onChange: (categoryId, subcategoryId) => setLine(i, { categoryId, subcategoryId }) }}
              onClear={() => setLine(i, { categoryId: null, subcategoryId: null })}
              onCreate={createCategory(`Category ${i + 1}`, (categoryId) => setLine(i, { categoryId, subcategoryId: null }))}
              available={available}
              readyToAssign={isIncome(l) ? t(INCOME) : l.categoryId === READY_TO_ASSIGN ? t(FROM_UNASSIGNED) : false}
              readyToAssignLast={!isIncome(l)}
              includeHidden
              placeholder={t("Category")}
            />
          </span>
          <span role="cell" className="memo">
            <input
              aria-label={t("Memo {number}", { number: i + 1 })}
              placeholder={t("Memo")}
              value={l.memo}
              onChange={(e) => setLine(i, { memo: e.target.value })}
            />
          </span>
          {amountInputs(l, (patch) => setLine(i, patch), i + 1)}
          {!all && <span role="cell" className="balance" />}
          <span role="cell" className="status-cell icon-col">
            <button type="button" className="icon-button" aria-label={t("Remove line {number}", { number: i + 1 })} onClick={() => removeLine(i)}>
              <X size={14} />
            </button>
          </span>
        </div>
      ))}
      <div className="editor-actions">
        {lines ? (
          <>
            <button
              type="button"
              className="link-button"
              onClick={() => setLines((ls) => ls && [...ls, newLine()])}
            >
              <Plus size={14} /> {t("Add line")}
            </button>
            <span className={`remaining${remaining ? " warning-text" : ""}`} aria-live="polite">
              {Number.isNaN(remaining) ? t("Check the amounts") : remaining
                ? Math.sign(remaining) === Math.sign(safeAmount({ outflow, inflow }))
                  ? t("{amount} left to split", { amount: money(Math.abs(remaining)) })
                  : t("{amount} over the total", { amount: money(Math.abs(remaining)) })
                : t("Fully split")}
            </span>
          </>
        ) : (
          !transfer && (
            <button type="button" className="link-button" onClick={split} title={t("Divide it between categories")}>
              <SplitIcon size={14} /> {t("Split")}
            </button>
          )
        )}
        {!initial && (
          <label
            className={`repeat-field${repeat === "never" && !ahead ? "" : " on"}`}
            title={ahead ? t("Dated ahead, it's scheduled and entered on that day") : t("Repeat it on a schedule")}
          >
            <Repeat size={14} aria-hidden />
            {/* The choice as text, so the field is as wide as it (the select, laid over it, is as
                wide as its longest option). */}
            <span aria-hidden>{repeat === "never" ? (ahead ? t("Once") : t("Doesn't repeat")) : t(frequencies[repeat])}</span>
            <select aria-label={t("Repeat")} value={repeat} onChange={(e) => setRepeat(e.target.value)}>
              <option value="never">{ahead ? t("Once") : t("Doesn't repeat")}</option>
              {Object.entries(frequencies)
                .filter(([v]) => v !== "never")
                .map(([v, n]) => (
                  <option key={v} value={v}>
                    {t(n)}
                  </option>
                ))}
            </select>
          </label>
        )}
        <button type="button" className="link-button" onClick={more} title={t("The full form, for split transfers and more")}>
          <MoreHorizontal size={14} /> {t("More options")}
        </button>
        {error && (
          // Two lines at most in the footer's fixed height; the whole of a longer one in its tooltip (A6-F46).
          <span className="form-error" role="alert" title={error}>
            {error}
          </span>
        )}
        <span className="spacer" />
        <span className="editor-added" aria-live="polite">
          {added ? tn(added, "{count} added", "{count} added") : ""}
        </span>
        {/* Its parts, most useful first (Save & add another shows its own key): short of room, the
            last ones drop off (register.css). */}
        <span className="editor-hint" aria-hidden>
          {onMark ? (
            <>
              <span>{clearHint("Space")}</span>
              <span>· {enters}</span>
            </>
          ) : (
            <>
              <span>{enters}</span>
              {status !== "reconciled" && (
                <span>· {clearHint(CLEAR_KEY)}</span>
              )}
              {!initial && !added && <span>· {t("{key} adds another", { key: <kbd>{keyLabel("Shift+Enter")}</kbd> })}</span>}
              <span>· {added ? t("{key} closes", { key: <kbd>Esc</kbd> }) : t("{key} cancels", { key: <kbd>Esc</kbd> })}</span>
            </>
          )}
        </span>
        <button type="button" className="secondary small" onClick={onCancel}>
          {added ? t("Close") : t("Cancel")}
        </button>
        {/* The blue button is what Enter does: Save & add another once one has been. */}
        {!initial && (
          <button
            type="button"
            className={`${added ? "primary" : "secondary"} small`}
            data-action="Another"
            disabled={busy}
            title={added ? "Enter" : keyLabel("Shift+Enter")}
            aria-keyshortcuts={added ? "Enter" : "Shift+Enter"}
            onClick={() => void save(true)}
          >
            {ahead ? t("Schedule & add another") : t("Save & add another")}
          </button>
        )}
        <button
          type="button"
          className={`${added ? "secondary" : "primary"} small`}
          data-action="Save"
          disabled={busy}
          aria-keyshortcuts={added ? undefined : "Enter"}
          onClick={() => void save()}
        >
          {ahead ? t("Schedule") : t("Save")}
        </button>
      </div>
    </div>
  );
}
