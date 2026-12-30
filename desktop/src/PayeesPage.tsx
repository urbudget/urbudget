import { useEffect, useId, useMemo, useRef, useState, type CSSProperties, type FormEvent, type ReactNode } from "react";
import { Pencil, Plus, Search, Trash2, X } from "lucide-react";
import { useEditorCheckpoint } from "./editorCheckpoint";
import { LeaveGuard } from "./forms";
import { CancelButton, Unsaved } from "./Unsaved";
import { api } from "./bridge";
import { workflow } from "./steps";
import type { Transform } from "./useBudget";
import { normalizePayee, placeholder as placeholderCategory } from "./bankNames";
import { ChildSelect, pairLabel } from "./ChildSelect";
import { subcategoryIndex, subcategoryName, subcategoryPath } from "./categories";
import type { PayeeRulePreview } from "./engineReads";
import { payeeRuleSuggestion, usePayeeDetail, usePayeeList, warmPayeeDetail, warmPayeeList, type PayeeRow, type PayeeUsage, type RecentLine } from "./payees";
import { NEEDS_CATEGORY } from "./uncategorized";
import { Bar, Steady, usePageData, warmPage, type WarmOptions } from "./ui/page";
import { CategoryPicker, Combobox, PayeeInput, READY_TO_ASSIGN, Reveal, Tabs, useToast, useVirtualRows } from "./ui";
import { errorText, formatDate, money, tone } from "./format";
import { codeOf } from "./engineCall";
import { Cols, tableWidth, useColumns } from "./ui/columns";
import { id, type Budget } from "./types";
import { formatCount, list as listOf, t, tn } from "./i18n";
import "./pages.css";
import { SearchEverywhere } from "./search/SearchHost";

type Props = {
  budgetId?: string;
  budget: Budget;
  edit: (fn: (b: Budget) => void) => void;
  transform: Transform;
  undo?: () => void;
  /** Opens a transaction in its account's register. */
  onOpen?: (transaction: { transactionId: string; accountId: string }) => void;
};
type Rule = NonNullable<Budget["payeeRules"]>[number];

const num = formatCount;
const transactions = (n: number) => tn(n, "{count} transaction", "{count} transactions", { count: num(n) });

const rulePreview = (budget: Budget, ruleIds?: string[]) =>
  [
    "payeeRulePreview",
    ruleIds?.join("\n") ?? null,
    (signal: AbortSignal) => api.payeeRulePreview(budget, ruleIds ? { ruleIds } : {}, signal),
    [budget.transactions, budget.payeeRules, budget.payees, budget.subcategories, budget.categories],
  ] as const;
const bankTexts = (budget: Budget, payee: string) =>
  ["payeeRuleSuggestion", payee, (signal: AbortSignal) => payeeRuleSuggestion(budget, { payee }, signal), [budget]] as const;
const rulesFor = (budget: Budget, payee: string | null) => (budget.payeeRules ?? []).filter((r) => r.payee === payee);

/**
 * Works the page out ahead (App, once the window settles), so it opens whole: the payees, the first
 * one's details, and what the rules would change. Returns what stops it.
 */
export function warmPayees(budget: Budget, options?: WarmOptions): () => void {
  const first = ([payee]: PayeeRow[]) => {
    if (!payee) return [];
    const ruleIds = rulesFor(budget, payee.name).map((r) => r.id);
    const next = { ...options, after: 0 };
    return [
      warmPayeeDetail(budget, payee.name, next),
      warmPage(...bankTexts(budget, payee.name), next),
      ...(ruleIds.length ? [warmPage(...rulePreview(budget, ruleIds), next)] : []),
    ];
  };
  const stops = [warmPayeeList(budget, options, first), warmPage(...rulePreview(budget), options)];
  return () => stops.forEach((stop) => stop());
}

/**
 * What running the rules again (only `ruleIds`, if given) would change, from the engine's one
 * logic (payee_rules.rs), read again as the budget changes, or when asked (`reread`, after the
 * engine refused a count gone stale). Null until read, and for no rules.
 */
function useRulePreview(budget: Budget, ruleIds?: string[]) {
  const [name, scope, load, deps] = rulePreview(budget, ruleIds);
  const read = usePageData(name, scope, ruleIds && !ruleIds.length ? null : load, deps);
  const known = (ruleIds && !ruleIds.length) || !!read.data || !!read.error;
  return [read.error ? null : (read.data ?? null), read.reload, known] as const;
}

/** Runs the payee rules again over earlier transactions (only `ruleIds`, if given), as the
 * preview the person saw said: a preview the budget has moved past is refused (STALE_PREVIEW,
 * never a review), the count is read again (`reread`) and the engine's words say to check it. */
function useReapply({ transform, undo }: Pick<Props, "transform" | "undo">) {
  const toast = useToast();
  return async (shown: PayeeRulePreview, ruleIds?: string[], reread?: () => void) => {
    const count = shown.count;
    try {
      await transform([workflow({ type: "reapplyPayeeRules", ...(ruleIds && { ruleIds }), confirmedPreviewKey: shown.previewKey })]);
      toast({
        message: tn(count, "Updated {count} transaction.", "Updated {count} transactions.", { count: num(count) }),
        action: undo ? { label: t("Undo"), onClick: undo } : undefined,
      });
    } catch (e) {
      if (codeOf(e) === "STALE_PREVIEW") reread?.();
      toast({ message: errorText(e), tone: "error" });
    }
  };
}
const describeUsage = (u: PayeeUsage) =>
  listOf(
    [
      transactions(u.transactions),
      u.schedules ? tn(u.schedules, "{count} schedule", "{count} schedules", { count: num(u.schedules) }) : "",
      u.rules ? tn(u.rules, "{count} rule", "{count} rules", { count: num(u.rules) }) : "",
    ].filter(Boolean),
  );

export function Payees(props: Props) {
  const { budget } = props;
  const [tab, setTab] = useState<"payees" | "rules">("payees");
  const list = usePayeeList(budget);
  // What the rules would change is read with the page, so their tab opens with it.
  const pending = useRulePreview(budget);
  // A budget with nothing in it has nobody to wait for.
  const payees = list.data ?? (budget.transactions.length || budget.payees?.length ? undefined : NOBODY);
  return (
    <div className="page payees-page">
      <div className="page-intro">
        <p>{t("Tidy up payee names, give payees a default category, and tell UrBudget the names your bank uses for them.")}</p>
      </div>
      <Tabs<"payees" | "rules">
        label={t("Payees and rules")}
        value={tab}
        onChange={setTab}
        tabs={[
          { id: "payees", label: t("Payees"), count: payees?.length ?? null },
          { id: "rules", label: t("Import rules"), count: budget.payeeRules?.length ?? 0 },
        ]}
      />
      {tab === "rules" ? (
        <RuleList {...props} pending={pending} />
      ) : list.error && !list.data ? (
        <p className="form-error" role="alert">
          {list.error} <button className="link-button" onClick={list.reload}>{t("Try again")}</button>
        </p>
      ) : (
        <PayeeManager {...props} listed={payees} />
      )}
    </div>
  );
}

const NOBODY: PayeeRow[] = [];
/** `listed`: undefined until they're read, when the page is laid out as it will be. */
function PayeeManager({ budgetId = "", budget, transform, undo, onOpen, listed }: Props & { listed: PayeeRow[] | undefined }) {
  const payees = listed ?? NOBODY;
  const toast = useToast();
  const [search, setSearch] = useState("");
  const [selected, setSelected] = useState<string | null>(null);
  const [newName, setNewName] = useState("");
  const [mergeInto, setMergeInto] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEditorCheckpoint(budgetId, newName || mergeInto ? "payee" : null, {payees: budget.payees}, e => toast({message:errorText(e),tone:"error"}), {selected,newName,mergeInto}, ".payees-page input, .payees-page select");
  const shown = useMemo(() => {
    const q = search.trim().toLowerCase();
    return q ? payees.filter((p) => p.name.toLowerCase().includes(q)) : payees;
  }, [payees, search]);
  // The list and a payee's details, the first payee's until another is picked.
  const current = payees.find((p) => p.name === selected) ?? shown[0] ?? null;
  const list = useRef<HTMLUListElement>(null);
  const listId = useId();
  const [cursor, setCursor] = useState(0);
  const rowHeight = 48;
  const inView = useVirtualRows(list, shown.length, rowHeight);
  const activeIndex = Math.min(cursor, shown.length - 1);
  useEffect(() => {
    setCursor(0);
    if (list.current) {
      list.current.scrollTop = 0;
      list.current.dispatchEvent(new Event("scroll"));
    }
  }, [search]);
  const categoryName = useMemo(() => new Map(budget.categories.map((c) => [c.id, c.name])), [budget.categories]);
  const accountName = useMemo(() => new Map(budget.accounts.map((a) => [a.id, a.name])), [budget.accounts]);
  // The payee's total, latest transactions and what renaming it would change, from the engine.
  const read = usePayeeDetail(budget, current?.name ?? null);
  const detail = read.data;
  const shownDetail = detail && detail.name === current?.name ? detail : null;
  const recent = shownDetail?.recent ?? [];
  // A recent transaction's category as the register names its line: with its subcategory, or what
  // a line with none is (Unassigned's, spending that needs a category, or neither).
  const lineName = (line: RecentLine) => {
    if (line.lines > 1) return t("Split ({count})", { count: line.lines });
    if (!line.lines) return "";
    if (!line.categoryId) return line.unassigned ? t("Unassigned") : line.needsCategory ? t(NEEDS_CATEGORY) : "";
    // A placeholder category (an import's "Uncategorized") still needs one (ledger::needs_category),
    // as the register says, rather than its stored English name.
    if (line.needsCategory) return t(NEEDS_CATEGORY);
    const parent = categoryName.get(line.categoryId);
    if (parent === undefined) return t("Deleted category");
    const index = subcategoryIndex(budget);
    const child = line.subcategoryId ? index.get(line.subcategoryId) : undefined;
    return child ? subcategoryPath(parent, subcategoryName(index, child)) : parent;
  };
  const stored = budget.payees?.find((p) => p.name === current?.name);
  // What its bank names come with, read here so that the payee shows once, whole.
  const names = useBankNames(budget, current?.name ?? null);
  // Only a payee just picked is waited for: an edit to the one on screen shows as it's made.
  const whole = useRef<string | null>(null);
  if (current && (shownDetail || read.error) && names.ready) whole.current = current.name;
  const arriving = !listed || (!!current && whole.current !== current.name);
  const pick = (name: string) => {
    setSelected(name);
    setNewName("");
    setMergeInto(null);
  };
  const undoable = (message: string) => toast({ message, action: undo ? { label: t("Undo"), onClick: undo } : undefined });
  const rename = async (from: string, to: string, merging: boolean) => {
    const target = to.trim();
    if (!target || target === from) return;
    const usage = shownDetail && from === shownDetail.name ? describeUsage(shownDetail.usage) : "";
    setBusy(true);
    try {
      // A rename into a name in use merges them, keeping the one with a default category (workflows.rs).
      await transform([workflow({ type: "renamePayee", from, to: target })]);
      pick(target);
      undoable(
        merging
          ? t("Merged {from} into {to} ({usage}).", { from, to: target, usage })
          : t("Renamed {from} to {to}.", { from, to: target }),
      );
    } catch (e) {
      toast({ message: errorText(e), tone: "error" });
    } finally {
      setBusy(false);
    }
  };
  // A default is a pair: a new category drops the old subcategory, and the engine keeps the two
  // together (payee_rules::save_payee).
  const saveDefault = async (name: string, change: { categoryId?: string | null; subcategoryId?: string | null }) => {
    const saved = budget.payees?.find((p) => p.name === name);
    if (!saved && !change.categoryId) return;
    try {
      await transform([workflow({ type: "savePayee", record: { id: saved?.id ?? id(), name, ...change } })]);
      const categoryId = "categoryId" in change ? change.categoryId : saved?.categoryId;
      const child = "subcategoryId" in change ? change.subcategoryId : null;
      undoable(
        categoryId
          ? t("{name} now defaults to {category}.", {
              name,
              category: categoryId === READY_TO_ASSIGN ? t("Unassigned") : String(pairLabel(budget, categoryId, child)),
            })
          : t("{name} no longer has a default category.", { name }),
      );
    } catch (e) {
      toast({ message: errorText(e), tone: "error" });
    }
  };
  const setDefault = (name: string, categoryId: string | null) => void saveDefault(name, { categoryId });
  const exists = (name: string) => payees.some((p) => p.name === name.trim());
  const usage = shownDetail?.usage ?? null;
  return (
    <div className="payee-manager">
      <section className="payee-list panel flush" aria-label={t("Payees")}>
        <label className="search">
          <Search size={15} />
          <input aria-label={t("Search payees")} placeholder={t("Search payees")} value={search} onChange={(e) => setSearch(e.target.value)} data-local-search
            onKeyDown={(e) => { if (e.key === "ArrowDown") { e.preventDefault(); list.current?.focus(); } }} />
        </label>
        <SearchEverywhere text={search} />
        <ul ref={list} role="listbox" aria-label={t("Payee list")} tabIndex={0}
          aria-activedescendant={activeIndex >= 0 ? `${listId}-${activeIndex}` : undefined}
          onKeyDown={(e) => {
            const moves: Record<string, number> = { ArrowDown: activeIndex + 1, ArrowUp: activeIndex - 1, Home: 0, End: shown.length - 1 };
            if (e.key in moves && shown.length) {
              e.preventDefault();
              const next = Math.max(0, Math.min(shown.length - 1, moves[e.key]));
              setCursor(next);
              const el = e.currentTarget;
              const height = el.clientHeight || 600;
              if (next * rowHeight < el.scrollTop) el.scrollTop = next * rowHeight;
              else if ((next + 1) * rowHeight > el.scrollTop + height) el.scrollTop = (next + 1) * rowHeight - height;
              el.dispatchEvent(new Event("scroll"));
            } else if ((e.key === "Enter" || e.key === " ") && shown[activeIndex]) {
              e.preventDefault(); pick(shown[activeIndex].name);
            }
          }}>
          {inView.before > 0 && <li role="presentation" aria-hidden className="payee-spacer" style={{ height: inView.before }} />}
          {shown.slice(inView.start, inView.end).map((p, offset) => (
            <li
              key={p.name}
              id={`${listId}-${inView.start + offset}`}
              role="option"
              aria-posinset={inView.start + offset + 1}
              aria-setsize={shown.length}
              aria-selected={p.name === current?.name}
              className={`${p.name === current?.name ? "selected" : ""}${inView.start + offset === activeIndex ? " cursor" : ""}`}
              style={{ height: rowHeight }}
              onClick={() => { setCursor(inView.start + offset); pick(p.name); }}
            >
              <span>{p.name}</span>
              <small>
                {p.count && p.last ? `${transactions(p.count)} · ${formatDate(p.last)}` : t("Not used yet")}
                {p.defaultCategory !== null && ` · ${t("default set")}`}
              </small>
            </li>
          ))}
          {inView.after > 0 && <li role="presentation" aria-hidden className="payee-spacer" style={{ height: inView.after }} />}
          {!listed && <PayeeRows most={Math.max(budget.transactions.length, budget.payees?.length ?? 0)} height={rowHeight} />}
          {listed && !shown.length && <li className="muted empty">{t("No payees match.")}</li>}
        </ul>
      </section>
      {current || !listed ? (
        <Steady waiting={arriving} room={<PayeeRoom />}>
        {current && <section className="payee-detail panel" aria-label={t("Payee {name}", { name: current.name })}>
          <div className="payee-head">
            <h2>{current.name}</h2>
            <span className="muted">
              {transactions(shownDetail?.count ?? current.count)}
              {!!shownDetail?.count && (
                <> · {t("total {amount}", { amount: <span className={tone(shownDetail.total)}>{money(shownDetail.total)}</span> })}</>
              )}
            </span>
          </div>

          <div className="field">
            <span>{t("Default category")}</span>
            <div className="with-clear">
              <CategoryPicker
                budget={budget}
                label={t("Default category")}
                value={stored?.categoryId ?? null}
                onChange={(categoryId) => setDefault(current.name, categoryId)}
                readyToAssign={t("Unassigned (new money)")}
                includeHidden
                placeholder={
                  current.lastUsed !== null && current.defaultCategory === null
                    ? t("Last used: {category}", {
                        category:
                          current.lastUsed === READY_TO_ASSIGN
                            ? t("Unassigned")
                            : current.lastUsed && !placeholderCategory(budget, current.lastUsed)
                              ? String(categoryName.get(current.lastUsed))
                              : t("no category"),
                      })
                    : t("No default")
                }
              />
              {stored?.categoryId && (
                <button className="icon-button" aria-label={t("Clear default category")} onClick={() => setDefault(current.name, null)}>
                  <X size={14} />
                </button>
              )}
            </div>
            <small className="help">
              {t("Filled in when you enter a transaction for this payee. Without one, the category you used last time is suggested.")}
            </small>
          </div>
          {stored?.categoryId && stored.categoryId !== READY_TO_ASSIGN && (
            <ChildSelect
              key={`${current.name}:${stored.categoryId}`}
              budget={budget}
              parent={stored.categoryId}
              value={stored.subcategoryId ?? null}
              label={t("Default subcategory")}
              onChange={(child) => void saveDefault(current.name, { subcategoryId: child })}
            />
          )}

          {/* Another payee is another set of names: what opens and folds in it starts afresh. */}
          <BankNames key={current.name} budgetId={budgetId} budget={budget} transform={transform} undo={undo} payee={current.name} names={names} />

          <form
            className="field"
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              void rename(current.name, newName, exists(newName));
            }}
          >
            <span>{t("Rename")}</span>
            <div className="inline-form">
              <input aria-label={t("New name")} placeholder={current.name} value={newName} onChange={(e) => setNewName(e.target.value)} maxLength={200} />
              <button className="secondary" disabled={busy || !newName.trim() || newName.trim() === current.name}>
                <Pencil size={14} /> {exists(newName) && newName.trim() !== current.name ? t("Merge") : t("Rename")}
              </button>
            </div>
            {/* Notes that come and go as the fields change open and fold, rather than jumping what's below. */}
            <Reveal key={current.name} open={exists(newName) && newName.trim() !== current.name}>
              <small className="help warning-text">
                {t("{name} already exists, so this merges the two.", { name: newName.trim() })}
              </small>
            </Reveal>
          </form>

          <div className="field">
            <span>{t("Merge into another payee")}</span>
            <div className="inline-form">
              <Combobox
                label={t("Merge into")}
                placeholder={t("Choose a payee")}
                options={payees.filter((p) => p.name !== current.name).map((p) => ({ id: p.name, label: p.name }))}
                value={mergeInto}
                onChange={setMergeInto}
              />
              <button
                className="secondary"
                disabled={busy || !mergeInto}
                onClick={() => mergeInto && void rename(current.name, mergeInto, true)}
              >
                {t("Merge")}
              </button>
            </div>
            <Reveal key={current.name} open={!!mergeInto && !!usage}>
              {mergeInto && usage && (
                <small className="help">
                  {t("Moves {usage} from {from} to {to}.", { usage: describeUsage(usage), from: current.name, to: mergeInto })}
                </small>
              )}
            </Reveal>
          </div>

          <div className="payee-recent">
            <h3>{t("Recent transactions")}</h3>
            {read.error && !shownDetail ? (
              <p className="form-error" role="alert">
                {read.error} <button className="link-button" onClick={read.reload}>{t("Try again")}</button>
              </p>
            ) : recent.length ? (
              <table className="data-table">
                <tbody>
                  {recent.map((tx) => (
                    <tr key={tx.transactionId} className={onOpen && "opens"} onClick={() => onOpen?.(tx)}>
                      <td>
                        {onOpen ? (
                          <button type="button" className="link-button" aria-label={t("Open the transaction on {date}", { date: formatDate(tx.date) })}>
                            {formatDate(tx.date)}
                          </button>
                        ) : (
                          formatDate(tx.date)
                        )}
                      </td>
                      <td className="muted payee-account">{accountName.get(tx.accountId)}</td>
                      <td>{lineName(tx)}</td>
                      <td className={`num ${tone(tx.amount)}`}>{money(tx.amount)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            ) : shownDetail ? (
              <p className="muted">{t("No transactions yet.")}</p>
            ) : null}
          </div>
        </section>}
        </Steady>
      ) : (
        <section className="panel empty-state compact">
          <h2>{t("No payees yet")}</h2>
          <p>{t("Payees appear here as you enter transactions.")}</p>
        </section>
      )}
    </div>
  );
}

/** Rows for payees on their way, no more than there can be (`most`) or the list shows at once. */
function PayeeRows({ most, height }: { most: number; height: number }) {
  return Array.from({ length: Math.min(most, 24) }, (_, i) => (
    <li key={i} className="empty" role="presentation" style={{ height }}>
      <span><Bar width={[128, 96, 144, 112][i % 4]} /></span>
      <small><Bar width={[148, 140, 152, 144][i % 4]} /></small>
    </li>
  ));
}

/** A payee's panel before the first one is in: its form as it will be, with nothing in it yet. */
function PayeeRoom() {
  const field = (label: string, says?: string, action?: ReactNode, help?: ReactNode) => (
    <div className="field">
      <span>{label}</span>
      <div className="inline-form">
        <input disabled aria-hidden placeholder={says} />
        {action && <button className="secondary" disabled>{action}</button>}
      </div>
      {help && <small className="help">{help}</small>}
    </div>
  );
  return (
    <section className="payee-detail panel" aria-hidden>
      <div className="payee-head">
        <h2><Bar width={150} /></h2>
        <span className="muted"><Bar width={170} /></span>
      </div>
      {field(t("Default category"), undefined, undefined, t("Filled in when you enter a transaction for this payee. Without one, the category you used last time is suggested."))}
      {field(t("Bank names"), t("Text the bank uses, e.g. AMZN MKTP"), <><Plus size={14} /> {t("Add")}</>, <><Bar width="96%" /><br /><Bar width="72%" /></>)}
      {field(t("Rename"), undefined, <><Pencil size={14} /> {t("Rename")}</>)}
      {field(t("Merge into another payee"), t("Choose a payee"), t("Merge"))}
      <div className="payee-recent">
        <h3>{t("Recent transactions")}</h3>
        <table className="data-table" aria-hidden>
          <tbody>
            {[120, 96, 132, 108, 124, 100].map((width, i) => (
              <tr key={i}>
                <td><Bar width={72} /></td>
                <td className="payee-account"><Bar width={96} /></td>
                <td><Bar width={width} /></td>
                <td className="num"><Bar width={64} /></td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}

/**
 * The rules that give a payee its name, the bank text on its transactions that the rules would name
 * something else, each with the rule text that would name it this payee (the engine's suggestion),
 * and what running its rules again would change. `ready` once all of it is in.
 */
function useBankNames(budget: Budget, payee: string | null) {
  const rules = useMemo(() => rulesFor(budget, payee), [budget.payeeRules, payee]);
  const ruleIds = useMemo(() => rules.map((r) => r.id), [rules]);
  const [name, scope, load, deps] = bankTexts(budget, payee ?? "");
  const suggestion = usePageData(name, scope, payee === null ? null : load, deps);
  const [preview, reread, read] = useRulePreview(budget, ruleIds);
  return { rules, ruleIds, seen: suggestion.data?.seen ?? [], preview, reread, ready: (!!suggestion.data || !!suggestion.error) && read };
}

/**
 * The names a payee goes by in bank files: the rules that give it this name, the bank text on
 * its transactions that no rule covers yet, and a way to apply them to earlier transactions.
 */
function BankNames({ budgetId = "", budget, transform, undo, payee, names }: Omit<Props, "edit"> & { payee: string; names: ReturnType<typeof useBankNames> }) {
  const toast = useToast();
  const reapply = useReapply({ transform, undo });
  const [text, setText] = useState("");
  useEditorCheckpoint(budgetId, text ? "bankNames" : null, {payee}, e => toast({message:errorText(e),tone:"error"}), {payee,text}, ".bank-names input");
  const [error, setError] = useState("");
  const { rules, ruleIds, seen, preview: shown, reread } = names;
  const categoryName = (id: string) => budget.categories.find((c) => c.id === id)?.name ?? t("Deleted category");
  const pending = shown?.count ?? 0;
  const add = async (match: string) => {
    const taken = (budget.payeeRules ?? []).find((r) => normalizePayee(r.match) === normalizePayee(match));
    if (taken)
      return setError(
        taken.payee === payee
          ? t("“{match}” is already one of {payee}'s bank names.", { match, payee })
          : taken.payee
            ? t("“{match}” is already a rule for {payee}. Change it on the Import rules tab.", { match, payee: taken.payee })
            : t("“{match}” is already a rule. Change it on the Import rules tab.", { match }),
      );
    try {
      await transform([workflow({ type: "savePayeeRule", rule: { id: id(), match, payee, categoryId: null } })]);
    } catch (e) {
      return setError(errorText(e));
    }
    setText("");
    setError("");
    toast({
      message: t("Bank payees with “{match}” are now named {payee}.", { match, payee }),
      action: undo ? { label: t("Undo"), onClick: undo } : undefined,
    });
  };
  const remove = async (ruleId: string, match: string) => {
    try {
      await transform([workflow({ type: "deletePayeeRule", id: ruleId })]);
    } catch (e) {
      return toast({ message: errorText(e), tone: "error" });
    }
    toast({ message: t("Removed “{match}” from {payee}.", { match, payee }), action: undo ? { label: t("Undo"), onClick: undo } : undefined });
  };
  return (
    <div className="field bank-names">
      <span>{t("Bank names")}</span>
      {/* The first name added, and the offer to apply it to earlier transactions, open rather than
          jumping the rest down. */}
      <Reveal open={rules.length > 0}>
        {rules.length > 0 && (
          <ul className="bank-name-list" aria-label={t("Bank names for {payee}", { payee })}>
            {rules.map((r) => (
              <li key={r.id}>
                <span>{t("“{match}”", { match: r.match })}</span>
                {r.categoryId && <small className="muted">{pairLabel(budget, r.categoryId, r.subcategoryId) ?? categoryName(r.categoryId)}</small>}
                <button className="icon-button" aria-label={t("Remove bank name {match}", { match: r.match })} onClick={() => void remove(r.id, r.match)}>
                  <X size={12} />
                </button>
              </li>
            ))}
          </ul>
        )}
      </Reveal>
      <form
        className="inline-form"
        aria-label={t("Add a bank name")}
        onSubmit={(e: FormEvent) => {
          e.preventDefault();
          if (text.trim()) void add(text.trim());
        }}
      >
        <input
          aria-label={t("Bank name")}
          placeholder={t("Text the bank uses, e.g. AMZN MKTP")}
          value={text}
          onChange={(e) => setText(e.target.value)}
          maxLength={200}
        />
        <button className="secondary" disabled={!text.trim()}>
          <Plus size={14} /> {t("Add")}
        </button>
      </form>
      {error && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
      {seen.length > 0 && (
        <ul className="bank-seen" aria-label={t("Seen in bank files")}>
          {seen.map((s) => (
            <li key={s.text}>
              <span className="muted" title={t("As the bank file wrote it")}>
                {s.text}
              </span>
              <button className="link-button" onClick={() => void add(s.match)}>
                {t("Add “{match}”", { match: s.match })}
              </button>
            </li>
          ))}
        </ul>
      )}
      <Reveal open={pending > 0}>
        {pending > 0 && shown && (
          <button className="secondary bank-apply" onClick={() => void reapply(shown, ruleIds, reread)}>
            {tn(pending, "Apply to {count} earlier transaction", "Apply to {count} earlier transactions", { count: num(pending) })}
          </button>
        )}
      </Reveal>
      <small className="help">
        {t("Bank files name the same place in different ways. A bank payee that contains one of these, ignoring case and punctuation, is named {payee}.", { payee })}
      </small>
    </div>
  );
}

function RuleEditor({
  budgetId = "",
  budget,
  initial,
  onSave,
  onCancel,
}: {
  budgetId?: string;
  budget: Budget;
  initial?: Rule;
  onSave: (rule: Rule) => Promise<void>;
  onCancel?: () => void;
}) {
  const toast = useToast();
  const [match, setMatch] = useState(initial?.match ?? "");
  const [payee, setPayee] = useState(initial?.payee ?? "");
  const [category, setCategory] = useState<string | null>(initial?.categoryId ?? null);
  // The rule's subcategory goes with its category: a new category starts with none.
  const [child, setChild] = useState<string | null>(initial?.subcategoryId ?? null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const draft = useEditorCheckpoint(budgetId, match !== (initial?.match ?? "") || payee !== (initial?.payee ?? "") || category !== (initial?.categoryId ?? null) ? "payeeRule" : null, initial, e => toast({message:errorText(e),tone:"error"}), {match,payee,category}, ".rule-editor input, .rule-editor select");
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (busy) return;
    if (!match.trim()) return setError(t("Enter the text to look for in the bank's payee."));
    if (!payee.trim() && !category) return setError(t("Choose a new name, a category, or both."));
    setBusy(true);
    try {
      // Both halves of the pair, so "no subcategory" is a choice, not something left out.
      await onSave({ id: initial?.id ?? id(), match: match.trim(), payee: payee.trim(), categoryId: category, subcategoryId: category ? child : null });
    } catch (err) {
      setBusy(false);
      return setError(errorText(err));
    }
    setBusy(false);
    draft.discard();
    if (!initial) {
      setMatch("");
      setPayee("");
      setCategory(null);
      setChild(null);
    }
    setError("");
  };
  return (
    <LeaveGuard close={() => { draft.discard(); onCancel?.(); }}>
    <Unsaved draft={[match, payee, category, child]} />
    <form className="rule-editor" onSubmit={(e) => void submit(e)} aria-label={initial ? t("Edit rule") : t("New rule")}>
      <label>
        {t("When the bank payee contains")}
        <input value={match} onChange={(e) => setMatch(e.target.value)} placeholder={t("e.g. CARREFOUR")} autoFocus={!!initial} />
      </label>
      <div className="field">
        <span>{t("Rename to")}</span>
        <PayeeInput budget={budget} label={t("Rename to")} placeholder={t("Keep the bank's name")} value={payee} onChange={setPayee} />
      </div>
      <div className="field">
        <span>{t("Category")}</span>
        <div className="with-clear">
          <CategoryPicker
            budget={budget}
            value={category}
            onChange={(c) => {
              if (c !== category) setChild(null);
              setCategory(c);
            }}
            label={t("Rule category")}
            placeholder={t("Leave uncategorized")}
          />
          {category && (
            <button type="button" className="icon-button" aria-label={t("No category")} onClick={() => { setCategory(null); setChild(null); }}>
              <X size={14} />
            </button>
          )}
        </div>
      </div>
      <ChildSelect budget={budget} parent={category} value={child} onChange={setChild} label={t("Subcategory")} name={t("Rule subcategory")} />
      <div className="rule-editor-actions">
        {onCancel && <CancelButton />}
        <button className="primary" disabled={busy}>
          {initial ? t("Save rule") : (
            <>
              <Plus size={14} /> {t("Add rule")}
            </>
          )}
        </button>
      </div>
      {error && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
    </form>
    </LeaveGuard>
  );
}

function RuleList({ budgetId = "", budget, transform, undo, pending: [shown, reread] }: Props & { pending: ReturnType<typeof useRulePreview> }) {
  const toast = useToast();
  const reapply = useReapply({ transform, undo });
  const [editing, setEditing] = useState<string | null>(null);
  const rules = budget.payeeRules ?? [];
  const pending = shown?.count ?? 0;
  const save = async (rule: Rule) => void (await transform([workflow({ type: "savePayeeRule", rule })]));
  const columns = useColumns("rules", { match: 240, payee: 240, category: 220 });
  const colWidths = [48, columns.widths.match, columns.widths.payee, columns.widths.category, null, 96];
  // A rule edited in the table: in a narrow table its fields go under these columns (pages.css).
  const editorColumns = {
    "--rule-number": `${colWidths[0]}px`,
    "--rule-match": `${columns.widths.match}px`,
    "--rule-payee": `${columns.widths.payee}px`,
  } as CSSProperties;
  const categoryName = (rule: Rule) => pairLabel(budget, rule.categoryId, rule.subcategoryId) ?? "—";
  return (
    <div className="rule-list">
      <section className="panel">
        <h2>{t("New rule")}</h2>
        <p className="help">
          {t("Rules apply to new transactions, whether imported from a bank file or entered by hand. A rule matches when the bank's payee contains its text, ignoring case and punctuation; when several match, the longest wins. It renames the payee and fills in the category if there's none: the rule's, or else the payee's default.")}
        </p>
        <RuleEditor budgetId={budgetId} budget={budget} onSave={save} />
      </section>
      {/* It opens and folds as rules and transactions change, rather than jumping the table down. */}
      <Reveal open={pending > 0}>
        <div className="notice rule-apply">
          <span>
            {tn(
              pending,
              "The rules would rename or categorize {count} transaction you already have.",
              "The rules would rename or categorize {count} transactions you already have.",
              { count: num(pending) },
            )}
          </span>
          <button className="secondary" onClick={() => shown && void reapply(shown, undefined, reread)}>
            {tn(pending, "Apply to {count} transaction", "Apply to {count} transactions", { count: num(pending) })}
          </button>
        </div>
      </Reveal>
      {rules.length ? (
        <div className="panel flush table-scroll">
          <table className="data-table fixed rules-table" style={{ minWidth: tableWidth(colWidths) }}>
            <Cols widths={colWidths} />
            <thead>
              <tr>
                <th>#</th>
                <th>{t("Bank payee contains")}{columns.grip("match", "Bank payee contains")}</th>
                <th>{t("Rename to")}{columns.grip("payee", "Rename to")}</th>
                <th>{t("Category")}{columns.grip("category", "Category")}</th>
                <th aria-hidden />
                <th aria-label={t("Actions")} />
              </tr>
            </thead>
            <tbody>
              {rules.map((r, i) =>
                editing === r.id ? (
                  <tr key={r.id}>
                    <td colSpan={6} className="rule-editing" style={editorColumns}>
                      <RuleEditor
                        budgetId={budgetId}
                        budget={budget}
                        initial={r}
                        onCancel={() => setEditing(null)}
                        onSave={async (rule) => {
                          await save(rule);
                          setEditing(null);
                        }}
                      />
                    </td>
                  </tr>
                ) : (
                  <tr key={r.id}>
                    <td className="muted">{i + 1}</td>
                    <td>{t("“{match}”", { match: r.match })}</td>
                    <td>{r.payee || <span className="muted">{t("Keep the bank's name")}</span>}</td>
                    <td>{categoryName(r)}</td>
                    <td aria-hidden />
                    <td className="row-actions">
                      <button className="icon-button" aria-label={t("Edit rule {number}", { number: i + 1 })} onClick={() => setEditing(r.id)}>
                        <Pencil size={14} />
                      </button>
                      <button
                        className="icon-button"
                        aria-label={t("Delete rule {number}", { number: i + 1 })}
                        onClick={() =>
                          void transform([workflow({ type: "deletePayeeRule", id: r.id })]).then(
                            () =>
                              toast({
                                message: t("Deleted the rule for “{match}”.", { match: r.match }),
                                action: undo ? { label: t("Undo"), onClick: undo } : undefined,
                              }),
                            (e) => toast({ message: errorText(e), tone: "error" }),
                          )
                        }
                      >
                        <Trash2 size={14} />
                      </button>
                    </td>
                  </tr>
                ),
              )}
            </tbody>
          </table>
        </div>
      ) : (
        <section className="panel empty-state compact">
          <h2>{t("No rules yet")}</h2>
          <p>{t("Add one above to clean up the payee names your bank uses.")}</p>
        </section>
      )}
    </div>
  );
}
