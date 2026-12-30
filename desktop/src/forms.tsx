import { supportsPlans, supportsDeposits } from "./budgetFeatures";
import {
  useEffect,
  useImperativeHandle,
  useRef,
  useState,
  type FormEvent,
  type InputHTMLAttributes,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import {
  ArrowDownLeft,
  ArrowLeftRight,
  ArrowUpRight,
  Plus,
  X,
} from "lucide-react";
import { TargetFields, useTargetOpening, type TargetFieldValues, type TargetForm, type TargetMonthContext } from "./TargetFields";
import { sameFields, saveWithTreatment, savedTreatment, TreatmentField, useTreatmentRead } from "./TargetEditor";
import { saveCategory, type WorkflowAction } from "./budgetEdits";
import { workflow } from "./steps";
import type { Transform, Work } from "./useBudget";
import type { TreatmentChoice } from "./forecastTreatment";
import { isLinked } from "./effectiveTarget";
import { editorCategory, removeTargetChange, setTarget as setTargetAction, setTargetChange, targetChanges, versionIn } from "./targetChanges";
import { FormHelpButton } from "./GuideTour";
import { CancelButton, LeavingContext, Unsaved, type Leaving } from "./Unsaved";
import { frequencies } from "./Planning";
import { flagsOf, FROM_UNASSIGNED, INCOME } from "./TransactionRow";
import { uncategorizedTest } from "./uncategorized";
import { childToSave, subcategoryIndex } from "./categories";
import {
  collapsed,
  committed,
  contextOf,
  handChoice,
  keepingCleared,
  lookupKey,
  opening,
  picked,
  reevaluated,
  restored,
  saving as savedChoice,
  takeChoice,
  typed,
  type CategoryChoice,
} from "./payeeChoice";
import { usePayeeChoices } from "./usePayeeChoices";
import { publishEditorChoice, purchaseDraft } from "./editorCheckpoint";
import { BusyLabel, CategoryPicker, DateInput, PayeeInput, READY_TO_ASSIGN, useOpenWhenReady } from "./ui";
import { editableAmount, errorText, evaluateAmount, money, monthName, tone } from "./format";
import { getPref } from "./prefs";
import { ACCOUNT_TYPES, creditLimitOf, onBudget, typeName } from "./accounts";
import { accountIn, typeIn, useAccountView, type AccountsView, type BalanceMode } from "./accountView";
import { api } from "./bridge";
import { loanTerms } from "./Planning";
import { LoanDetailsFields, loanDraft, loanTermsOf } from "./LoanDetails";
import type { LoanTerms, TargetChange } from "./types";
import {
  id,
  scheduledAhead,
  today,
  type Account,
  type Budget,
  type Category,
  type Transaction,
  type Schedule,
  type Status,
  type Split,
} from "./types";
import { msg, t, tc, tn } from "./i18n";
import { PrivateAmountInput } from "./ui/privacy";

/** The engine's workflow actions, in turn, as one edit's steps. */
const steps = (actions: WorkflowAction[]) => actions.map(workflow);

/** A text field that saves after a pause in typing, on Enter, or on blur — not per keystroke. */
export function CommitInput({
  value,
  onCommit,
  validate,
  ...props
}: {
  value: string;
  onCommit: (value: string) => void;
  validate?: (value: string) => boolean;
} & Omit<InputHTMLAttributes<HTMLInputElement>, "value" | "onChange">) {
  const [text, setText] = useState(value);
  const latest = useRef({ value, onCommit, validate, text });
  latest.current = { value, onCommit, validate, text };
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => setText(value), [value]);
  const commit = () => {
    clearTimeout(timer.current);
    const { value, onCommit, validate, text } = latest.current;
    if (text !== value && (!validate || validate(text))) onCommit(text);
  };
  useEffect(() => () => clearTimeout(timer.current), []);
  return (
    <input
      {...props}
      value={text}
      onChange={(e) => {
        setText(e.target.value);
        clearTimeout(timer.current);
        timer.current = setTimeout(commit, 800);
      }}
      onBlur={(e) => {
        commit();
        props.onBlur?.(e);
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter") commit();
        props.onKeyDown?.(e);
      }}
    />
  );
}

/** The one way out of a form: `close`, or another way given, after "Discard your changes?" when the
 * form inside says something was typed (Unsaved). Its `question` goes beside the form. */
function useLeaving(close: () => void) {
  const changed = useRef(false);
  const closeRef = useRef(close);
  closeRef.current = close;
  const [going, setGoing] = useState<{ go: () => void } | null>(null);
  const [leaving] = useState<Leaving>(() => ({
    changed,
    leave: (go = () => closeRef.current()) => (changed.current ? setGoing({ go }) : go()),
  }));
  const question = going && createPortal(
    <Modal title={t("Discard your changes?")} close={() => setGoing(null)} className="discard-changes">
      <div className="modal-actions">
        <button type="button" className="secondary" data-autofocus onClick={() => setGoing(null)}>
          {t("Keep editing")}
        </button>
        <button
          type="button"
          className="danger"
          onClick={() => {
            setGoing(null);
            going.go();
          }}
        >
          {t("Discard")}
        </button>
      </div>
    </Modal>,
    document.body,
  );
  return { leaving, question };
}

/**
 * The same for a form that isn't a dialog: its Cancel (CancelButton) asks as a dialog's does.
 * `outside` lets what's around the form ask too, before it does something that would close it.
 */
export function LeaveGuard({ close, outside, children }: { close: () => void; outside?: RefObject<Leaving | null>; children: ReactNode }) {
  const { leaving, question } = useLeaving(close);
  useImperativeHandle(outside, () => leaving, [leaving]);
  return (
    <LeavingContext.Provider value={leaving}>
      {children}
      {question}
    </LeavingContext.Provider>
  );
}

/**
 * A dialog. A form inside puts an Unsaved in it, so leaving with something typed asks first. One
 * that opens with what it reads gives `ready`: it opens whole once that's in, a moment later,
 * rather than small and growing (useOpenWhenReady).
 */
export function Modal({ ready = true, ...dialog }: DialogProps & { ready?: boolean }) {
  return useOpenWhenReady(ready) ? <Dialog {...dialog} /> : null;
}

type DialogProps = {
  title: string;
  children: ReactNode;
  close: () => void;
  wide?: boolean;
  className?: string;
  /** Beside the title: a form's ? for its tour (FormHelpButton). */
  help?: ReactNode;
};
function Dialog({
  title,
  children,
  close,
  wide = false,
  className = "",
  help,
}: DialogProps) {
  const ref = useRef<HTMLDivElement>(null);
  // Capture before React's child autoFocus runs during commit.
  const previousFocus = useRef(document.activeElement as HTMLElement | null);
  const { leaving, question } = useLeaving(close);
  useEffect(() => {
    const previous = previousFocus.current;
    const focusable = () => [...(ref.current?.querySelectorAll<HTMLElement>(
      "a[href],button,input,select,textarea,[tabindex],[contenteditable=true]",
    ) ?? [])].filter((el) => {
      if (el.matches(":disabled,input[type=hidden]") || el.tabIndex < 0 || el.closest("[hidden],[inert]")) return false;
      for (let node: HTMLElement | null = el; node; node = node.parentElement) {
        const style = getComputedStyle(node);
        if (style.display === "none" || style.visibility === "hidden") return false;
        if (node === ref.current) break;
      }
      return true;
    });
    const initial = focusable();
    (initial.find((el) => el.hasAttribute("data-autofocus")) ??
      initial.find((el) => el.matches("input,select,textarea")) ?? initial[0])?.focus();
    const key = (e: KeyboardEvent) => {
      // A dialog opened from this one (a new category, say) handles its own keys, and one on a
      // page kept out of sight (a report's, under an account opened from it) none.
      const open = [...document.querySelectorAll(".modal")].filter((m) => !m.closest("[hidden]"));
      if (open[open.length - 1] !== ref.current) return;
      if (e.key === "Escape") leaving.leave();
      if (e.key === "Tab") {
        const nodes = focusable();
        if (!nodes?.length) return;
        if (e.shiftKey && document.activeElement === nodes[0]) {
          e.preventDefault();
          nodes[nodes.length - 1].focus();
        } else if (
          !e.shiftKey &&
          document.activeElement === nodes[nodes.length - 1]
        ) {
          e.preventDefault();
          nodes[0].focus();
        }
      }
    };
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("keydown", key);
      previous?.focus();
    };
  }, []);
  return (
    <LeavingContext.Provider value={leaving}>
    <div
      className="modal-shade"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) leaving.leave();
      }}
    >
      <div
        className={`modal${wide ? " wide" : ""}${className ? ` ${className}` : ""}`}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        ref={ref}
      >
        <div className="modal-heading">
          <h2>{title}</h2>
          {help}
          <button
            className="icon-button"
            onClick={() => leaving.leave()}
            aria-label={t("Close dialog")}
          >
            <X size={19} />
          </button>
        </div>
        {children}
      </div>
    </div>
    {question}
    </LeavingContext.Provider>
  );
}

/** The account form, once the engine's reading of the accounts is in: the types and the one it opens on. */
export function AccountForm(props: Omit<Parameters<typeof AccountFields>[0], "view">) {
  const view = useAccountView(props.budget);
  return view ? <AccountFields {...props} view={view} /> : null;
}

function AccountFields({
  initial,
  view,
  budget,
  focusLoan,
  focusNote,
  guided = false,
  close,
  save,
}: {
  initial?: Account;
  /** The accounts as the engine reads them (accountView.ts): the types, and the type an account opens on. */
  view: AccountsView;
  /** The budget, for a debt's loan details. */
  budget: Budget;
  /** Opened from "Edit loan details": start in them. */
  focusLoan?: boolean;
  /** Opened from search's account note: start in the notes. */
  focusNote?: boolean;
  /** Opened from the guide (Add an account): its tour starts by itself the first time. */
  guided?: boolean;
  close: () => void;
  /** `loan` is the loan details to save, null to remove them, or left out when unchanged.
   * `opening`, for a new debt, is the balance as typed and what it means, for the engine to sign
   * (accounts.rs `signed_opening`); the account carries the signed result too. */
  save: (a: Account, loan?: LoanTerms | null, opening?: { balance: number; balanceMode: BalanceMode }) => void | Promise<void>;
}) {
  const [name, setName] = useState(initial?.name ?? "");
  // An imported description can differ from the stored accounting kind (a tracked card): it opens
  // on a type of its kind, so editing its name never moves its history into or out of the budget.
  const [startType] = useState(() => accountIn(view, initial?.id)?.editingType ?? "checking");
  const [type, setType] = useState(startType);
  const chosen = typeIn(view, type);
  const kind = chosen?.kind ?? "tracking";
  const [netWorth, setNetWorth] = useState(initial?.netWorth !== false);
  const [budgetCD, setBudgetCD] = useState(initial?.accountType === "termDeposit" && initial.onBudget === true);
  const [balance, setBalance] = useState(
    editableAmount(initial?.openingBalance ?? 0),
  );
  // A new debt's balance is typed as its size, and said to be owed (the default) or a credit.
  // An existing account's stays signed, as saved: an overpaid card keeps its credit.
  const sized = !initial && !!chosen?.liability;
  const [mode, setMode] = useState<"owed" | "positive">("owed");
  // What the engine will start it at: owed below zero, a positive balance above.
  const signed = (typed: string) => (mode === "owed" ? -1 : 1) * Math.abs(evaluateAmount(typed)) || 0;
  let opening: number | null = null;
  try {
    opening = sized ? signed(balance || "0") : null;
  } catch {
    // Shown once the balance reads as money.
  }
  // A credit account's limit, blank for none.
  const [limit, setLimit] = useState(() => {
    const cents = initial && creditLimitOf(initial);
    return cents ? editableAmount(cents) : "";
  });
  const [accountNote, setAccountNote] = useState(initial?.note ?? "");
  const [archived, setArchived] = useState(initial?.archived ?? false);
  // F05 (brief 01): changes to this account's reconciled entries are reviewed first.
  const [protect, setProtect] = useState(initial?.confirmReconciledChanges === true);
  const [error, setError] = useState("");
  const [accountId] = useState(() => initial?.id ?? id());
  const saved = budget && initial ? loanTerms(budget, initial.id) : undefined;
  const [loan, setLoan] = useState(() => loanDraft(saved));
  const [loanChanged, setLoanChanged] = useState(false);
  // A loan imported from YNAB can start from its imported terms, but only when asked: filling
  // them in unasked would save them (and start charging interest) with any edit to the account,
  // and bring them back after they'd been cleared.
  const [importable, setImportable] = useState<LoanTerms | null>(null);
  const [imported, setImported] = useState(false);
  useEffect(() => {
    if (!budget || !initial?.source || saved) return;
    let live = true;
    api
      .sourceLoanTerms(budget, initial.id)
      .then((t) => {
        if (live && t.monthlyPayment > 0) setImportable(t);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);
  // Loan details are for debts outside the budget, and stay editable on any account that has them.
  const showLoan = (kind === "tracking" && !!chosen?.loan) || !!saved;
  return (
    <Modal
      title={initial ? t("Edit account") : t("New account")}
      close={close}
      help={<FormHelpButton form="account" guided={guided} />}
    >
      <Unsaved draft={[name, type, balance, mode, netWorth, budgetCD, limit, accountNote, archived, protect, loan]} />
      <form
        onSubmit={(e) => {
          e.preventDefault();
          try {
            if (!name.trim()) throw new Error(t("Enter an account name."));
            if (initial && kind !== initial.kind)
              throw new Error(t("Create a new account to change how this account affects your budget."));
            const terms = showLoan && loanChanged ? loanTermsOf(accountId, loan) : undefined;
            const creditLimit = kind === "credit" && limit.trim() ? evaluateAmount(limit) : 0;
            if (creditLimit < 0) throw new Error(t("Enter the credit limit as a positive amount."));
            // Spread first: fields this form doesn't edit, including ones other apps add, stay.
            const account: Account = {
              ...initial,
              id: accountId,
              name: name.trim(),
              kind,
              accountType: type,
              // Only tracking accounts can stay out of net worth.
              netWorth: kind !== "tracking" || netWorth,
              onBudget: type === "termDeposit" ? budgetCD : kind !== "tracking" && initial?.onBudget !== false,
              note: accountNote,
              openingBalance: sized ? signed(balance) : evaluateAmount(balance),
              archived,
            };
            if (initial) account.confirmReconciledChanges = protect;
            // A type left as the form found it stays as saved: renaming an imported tracked card
            // never makes it a debt with loan details.
            if (initial && type === startType) {
              if (initial.accountType === undefined) delete account.accountType;
              else account.accountType = initial.accountType;
            }
            // A credit account's limit; blank (or zero) removes it.
            if (kind === "credit") {
              if (creditLimit > 0) account.creditLimit = creditLimit;
              else delete account.creditLimit;
            }
            const sizedOpening = sized ? { balance: Math.abs(evaluateAmount(balance)), balanceMode: mode } : undefined;
            const done = sizedOpening ? save(account, terms, sizedOpening) : terms === undefined ? save(account) : save(account, terms);
            if (done) void done.catch((e: unknown) => setError(errorText(e)));
          } catch (e) {
            setError(errorText(e));
          }
        }}
      >
        <label>
          {t("Account name")}
          <input
            required
            maxLength={200}
            placeholder={t("e.g. Everyday account")}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <div className="form-grid">
          <label data-form-stop="type">
            {t("Account type")}
            <select aria-label={t("Account type")} value={type} onChange={(e) => setType(e.target.value)}>
              {ACCOUNT_TYPES.map((g, i) => (
                <optgroup key={i} label={t(g.group)}>
                  {g.types.filter(([value]) => supportsDeposits(budget) || value !== "termDeposit").map(([value, label]) => (
                    <option key={value} value={value} disabled={!!initial && g.kind !== initial.kind}>
                      {t(label)}
                    </option>
                  ))}
                </optgroup>
              ))}
            </select>
          </label>
          <label data-form-stop="balance">
            {t("Opening balance")}
            <PrivateAmountInput
              required
              inputMode="decimal"
              value={balance}
              onChange={(e) => {
                const typed = e.target.value;
                // A debt's size: a pasted minus means owed, and goes.
                if (sized && /^\s*[-−]/.test(typed)) {
                  setMode("owed");
                  setBalance(typed.replace(/^\s*[-−]\s*/, ""));
                } else setBalance(typed);
              }}
            />
          </label>
        </div>
        {/* Money owed or a positive balance belongs to the opening balance: right under it, before
            the credit limit (A6-F79). */}
        {sized && (
          <div className="balance-mode">
            <div className="segmented small" role="radiogroup" aria-label={t("Balance")}>
              <button type="button" role="radio" aria-checked={mode === "owed"} className={mode === "owed" ? "selected" : ""} onClick={() => setMode("owed")}>
                {t("Money owed")}
              </button>
              <button type="button" role="radio" aria-checked={mode === "positive"} className={mode === "positive" ? "selected" : ""} onClick={() => setMode("positive")}>
                {t("Positive balance")}
              </button>
            </div>
            {opening !== null && <span className={`num ${tone(opening)}`}>{t("Starts at {amount}", { amount: money(opening) })}</span>}
          </div>
        )}
        {kind === "credit" && (
          <label>
            {t("Credit limit")}
            <PrivateAmountInput
              inputMode="decimal"
              placeholder={t("Optional")}
              value={limit}
              onChange={(e) => setLimit(e.target.value)}
            />
          </label>
        )}
        {initial && (
          <p className="help">
            {t("To switch between cash, credit, and tracking, create a new account so past transactions keep their budget treatment.")}
          </p>
        )}
        <p className="help">
          {type === "termDeposit"
            ? `${t("On-budget deposits can fund categories. The balance stays locked until the bank releases it.")} `
            : kind === "tracking"
            ? `${t("Tracking accounts hold things you own or owe outside the budget; their changes don't affect your categories.")} `
            : `${t("Budget accounts hold the money you give jobs to.")} `}
          {chosen?.liability && !sized ? `${t("Enter what you owe as a negative amount.")} ` : ""}
          {t("This balance is the starting point, before any transactions you add.")}
        </p>
        {type === "termDeposit" && !initial && (
          <label className="checkbox-label">
            <input type="checkbox" checked={budgetCD} onChange={e => setBudgetCD(e.target.checked)} />
            {t("Include term deposit in budget")}
          </label>
        )}
        {kind === "tracking" && (
          <label className="checkbox-label" data-form-stop="netWorth">
            <input type="checkbox" checked={netWorth} onChange={(e) => setNetWorth(e.target.checked)} />
            {t("Count this account in net worth")}
          </label>
        )}
        {kind === "tracking" && !netWorth && (
          <p className="help">
            {t("It still shows its balance and appears in reports, but isn't added to net worth, e.g. money a friend owes you that you aren't counting on yet.")}
          </p>
        )}
        {showLoan && budget && (
          <>
            <LoanDetailsFields
              budget={budget}
              type={type}
              value={loan}
              imported={imported}
              onUseImported={
                importable
                  ? () => {
                      setLoan(loanDraft(importable));
                      setLoanChanged(true);
                      setImported(true);
                    }
                  : undefined
              }
              focus={focusLoan}
              onChange={(d) => {
                setLoan(d);
                setLoanChanged(true);
              }}
            />
            {!chosen?.loan && (
              <p className="help">
                {t("Loan details are for debts. This is set as {type}: choose a loan type above, such as Personal loan, to list it with your debts.", {
                  type: typeName(type).toLowerCase(),
                })}
              </p>
            )}
          </>
        )}
        <label>
          {t("Account notes")}
          <textarea
            value={accountNote}
            data-autofocus={focusNote || undefined}
            onChange={(e) => setAccountNote(e.target.value)}
          />
        </label>
        {initial && supportsPlans(budget) && (
          <>
            <label className="checkbox-label">
              <input type="checkbox" checked={protect} onChange={(e) => setProtect(e.target.checked)} />
              {t("Ask before reconciled entries change")}
            </label>
            <p className="help">
              {t("Changing, deleting or undoing a reconciled entry in this account first shows what changes, with the balance and cleared balance before and after.")}
              {` ${t("Older UrBudget apps don't ask first.")}`}
            </p>
          </>
        )}
        {initial && (
          <label className="checkbox-label">
            <input
              type="checkbox"
              checked={archived}
              onChange={(e) => setArchived(e.target.checked)}
            />
            {t("Close account (history and balance stay in the budget)")}
          </label>
        )}
        {error && <p className="form-error">{error}</p>}
        <div className="modal-actions">
          <CancelButton />
          <button className="primary">
            {initial ? t("Update account") : t("Add account")}
          </button>
        </div>
      </form>
    </Modal>
  );
}

export function CategoryForm({
  initial,
  versions,
  groups,
  close,
  budget,
  transform,
  month,
  currentMonth,
}: {
  initial?: Category;
  versions?: TargetChange[];
  groups: string[];
  close: () => void;
  /** The budget the dialog edits: its target fields are read from it, and how the Forecast counts the target (F11). */
  budget: Budget;
  /** The dialog's edits as one engine change (saveCategory, then the target's action), one Undo step. */
  transform: Transform;
} & TargetMonthContext) {
  const [name, setName] = useState(initial?.name ?? "");
  const [group, setGroup] = useState(
    initial?.group ?? groups[0] ?? "Essentials",
  );
  const [categoryNote, setCategoryNote] = useState(initial?.note ?? "");
  const [hidden, setHidden] = useState(initial?.hidden ?? false);
  // The target in effect in the month shown (Request 59): the category's own, or a change from an
  // earlier month, which saving the dialog changes alone.
  const shown = month ?? currentMonth ?? today().slice(0, 7);
  const projected = initial && editorCategory(initial, versions);
  const [inMonth] = useState(() => (projected ? versionIn(projected, shown) : null));
  const changeFrom = inMonth?.change?.from ?? null;
  // The form's fields as they opened on that version, the engine's reading (`targetFields`), and as
  // they are: the engine builds the goal they save (target_changes/form.rs). A new category has no
  // target yet: its fields are a new target's, as the engine opens one.
  const [request] = useState(() => (initial ? { categoryId: initial.id, month: shown, from: changeFrom } : { month: shown, newCategory: true }));
  const fieldsRead = useTargetOpening(budget, request);
  const [opened, setOpened] = useState<TargetFieldValues | null>(null);
  const [fields, setFields] = useState(opened);
  if (!opened && fieldsRead.opening) {
    setOpened(fieldsRead.opening.fields);
    setFields(fieldsRead.opening.fields);
  }
  const loaded = fields !== null && opened !== null;
  const untouched = loaded && sameFields(fields, opened);
  const [target, setTarget] = useState(
    editableAmount(inMonth?.target ?? 0),
  );
  const [error, setError] = useState("");
  const [confirmRemoval, setConfirmRemoval] = useState(false);
  const [treatment, setTreatment] = useState<TreatmentChoice>(initial ? savedTreatment(initial) : "automatic");
  const [saving, setSaving] = useState(false);
  // A new category's id, the same however often saving is tried.
  const [newCategoryId] = useState(() => id());
  const formFor = (amount: number): TargetForm => ({
    fields: fields!, opened: opened!, amount, month: shown, from: changeFrom, newChange: false,
  });
  // The target as it would be saved, for the treatment's read: none while unfinished or unchanged.
  const typed = (() => {
    try {
      return target.trim() ? evaluateAmount(target) : 0;
    } catch {
      return null;
    }
  })();
  const draft = !loaded || typed === null || typed <= 0 || (typed === initial?.target && untouched) ? null : formFor(typed);
  const linked = !!initial && isLinked(initial);
  // The changes a removed target takes with it, as the engine reads them: none ignored, none twice.
  const ahead = projected ? targetChanges(projected).length : 0;
  /** The dialog's own fields, as the engine's saveCategory (only what's given changes). */
  const details = (id: string) => saveCategory(id, { name: name.trim(), group: group.trim(), note: categoryNote, hidden });
  const run = (work: Work) => {
    setSaving(true);
    transform(work)
      .then(close, (e) => setError(errorText(e)))
      .finally(() => setSaving(false));
  };
  /** Removes the change in effect (the engine's removeTargetChange), with the dialog's other edits. */
  const removeTheChange = () => {
    if (!initial || !changeFrom) return;
    if (!name.trim() || !group.trim()) return setError(t("Enter a category name and group."));
    run(steps([details(initial.id), removeTargetChange(initial.id, changeFrom)]));
  };
  const read = useTreatmentRead(initial?.id ?? "", initial && !linked && !changeFrom ? budget : undefined, draft, target);
  return (
    <Modal
      title={initial ? t("Edit category") : t("New category")}
      close={close}
    >
      <Unsaved draft={[name, group, categoryNote, hidden, target, treatment, !loaded || untouched]} />
      <form
        onSubmit={(e) => {
          e.preventDefault();
          try {
            const amount = evaluateAmount(target || "0");
            if (!name.trim() || !group.trim())
              throw new Error(t("Enter a category name and group."));
            if (amount < 0) throw new Error(t("Targets cannot be negative."));
            const id = initial?.id ?? newCategoryId;
            // A linked loan goal's target is its plan's: only the dialog's own fields change.
            if (linked) return run(steps([details(id)]));
            if (!loaded) return;
            const form = formFor(amount);
            if (initial && changeFrom) {
              // A change from an earlier month is in effect: the category's own target stays, and
              // the change is saved with the engine's setTargetChange in the same step.
              if (!amount) throw new Error(t("Enter a target amount, or remove this change."));
              if (amount === inMonth!.target && untouched) return run(steps([details(id)]));
              return run(steps([details(id), setTargetChange(id, form)]));
            }
            if (!amount && ahead && !confirmRemoval) {
              setConfirmRemoval(true);
              return;
            }
            // A target removed takes its changes from later months and its Forecast treatment with it
            // (the engine's removeTarget). The engine builds a saved one's goal from the form, and
            // refuses one due before the month it starts in its own words.
            const had = !!initial && (initial.target > 0 || initial.goal != null);
            const saved = initial ? savedTreatment(initial) : "automatic";
            if (!amount) return run(steps(had ? [details(id), { type: "removeTarget", categoryId: id }] : [details(id)]));
            if (initial && !initial.paymentAccountId && (treatment !== saved || saved !== "automatic"))
              return run((b) => saveWithTreatment(b, id, [details(id)], form, treatment));
            if (amount !== (initial?.target ?? 0) || !untouched) return run(steps([details(id), setTargetAction(id, form)]));
            run(steps([details(id)]));
          } catch (e) {
            setError(errorText(e));
          }
        }}
      >
        <label>
          {t("Category name")}
          <input
            required
            maxLength={200}
            placeholder={t("e.g. Groceries, travel, a rainy day")}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <div className="form-grid">
          <label>
            {t("Group")}
            <input
              required
              maxLength={200}
              list="groups"
              value={group}
              onChange={(e) => setGroup(e.target.value)}
            />
            <datalist id="groups">
              {groups.map((g) => (
                <option key={g}>{g}</option>
              ))}
            </datalist>
          </label>
          {!linked && (
            <label>
              {t("Target amount")}
              <PrivateAmountInput
                inputMode="decimal"
                value={target}
                onChange={(e) => { setConfirmRemoval(false); setTarget(e.target.value); }}
              />
            </label>
          )}
        </div>
        {/* The target amount above is a change's from its month on (Request 59). */}
        {changeFrom && <p className="target-from">{tc("target change", "From {month}", { month: monthName(changeFrom) })}</p>}
        {linked ? (
          // A linked loan goal's target is its plan, edited in the planner; saving keeps it.
          <p className="help">
            {t("This category's target comes from its loan payment plan. Change the plan to change what it asks for.")}
          </p>
        ) : (
          <p className="help">
            {t("A target helps you plan. Set it to zero if you prefer to decide as you go.")}
          </p>
        )}
        {!linked && (loaded ? (
          <TargetFields
            fields={fields}
            opened={opened}
            startMonth={!changeFrom}
            onChange={setFields}
          />
        ) : (
          fieldsRead.error && (
            <p className="form-error" role="alert">
              {fieldsRead.error}{" "}
              <button type="button" className="link-button" onClick={fieldsRead.reload}>
                {t("Try again")}
              </button>
            </p>
          )
        ))}
        <TreatmentField read={read} treatment={treatment} onChange={setTreatment} />
        <label>
          {t("Category notes")}
          <textarea
            rows={5}
            value={categoryNote}
            onChange={(e) => setCategoryNote(e.target.value)}
          />
        </label>
        <label className="checkbox-label">
          <input
            type="checkbox"
            checked={hidden}
            onChange={(e) => setHidden(e.target.checked)}
          />
          {t("Hidden category")}
        </label>
        {error && <p className="form-error">{error}</p>}
        {/* Above the buttons, where an error is, not squeezed in their row. */}
        {confirmRemoval && initial && (
          <p role="alert">
            {t("Remove the target for {name}?", { name: initial.name })}{" "}
            {tn(ahead, "Its {count} change ahead is removed too.", "Its {count} changes ahead are removed too.")}
          </p>
        )}
        <div className="modal-actions">
          {/* What the zero amount's error above asks for, as the target editor offers it. */}
          {changeFrom && !confirmRemoval && (
            <button type="button" className="link-button danger" disabled={saving} onClick={removeTheChange}>
              {t("Remove this change")}
            </button>
          )}
          {confirmRemoval ? (
            <button type="button" className="secondary" onClick={() => setConfirmRemoval(false)}>
              {t("Cancel")}
            </button>
          ) : (
            <CancelButton />
          )}
          <button className={confirmRemoval ? "danger" : "primary"} disabled={saving || (!linked && !loaded)}>
            {confirmRemoval ? t("Remove target") : initial ? t("Update category") : t("Add category")}
          </button>
        </div>
      </form>
    </Modal>
  );
}

/** A line in the transaction form: the saved line it came from, as the form edits it. */
type FormLine = Omit<Split, "amount" | "categoryId" | "memo" | "payee"> & {
  categoryId: string;
  amount: string;
  memo: string;
  payee: string;
  rowKey: string;
  savedCategoryId?: string | null;
  /** The saved line's subcategory, kept as it is while its category stays (even one that no
   * longer holds), until changed on purpose. */
  savedSubcategoryId?: unknown;
  /** The line's subcategory, chosen with its category: the category alone clears it. */
  subcategoryId: string | null;
};
/** A new line carries nothing of another's. */
const newFormLine = (): FormLine => ({ categoryId: "", subcategoryId: null, amount: "", memo: "", payee: "", rowKey: id() });

/** The transaction form's kinds, as its buttons name them. */
const KIND_NAMES: Record<string, string> = { outflow: msg("Outflow"), inflow: msg("Inflow"), transfer: msg("Transfer") };

/** Whether a register row's draft holds anything typed there: beside `saved`, the transaction it edits, or, for a new one, at all. */
export function typedInRow(draft: Transaction, saved?: Transaction) {
  const said = (x: Transaction) => JSON.stringify([
    x.date, x.accountId, x.payee, x.memo ?? "", x.amount, x.status, x.flag ?? null, x.transferAccountId ?? null,
    x.splits.map((s) => [s.categoryId ?? null, s.subcategoryId ?? null, s.amount, s.memo ?? ""]),
  ]);
  if (saved) return said(saved) !== said(draft);
  return !!(draft.payee || draft.memo || draft.amount || draft.flag || draft.transferAccountId || draft.splits.some((s) => s.categoryId));
}

/**
 * The transaction form, once the engine has said where a new one starts (accounts.rs
 * `purchase_account`): an open register's account, else the first budget account, Cash then Credit.
 */
export function TransactionForm(props: Omit<Parameters<typeof TransactionFields>[0], "purchaseDefault">) {
  const view = useAccountView(props.budget, { scope: props.prefill?.accountId ?? props.defaultAccount });
  return view ? <TransactionFields {...props} purchaseDefault={view.purchaseDefault} /> : null;
}

function TransactionFields({
  budget,
  prefill,
  initial,
  purchaseDefault,
  close,
  save,
  frequency,
  title,
  saveLabel,
  isNew = !initial,
  repeatable = false,
  initialRepeat = "never",
  schedule = false,
  guided = false,
  handedOver = false,
  onCreateCategory,
}: {
  /** Creates a category named in a category field; resolves to its id, or null if cancelled. */
  onCreateCategory?: (name: string) => Promise<string | null>;
  /** A schedule's repeat (ScheduleDialog), "Once" among them, in Repeat's place. */
  frequency?: { value: string; set: (value: string) => void };
  title?: string;
  saveLabel?: string;
  budget: Budget;
  /** The transaction to edit, or the start of a new one (with `isNew`). */
  initial?: Transaction;
  isNew?: boolean;
  /** Offer "Repeat", which also creates a schedule. */
  repeatable?: boolean;
  /** A new draft's repeat choice when continuing from the inline editor. */
  initialRepeat?: string;
  /** A schedule's transaction (ScheduleDialog): it's entered uncleared, so has no cleared boxes. */
  schedule?: boolean;
  /** Opened from the guide (Add a transaction): its tour starts by itself the first time. */
  guided?: boolean;
  /** `initial` comes from the register's row with something typed there (typedInRow): closing asks at once. */
  handedOver?: boolean;
  prefill?: { accountId?: string; categoryId?: string; payee?: string; transfer?: boolean };
  defaultAccount?: string;
  /** Where a new one starts, the engine's (accountView); null when no account qualifies. */
  purchaseDefault: string | null;
  close: () => void;
  /** `repeat` is a schedule frequency, when the user chose one. */
  save: (t: Transaction, repeat?: string) => void | Promise<void>;
}) {
  const reverseTransfer =
    !!initial?.transferAccountId &&
    initial.amount > 0 &&
    !initial.splits.length;
  const initialAccount = reverseTransfer ? initial?.transferAccountId : initial?.accountId;
  const initialOther = reverseTransfer ? initial?.accountId : initial?.transferAccountId;
  // A failed save can leave this transaction in the recovery draft. Retrying updates that
  // same transaction instead of adding another one.
  const [transactionId] = useState(() => initial?.id ?? id());
  const [kind, setKind] = useState(
    initial?.transferAccountId || (!initial && prefill?.transfer)
      ? "transfer"
      : (initial?.amount ?? -1) > 0 || prefill?.categoryId === READY_TO_ASSIGN
        ? "inflow"
        : "outflow",
  );
  // An open register's account, else the first budget account, Cash then Credit; with none, the
  // person chooses.
  const [account, setAccount] = useState(initialAccount || purchaseDefault || "");
  const [other, setOther] = useState(
    initialOther ??
      budget.accounts.find((a) => a.id !== account && !a.archived)?.id ??
      "",
  );
  const [date, setDate] = useState(initial?.date ?? today());
  const [repeat, setRepeat] = useState(initialRepeat);
  const [payee, setPayee] = useState(initial?.payee ?? prefill?.payee ?? "");
  const [memo, setMemo] = useState(
    String((reverseTransfer ? initial?.transferSource?.memo ?? initial?.memo : initial?.memo) ?? ""),
  );
  const [flag, setFlag] = useState(
    String((reverseTransfer ? initial?.transferSource?.flag_color : initial?.flag) ?? ""),
  );
  const [transferFlag, setTransferFlag] = useState(
    String((reverseTransfer ? initial?.flag : initial?.transferSource?.flag_color) ?? ""),
  );
  const [transferMemo, setTransferMemo] = useState(
    String((reverseTransfer ? initial?.memo : initial?.transferSource?.memo ?? initial?.memo) ?? ""),
  );
  const [amount, setAmount] = useState(
    initial?.amount ? editableAmount(Math.abs(initial.amount)) : "",
  );
  const sourceStatus = reverseTransfer
    ? initial?.transferStatus
    : initial?.status;
  const destinationStatus = reverseTransfer
    ? initial?.status
    : initial?.transferStatus;
  const [status, setStatus] = useState<Status>(
    sourceStatus ?? (isNew && getPref("newCleared") ? "cleared" : "uncleared"),
  );
  const [transferStatus, setTransferStatus] = useState<Status>(
    destinationStatus ?? "uncleared",
  );
  // Dated ahead and not yet cleared, it's a scheduled transaction, entered on its date
  // (scheduledAhead, saveTransaction).
  const ahead = date > today() && status === "uncleared" && (kind !== "transfer" || transferStatus === "uncleared") &&
    (!initial || scheduledAhead({ ...initial, date, status, transferStatus: kind === "transfer" ? transferStatus : null }));
  // Nothing dated ahead has cleared yet: a new one dated ahead starts uncleared, whatever
  // Settings says, until a cleared box is set by hand.
  const statusSet = useRef(false);
  const pickDate = (next: string) => {
    setDate(next);
    if (!isNew || statusSet.current) return;
    setStatus(next > today() || !getPref("newCleared") ? "uncleared" : "cleared");
    setTransferStatus("uncleared");
  };
  // The lines, each the saved line it came from (all it carries: its id, what it pays back, its
  // bank ids) or a clean new one, named by `rowKey` whatever its place. `savedCategoryId` is the
  // saved line's category, whose detail (a subcategory) goes when the line's category changes.
  const [splits, setSplits] = useState<FormLine[]>(
    initial?.splits.length
      ? initial.splits.map((s) => ({
          ...s,
          rowKey: id(),
          savedCategoryId: s.categoryId,
          savedSubcategoryId: s.subcategoryId,
          subcategoryId: typeof s.subcategoryId === "string" ? s.subcategoryId : null,
          memo: s.memo ?? "",
          payee: s.payee ?? "",
          // No category means none chosen yet in a new transaction's draft, and in spending that
          // still needs one (whatever its date); otherwise it was Unassigned.
          categoryId: s.categoryId ?? (isNew || uncategorizedTest(budget, "9999-12-31")(initial, s) ? "" : READY_TO_ASSIGN),
          amount: editableAmount(s.amount * (initial.amount < 0 ? -1 : 1)),
        }))
      : [{ ...newFormLine(), categoryId: prefill?.categoryId ?? "" }],
  );
  // With one line, its category and where it came from (payeeChoice.ts): on a new transaction one
  // the payee suggested follows the payee until a category is chosen by hand. A draft from the
  // register's row comes with the row's choice.
  const [choice, setChoice] = useState<CategoryChoice>(() => {
    const own = splits.length === 1 ? splits[0].categoryId || null : null;
    const ownChild = splits.length === 1 ? splits[0].subcategoryId : null;
    if (!isNew) return opening(initial, null, own, ownChild);
    const handed = takeChoice(initial?.id);
    return handed ? restored(handed) : opening(null, own);
  });
  const lines = splits.length === 1 ? [{ ...splits[0], categoryId: choice.categoryId ?? "", subcategoryId: choice.subcategoryId ?? null }] : splits;
  // A category and its subcategory are one choice: the category alone clears the detail.
  const setLineCategory = (index: number, categoryId: string, subcategoryId: string | null = null) =>
    splits.length === 1
      ? setChoice(picked(categoryId || null, categoryId ? subcategoryId : null))
      : setSplits((rows) => rows.map((r, i) => (i === index ? { ...r, categoryId, subcategoryId: categoryId ? subcategoryId : null } : r)));
  const addLine = () => {
    if (splits.length > 1) return setSplits([...splits, newFormLine()]);
    // The first line is the one there was, with all it carries; the new one starts clean.
    setSplits([lines[0], newFormLine()]);
    setChoice({ categoryId: null, provenance: "split" });
  };
  const removeLine = (index: number) => {
    const next = splits.filter((_, i) => i !== index);
    setSplits(next);
    // One line left, even with the first taken away: its category, as that line has it.
    if (next.length === 1) {
      const categoryId = next[0].categoryId || null;
      const subcategoryId = categoryId ? next[0].subcategoryId : null;
      setChoice(isNew ? collapsed(categoryId, subcategoryId) : { categoryId, ...(subcategoryId ? { subcategoryId } : {}), provenance: "existing" });
    }
  };
  // A transfer needs a category when it crosses the budget's edge (accounts.ts onBudget).
  const outside = (x: string) => !budget.accounts.some((a) => a.id === x && onBudget(a));
  const needsCategory = kind !== "transfer" || outside(account) !== outside(other);
  const tracking = outside(account);
  // Whether a line can carry a subcategory: spending or a refund with a budget side.
  const owner = { accountId: account, transferAccountId: kind === "transfer" ? other || null : null };
  const carries = (line?: { transferAccountId?: string | null }) =>
    subcategoryIndex(budget).carries(owner, kind === "transfer" ? undefined : line?.transferAccountId);
  // A new transaction's category comes from the engine's suggestions for its payee, looked up
  // when a payee is committed: chosen in the list, typed and left, or saved.
  const choices = usePayeeChoices(isNew ? budget : null);
  const payeeText = useRef(payee);
  const [committedPayee, setCommittedPayee] = useState(payee);
  const keyFor = (name: string) =>
    lookupKey(contextOf(budget, account, kind === "transfer" ? other || "transfer" : null), kind === "inflow" ? "inflow" : "outflow", name);
  const commit = (name: string) => {
    setCommittedPayee(name);
    setChoice((c) => committed(c, keyFor(name), choices));
  };
  // Money in or out, another account or a transfer: look the committed payee up again.
  const lookup = keyFor(committedPayee);
  useEffect(() => setChoice((c) => reevaluated(c, lookup, choices)), [lookup]);
  useEffect(() => {
    if (choices) setChoice((c) => (c.pending ? reevaluated(c, c.pending, choices) : c));
  }, [choices]);
  useEffect(() => publishEditorChoice("form", isNew ? { ...choice, payee: committedPayee,
    purchase: kind !== "transfer" && splits.length === 1 ? purchaseDraft({
      purchaseId: transactionId, account, date, payee, memo, status, flag, category: choice.categoryId ?? "",
      child: choice.subcategoryId ?? "", unassigned: choice.categoryId === READY_TO_ASSIGN, repeat,
      direction: kind === "inflow" ? "in" : "out", amountExpression: amount,
    }, () => evaluateAmount(amount)) : undefined,
  } : null), [choice, committedPayee, isNew, kind, splits.length, transactionId, account, date, payee, memo, status, flag, repeat, amount]);
  useEffect(() => () => publishEditorChoice("form", null), []);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const saving = useRef(false);
  const submit = async (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (saving.current || !e.currentTarget.reportValidity()) return;
    try {
      // An untouched suggestion answers the payee as it is now (typed and saved straight away).
      const final = kind === "transfer" ? choice : savedChoice(choice, keyFor(payeeText.current), choices);
      if (final !== choice) setChoice(final);
      const rows = splits.length === 1 ? [{ ...splits[0], categoryId: final.categoryId ?? "", subcategoryId: final.subcategoryId ?? null }] : splits;
      const suggested = splits.length === 1 && final.provenance === "suggested";
      const total = evaluateAmount(amount);
      if (total < 0)
        throw new Error(t("Enter a non-negative transaction amount."));
      const sign =
        kind === "inflow" ||
        (kind === "transfer" &&
          initial &&
          initial.amount > 0 &&
          initial.splits.length)
          ? 1
          : -1;
      if (kind === "transfer" && (!other || other === account))
        throw new Error(t("Choose a different account for this transfer."));
      // Spending can be saved with no category, as in YNAB: it says "Needs a category" until it
      // has one (uncategorized.ts).
      const parsed = !needsCategory
        ? []
        : rows.map(({ unassigned: _, rowKey: _row, savedCategoryId, savedSubcategoryId, subcategoryId, ...s }) => {
            const categoryId =
              s.transferAccountId && outside(s.transferAccountId) === tracking
                ? null
                : s.categoryId === "__rta"
                  ? null
                  : s.categoryId || null;
            const transferAccountId = s.transferAccountId ? (kind === "transfer" ? null : s.transferAccountId) : undefined;
            // The detail chosen with the category: kept when it holds here, or when it's the
            // saved line's own under the category it had; a suggestion's only while active.
            const child = categoryId
              ? childToSave(
                  budget,
                  { accountId: account, transferAccountId: kind === "transfer" ? other : null },
                  { categoryId, subcategoryId, transferAccountId: transferAccountId ?? null },
                  { categoryId: savedCategoryId, subcategoryId: savedSubcategoryId },
                  { activeOnly: suggested },
                )
              : null;
            return {
              ...s,
              ...(child ? { subcategoryId: child } : {}),
              // Unassigned chosen is marked, so it isn't mistaken for none chosen (uncategorized.ts).
              ...(s.categoryId === READY_TO_ASSIGN ? { unassigned: true } : !s.categoryId ? { unassigned: false } : {}),
              categoryId,
              ...(s.transferAccountId
                ? {
                    transferAccountId,
                    transferStatus: s.transferStatus ?? "uncleared",
                  }
                : {}),
              amount: (rows.length === 1 ? total : evaluateAmount(s.amount)) * sign,
            };
          });
      if (
        needsCategory &&
        parsed.reduce((n, s) => n + s.amount, 0) !== total * sign
      )
        throw new Error(t("The split amounts must equal the transaction total."));
      const frequency = repeatable && repeat !== "never" ? repeat : undefined;
      const transaction: Transaction = {
        ...initial,
        id: transactionId,
        date,
        accountId: account,
        payee: kind === "transfer" ? "" : payee.trim(),
        memo,
        flag: flag || null,
        transferSource:
          kind === "transfer"
            ? {
                ...initial?.transferSource,
                memo: transferMemo,
                flag_color: transferFlag || null,
              }
            : null,
        amount: total * sign,
        status,
        splits: parsed,
        transferAccountId: kind === "transfer" ? other : null,
        transferStatus: kind === "transfer" ? transferStatus : null,
      };
      for (const line of transaction.splits) {
        if (line.amount <= 0 || line.transferAccountId || transaction.transferAccountId || tracking) {
          delete line.reimburses;
          delete line.reimbursementDeposit;
        }
      }
      saving.current = true;
      setBusy(true);
      setError("");
      // A new single-line entry whose category was cleared on purpose keeps it cleared (brief 03b).
      const saved = keepingCleared(transaction, final, !!isNew && kind !== "transfer" && splits.length === 1);
      await (frequency ? save(saved, frequency) : save(saved));
    } catch (e) {
      setError(errorText(e));
    } finally {
      saving.current = false;
      setBusy(false);
    }
  };
  const kinds = ["outflow", "inflow", "transfer"];
  const kindName = (k: string) => t(KIND_NAMES[k] ?? k);
  const kindIcon = (k: string, size = 15) =>
    k === "outflow" ? <ArrowUpRight size={size} /> : k === "inflow" ? <ArrowDownLeft size={size} /> : <ArrowLeftRight size={size} />;
  const pickKind = (k: string) => {
    setKind(k);
    setError("");
  };
  const accountField = (
    <label>
      <span>
        {kind === "transfer"
          ? initial && initial.amount > 0 && initial.splits.length
            ? t("To account")
            : t("From account")
          : t("Account")}
      </span>
      <select value={account} onChange={(e) => setAccount(e.target.value)}>
        {!account && <option value="">{t("Choose an account.")}</option>}
        {budget.accounts
          .filter((a) => !a.archived || a.id === initialAccount)
          .map((a) => (
            <option key={a.id} value={a.id}>
              {a.name}
            </option>
          ))}
      </select>
    </label>
  );
  const dateField = (
    <label>
      <span>{t("Date")}</span>
      <DateInput required value={date} onChange={pickDate} />
    </label>
  );
  const repeatField = frequency ? (
    <label>
      <span>{t("Repeat")}</span>
      <select aria-label={t("Repeat frequency")} value={frequency.value} onChange={(e) => frequency.set(e.target.value)}>
        {Object.entries(frequencies).map(([v, n]) => (
          <option key={v} value={v}>
            {t(n)}
          </option>
        ))}
      </select>
    </label>
  ) : (
    repeatable && (
      <label>
        <span>{t("Repeat")}</span>
        <select aria-label={t("Repeat")} value={repeat} onChange={(e) => setRepeat(e.target.value)}>
          <option value="never">{ahead ? t("Once") : t("Never")}</option>
          {Object.entries(frequencies)
            .filter(([v]) => v !== "never")
            .map(([v, n]) => (
              <option key={v} value={v}>
                {t(n)}
              </option>
            ))}
        </select>
      </label>
    )
  );
  const whoField =
    kind === "transfer" ? (
      <label>
        <span>{initial && initial.amount > 0 && initial.splits.length ? t("From account") : t("To account")}</span>
        <select value={other} onChange={(e) => setOther(e.target.value)}>
          <option value="">{t("Choose account")}</option>
          {budget.accounts
            .filter((a) => a.id !== account && (!a.archived || a.id === initialOther))
            .map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
        </select>
      </label>
    ) : (
      <div
        className="field"
        data-form-stop="payee"
        onBlur={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget as Node | null)) commit(payeeText.current);
        }}
      >
        <span>{t("Payee")}</span>
        <PayeeInput
          budget={budget}
          value={payee}
          onChange={(text) => {
            setPayee(text);
            payeeText.current = text;
            setChoice(typed);
          }}
          placeholder={t("Who was it for?")}
          // Its saved default, else its latest category, for an untouched category; one with none
          // clears what an earlier payee suggested.
          onPick={(info) => commit(info.name)}
        />
      </div>
    );
  const amountField = (
    <label data-form-stop="amount">
      {t("Amount ({currency})", { currency: budget.currency })}
      <PrivateAmountInput required inputMode="decimal" placeholder={editableAmount(0)} value={amount} onChange={(e) => setAmount(e.target.value)} />
    </label>
  );
  // The tour lights the whole of it for the category, then the Split button in it.
  const categoryField = needsCategory && (
    <div className="split-section" data-form-stop="category">
      <div className="split-label">
        {splits.length > 1 ? t("SPLIT CATEGORIES") : t("CATEGORY")}
        <button
          type="button"
          className="text-button"
          data-form-stop="split"
          onClick={addLine}
        >
          <Plus size={14} />
          {t("Split transaction")}
        </button>
      </div>
      {lines.map((s, index) => (
        <div className="split-row" key={s.rowKey}>
          <CategoryPicker
            budget={budget}
            label={t("Category {number}", { number: index + 1 })}
            value={s.categoryId || null}
            onChange={(categoryId) => setLineCategory(index, categoryId ?? "")}
            subcategories={{ value: s.subcategoryId, eligible: carries(s), onChange: (categoryId, subcategoryId) => setLineCategory(index, categoryId, subcategoryId) }}
            onClear={() => setLineCategory(index, "")}
            onCreate={
              onCreateCategory &&
              ((name) =>
                void onCreateCategory(name).then((categoryId) => {
                  if (categoryId) setLineCategory(index, categoryId);
                }))
            }
            readyToAssign={kind === "inflow" ? t(INCOME) : s.categoryId === READY_TO_ASSIGN ? t(FROM_UNASSIGNED) : false}
            readyToAssignLast={kind !== "inflow"}
            includeHidden
            includePayment={!!budget.categories.find((c) => c.id === s.categoryId)?.paymentAccountId}
            placeholder={kind === "inflow" ? t(INCOME) : t("Choose a category")}
          />
          {splits.length > 1 && kind !== "transfer" && (
            <>
              <select
                aria-label={t("Transfer account {number}", { number: index + 1 })}
                value={s.transferAccountId ?? ""}
                onChange={(e) =>
                  setSplits((rows) =>
                    rows.map((r, i) =>
                      i === index
                        ? { ...r, transferAccountId: e.target.value || null, transferStatus: r.transferStatus ?? "uncleared" }
                        : r,
                    ),
                  )
                }
              >
                <option value="">{t("No transfer")}</option>
                {budget.accounts
                  .filter((a) => a.id !== account && (!a.archived || a.id === s.transferAccountId))
                  .map((a) => (
                    <option key={a.id} value={a.id}>
                      {t("Transfer: {account}", { account: a.name })}
                    </option>
                  ))}
              </select>
              {s.transferAccountId && (
                <select
                  aria-label={t("Transfer status {number}", { number: index + 1 })}
                  value={s.transferStatus ?? "uncleared"}
                  onChange={(e) =>
                    setSplits((rows) =>
                      rows.map((r, i) => (i === index ? { ...r, transferStatus: e.target.value as Status } : r)),
                    )
                  }
                >
                  <option value="uncleared">{t("Uncleared")}</option>
                  <option value="cleared">{t("Cleared")}</option>
                  <option value="reconciled">{t("Reconciled")}</option>
                </select>
              )}
            </>
          )}
          {splits.length > 1 && (
            <>
              <PrivateAmountInput
                aria-label={t("Split amount {number}", { number: index + 1 })}
                inputMode="decimal"
                placeholder={editableAmount(0)}
                value={s.amount}
                onChange={(e) => setSplits((rows) => rows.map((r, i) => (i === index ? { ...r, amount: e.target.value } : r)))}
              />
              <input
                aria-label={t("Split memo {number}", { number: index + 1 })}
                placeholder={t("Split memo")}
                value={s.memo}
                onChange={(e) => setSplits((rows) => rows.map((r, i) => (i === index ? { ...r, memo: e.target.value } : r)))}
              />
              <input
                aria-label={t("Split payee {number}", { number: index + 1 })}
                placeholder={t("Split payee")}
                value={s.payee}
                onChange={(e) => setSplits((rows) => rows.map((r, i) => (i === index ? { ...r, payee: e.target.value } : r)))}
              />
              <button
                type="button"
                className="icon-button"
                aria-label={t("Remove split {number}", { number: index + 1 })}
                onClick={() => removeLine(index)}
              >
                <X size={15} />
              </button>
            </>
          )}
        </div>
      ))}
      {splits.length > 1 && (
        <p className="help">{t("Split amounts must add up to the total above. Use a negative split for a refund within a purchase.")}</p>
      )}
      {/* What a category does here, where people get it wrong (docs/plans/learn-the-method-2.md). */}
      {kind === "inflow" &&
        lines.some((s) => s.categoryId && s.categoryId !== READY_TO_ASSIGN && !budget.categories.find((c) => c.id === s.categoryId)?.paymentAccountId) && (
          <p className="help guide-form-hint">{t("Money in with a category is a refund to it. Pay and other income go to Unassigned.")}</p>
        )}
      {kind === "transfer" && !tracking && outside(other) && (
        <p className="help guide-form-hint">{t("This leaves your budget, so it needs a category, like spending.")}</p>
      )}
    </div>
  );
  const flags = flagsOf(budget);
  const flagField = (
    <label>
      <span>{t("Flag")}</span>
      <select value={flag} onChange={(e) => setFlag(e.target.value)}>
        <option value="">{t("None")}</option>
        {flags.map(([f, name]) => (
          <option key={f} value={f}>
            {name}
          </option>
        ))}
      </select>
    </label>
  );
  const transferFlagField = kind === "transfer" && (
    <label>
      <span>{t("Other account’s flag")}</span>
      <select value={transferFlag} onChange={(e) => setTransferFlag(e.target.value)}>
        <option value="">{t("None")}</option>
        {flags.map(([f, name]) => (
          <option key={f} value={f}>
            {name}
          </option>
        ))}
      </select>
    </label>
  );
  const transferMemoField = kind === "transfer" && (
    <label>
      <span>{t("Other account’s memo")}</span>
      <textarea value={transferMemo} onChange={(e) => setTransferMemo(e.target.value)} />
    </label>
  );
  const memoField = (
    <label>
      <span>
        {t("Memo")}<span className="optional">{t("optional")}</span>
      </span>
      <textarea
        rows={2}
        maxLength={5000}
        placeholder={t("Anything you want to remember")}
        value={memo}
        onChange={(e) => setMemo(e.target.value)}
      />
    </label>
  );
  const clearedFields = !schedule && (
    <div className="button-row" data-form-stop="cleared">
      <label className="checkbox-label">
        <input
          type="checkbox"
          checked={status !== "uncleared"}
          onChange={(e) => {
            statusSet.current = true;
            setStatus(e.target.checked ? "cleared" : "uncleared");
          }}
        />
        {kind === "transfer" ? t("Cleared in source account") : t("Cleared at the bank")}
      </label>
      {kind === "transfer" && (
        <label className="checkbox-label">
          <input
            type="checkbox"
            checked={transferStatus !== "uncleared"}
            onChange={(e) => {
              statusSet.current = true;
              setTransferStatus(e.target.checked ? "cleared" : "uncleared");
            }}
          />
          {t("Cleared in destination")}
        </label>
      )}
    </div>
  );
  const notes = (
    <>
      {(initial?.status === "reconciled" || initial?.transferStatus === "reconciled") && (
        <p className="help warning-text">
          {t("This transaction is reconciled. Changing its amount, date, or account changes previously reconciled history.")}
        </p>
      )}
      {error && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
    </>
  );
  const actions = (
    <div className="modal-actions">
      <CancelButton />
      <button className="primary" disabled={busy}>
        <BusyLabel busy={busy} idle={saveLabel ?? (ahead ? t("Schedule") : isNew ? t("Add transaction") : t("Update transaction"))} working={t("Saving…")} />
      </button>
    </div>
  );
  const heading = title ?? (isNew ? t("New transaction") : t("Edit transaction"));
  return (
    <Modal title={heading} close={close} help={<FormHelpButton form="transaction" guided={guided} />}>
      <Unsaved
        typed={handedOver}
        draft={[
          kind, account, other, date, repeat, frequency?.value, payee, memo, flag, transferFlag, transferMemo, amount, status, transferStatus,
          // A category its payee suggested isn't the person's: it comes in by itself.
          choice.provenance === "suggested" ? [null, null] : [choice.categoryId, choice.subcategoryId ?? null],
          splits.map((s) => [s.categoryId, s.subcategoryId, s.amount, s.memo, s.payee]),
        ]}
      />
      <form onSubmit={submit}>
        <div className="segmented">
          {kinds.map((k) => (
            // What makes it a transfer, for the form's tour.
            <button type="button" key={k} className={kind === k ? "selected" : ""} data-form-stop={k === "transfer" ? "transfer" : undefined} onClick={() => pickKind(k)}>
              {kindIcon(k)} {kindName(k)}
            </button>
          ))}
        </div>
        <div className="form-grid tx-where">
          {accountField}
          {dateField}
          {repeatField}
        </div>
        <div className="form-grid tx-who">
          {whoField}
          {amountField}
        </div>
        {categoryField}
        {flagField}
        {transferFlagField}
        {transferMemoField}
        {memoField}
        {clearedFields}
        {notes}
        {actions}
      </form>
    </Modal>
  );
}

/** What a new schedule starts from: its transaction, when it's next due, the date it repeats from and how often. */
export type ScheduleStart = { transaction: Transaction; nextDate: string; anchorDate: string; frequency: string };

/**
 * Edits a scheduled transaction, or makes a new one (`schedule` left out): its transaction, its
 * next date and how often it repeats ("Once" for a one-time one). `save` stores it; one dated
 * today or earlier is entered then (saveSchedule).
 */
export function ScheduleDialog({
  budget,
  schedule,
  start,
  defaultAccount,
  save,
  close,
  onCreateCategory,
}: {
  budget: Budget;
  schedule?: Schedule;
  /** A new one's fields filled in, to check and save (Repeating.tsx). */
  start?: ScheduleStart;
  /** A new one's account: the register it was made from. */
  defaultAccount?: string;
  save: (s: Schedule) => void | Promise<void>;
  close: () => void;
  onCreateCategory?: (name: string) => Promise<string | null>;
}) {
  const [frequency, setFrequency] = useState(schedule?.frequency ?? start?.frequency ?? "monthly");
  // A new one starts tomorrow, the soonest it can wait for.
  const [draft] = useState<Transaction>(
    () => {
      if (start) {
        // Its category goes in as chosen, with its subcategory: the payee doesn't suggest another.
        const [line] = start.transaction.splits;
        if (line?.categoryId) handChoice(start.transaction.id, picked(line.categoryId, typeof line.subcategoryId === "string" ? line.subcategoryId : null));
        return start.transaction;
      }
      return schedule?.transaction ?? {
        id: id(),
        date: "",
        // The transaction form starts it where a purchase in that register would.
        accountId: "",
        payee: "",
        memo: "",
        amount: 0,
        status: "uncleared",
        splits: [],
        transferAccountId: null,
        transferStatus: null,
      };
    },
  );
  const tomorrow = (() => {
    const d = new Date();
    d.setDate(d.getDate() + 1);
    return d.toLocaleDateString("en-CA");
  })();
  return (
    <TransactionForm
      budget={budget}
      initial={{ ...draft, date: schedule?.nextDate ?? start?.nextDate ?? tomorrow }}
      isNew={!schedule}
      defaultAccount={defaultAccount}
      close={close}
      onCreateCategory={onCreateCategory}
      title={schedule ? t("Scheduled transaction") : t("New scheduled transaction")}
      schedule
      saveLabel={t("Save schedule")}
      frequency={{ value: frequency, set: setFrequency }}
      save={async (tx) => {
        await save({
          paused: false,
          ...schedule,
          id: schedule?.id ?? tx.id,
          transaction: tx,
          nextDate: tx.date,
          // A new next date starts the pattern again from there.
          anchorDate: (schedule ?? start)?.nextDate === tx.date ? (schedule ?? start)!.anchorDate : tx.date,
          frequency,
        });
        close();
      }}
    />
  );
}

export function ReconcileForm({
  account,
  cleared,
  money,
  close,
  save,
}: {
  account: Account;
  cleared: number;
  money: (n: number) => string;
  close: () => void;
  save: (balance: number) => Promise<void>;
}) {
  const [balance, setBalance] = useState(editableAmount(cleared));
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  let difference = 0;
  try {
    difference = evaluateAmount(balance) - cleared;
  } catch {
    /* validated on submit */
  }
  return (
    <Modal title={t("Reconcile {account}", { account: account.name })} close={close}>
      <Unsaved draft={balance} />
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          if (busy) return;
          setBusy(true);
          try {
            await save(evaluateAmount(balance));
          } catch (e) {
            setError(errorText(e));
            setBusy(false);
          }
        }}
      >
        <p>
          {t("Your cleared balance is {balance}. Compare it with the bank’s posted balance, excluding pending transactions.", {
            balance: <strong>{money(cleared)}</strong>,
          })}
        </p>
        <label>
          {t("Bank balance")}
          <PrivateAmountInput
            required
            inputMode="decimal"
            disabled={busy}
            value={balance}
            onChange={(e) => setBalance(e.target.value)}
          />
        </label>
        {difference !== 0 ? (
          <div className="tip warning">
            {t("Difference: {amount}. Continuing creates a clearly labeled reconciliation adjustment in Unassigned. Review missing transactions first if this difference is unexpected.", {
              amount: <strong>{money(difference)}</strong>,
            })}
          </div>
        ) : (
          <div className="tip">{t("Balances match. All cleared entries will be marked reconciled.")}</div>
        )}
        {error && <p className="form-error">{error}</p>}
        <div className="modal-actions">
          <CancelButton />
          <button className="primary" disabled={busy}>
            <BusyLabel busy={busy} idle={difference ? t("Add adjustment & reconcile") : t("Finish reconciliation")} working={t("Reconciling…")} />
          </button>
        </div>
      </form>
    </Modal>
  );
}
