import { useEffect, useId, useMemo, useRef, useState, type CSSProperties, type FormEvent } from "react";
import { Pencil, Plus, Search, Trash2, X } from "lucide-react";
import { useEditorCheckpoint } from "./editorCheckpoint";
import { api } from "./bridge";
import { normalizePayee, ruleFor } from "./bankNames";
import { ChildSelect, pairLabel } from "./ChildSelect";
import { lineCategoryName } from "./categories";
import type { PayeeRulePreview } from "./engineReads";
import { payeeIndex } from "./payees";
import { unassignedLine } from "./accounting";
import { NEEDS_CATEGORY, uncategorizedTest } from "./uncategorized";
import { newestFirst } from "./order";
import { CategoryPicker, Combobox, PayeeInput, READY_TO_ASSIGN, Reveal, Tabs, useToast, useVirtualRows } from "./ui";
import { errorText, formatDate, money, tone } from "./format";
import { STALE_PREVIEW, engineCode } from "./engineCodes";
import { Cols, tableWidth, useColumns } from "./ui/columns";
import { id, type Budget, type Transaction } from "./types";
import { formatCount, list as listOf, t, tn } from "./i18n";
import "./pages.css";
import { SearchEverywhere } from "./search/SearchHost";

type Props = {
  budgetId?: string;
  budget: Budget;
  edit: (fn: (b: Budget) => void) => void;
  transform: (fn: (b: Budget) => Promise<Budget>) => Promise<void>;
  undo?: () => void;
};
type Rule = NonNullable<Budget["payeeRules"]>[number];

/** After a rename or merge, keep one entry per payee name, preferring one with a default category. */
export function tidyPayees(b: Budget, name: string): Budget {
  const same = (b.payees ?? []).filter((p) => p.name === name);
  if (same.length < 2) return b;
  const keep = same.find((p) => p.categoryId) ?? same[0];
  return { ...b, payees: (b.payees ?? []).filter((p) => p.name !== name || p === keep) };
}

/** What renaming `from` would change: transactions (incl. split lines), schedules and rules. */
export function payeeUsage(b: Budget, from: string) {
  const transactions = b.transactions.filter((t) => t.payee === from || t.splits.some((s) => s.payee === from)).length;
  const schedules = (b.schedules ?? []).filter(
    (s) => s.transaction.payee === from || s.transaction.splits.some((p) => p.payee === from),
  ).length;
  const rules = (b.payeeRules ?? []).filter((r) => r.payee === from).length;
  return { transactions, schedules, rules };
}
const num = formatCount;
const transactions = (n: number) => tn(n, "{count} transaction", "{count} transactions", { count: num(n) });

/**
 * What running the rules again (only `ruleIds`, if given) would change, from the engine's one
 * logic (payee_rules.rs), read again as the budget changes, or when asked (`reread`, after the
 * engine refused a count gone stale). Null until read, and for no rules.
 */
function useRulePreview(budget: Budget, ruleIds?: string[]) {
  const [shown, setShown] = useState<PayeeRulePreview | null>(null);
  const [asked, setAsked] = useState(0);
  const ids = ruleIds?.join("\n");
  useEffect(() => {
    if (ruleIds && !ruleIds.length) return setShown(null);
    const controller = new AbortController();
    api.payeeRulePreview(budget, ruleIds ? { ruleIds } : {}, controller.signal).then(
      (p) => !controller.signal.aborted && setShown(p),
      () => !controller.signal.aborted && setShown(null),
    );
    return () => controller.abort();
  }, [budget.transactions, budget.payeeRules, budget.payees, budget.subcategories, budget.categories, ids, asked]);
  return [shown, () => setAsked((n) => n + 1)] as const;
}

/** Runs the payee rules again over earlier transactions (only `ruleIds`, if given), as the
 * preview the person saw said: a preview the budget has moved past is refused (STALE_PREVIEW,
 * never a review), the count is read again (`reread`) and the engine's words say to check it. */
function useReapply({ transform, undo }: Pick<Props, "transform" | "undo">) {
  const toast = useToast();
  return async (shown: PayeeRulePreview, ruleIds?: string[], reread?: () => void) => {
    const count = shown.count;
    try {
      await transform((b) =>
        api.action(b, { type: "reapplyPayeeRules", ...(ruleIds && { ruleIds }), confirmedPreviewKey: shown.previewKey }),
      );
      toast({
        message: tn(count, "Updated {count} transaction.", "Updated {count} transactions.", { count: num(count) }),
        action: undo ? { label: t("Undo"), onClick: undo } : undefined,
      });
    } catch (e) {
      if (engineCode(e) === STALE_PREVIEW) reread?.();
      toast({ message: errorText(e), tone: "error" });
    }
  };
}
const describeUsage = (u: ReturnType<typeof payeeUsage>) =>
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
  const payees = useMemo(() => payeeIndex(budget), [budget.transactions, budget.payees, budget.categories]);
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
          { id: "payees", label: t("Payees"), count: payees.length },
          { id: "rules", label: t("Import rules"), count: budget.payeeRules?.length ?? 0 },
        ]}
      />
      {tab === "payees" ? <PayeeManager {...props} payees={payees} /> : <RuleList {...props} />}
    </div>
  );
}

function PayeeManager({ budgetId = "", budget, transform, undo, payees }: Props & { payees: ReturnType<typeof payeeIndex> }) {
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
  // What a recent transaction's one line with no category is: Unassigned's (income, or taken from it
  // on purpose), spending that needs a category, or neither (a move between budget accounts).
  const noCategory = useMemo(() => {
    const inBudget = new Set(budget.accounts.filter((a) => a.kind !== "tracking" && a.onBudget !== false).map((a) => a.id));
    const needs = uncategorizedTest(budget);
    return (tx: Transaction) =>
      unassignedLine(tx, tx.splits[0], (id) => inBudget.has(id)) ? t("Unassigned") : needs(tx, tx.splits[0]) ? t(NEEDS_CATEGORY) : "";
  }, [budget.accounts, budget.categories]);
  const recent = useMemo(
    () =>
      current
        ? newestFirst(
            budget.transactions.filter((t) => t.payee === current.name),
            (t) => t,
          )
        : [],
    [budget.transactions, current?.name],
  );
  const total = recent.reduce((n, t) => n + t.amount, 0);
  const stored = budget.payees?.find((p) => p.name === current?.name);
  const pick = (name: string) => {
    setSelected(name);
    setNewName("");
    setMergeInto(null);
  };
  const undoable = (message: string) => toast({ message, action: undo ? { label: t("Undo"), onClick: undo } : undefined });
  const rename = async (from: string, to: string, merging: boolean) => {
    const target = to.trim();
    if (!target || target === from) return;
    const usage = describeUsage(payeeUsage(budget, from));
    setBusy(true);
    try {
      await transform(async (b) => tidyPayees(await api.action(b, { type: "renamePayee", from, to: target }), target));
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
      await transform((b) => api.action(b, { type: "savePayee", record: { id: saved?.id ?? id(), name, ...change } }));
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
  const usage = current ? payeeUsage(budget, current.name) : null;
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
                {p.count ? `${transactions(p.count)} · ${formatDate(p.last)}` : t("Not used yet")}
                {p.fixed && ` · ${t("default set")}`}
              </small>
            </li>
          ))}
          {inView.after > 0 && <li role="presentation" aria-hidden className="payee-spacer" style={{ height: inView.after }} />}
          {!shown.length && <li className="muted empty">{t("No payees match.")}</li>}
        </ul>
      </section>
      {current ? (
        <section className="payee-detail panel" aria-label={t("Payee {name}", { name: current.name })}>
          <div className="payee-head">
            <h2>{current.name}</h2>
            <span className="muted">
              {transactions(current.count)}
              {current.count > 0 && (
                <> · {t("total {amount}", { amount: <span className={tone(total)}>{money(total)}</span> })}</>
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
                  current.categoryId !== undefined && !current.fixed
                    ? t("Last used: {category}", {
                        category: current.categoryId ? String(categoryName.get(current.categoryId)) : t("Unassigned"),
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
          <BankNames key={current.name} budgetId={budgetId} budget={budget} transform={transform} undo={undo} payee={current.name} />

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
            {recent.length ? (
              <table className="data-table">
                <tbody>
                  {recent.slice(0, 6).map((tx) => (
                    <tr key={tx.id}>
                      <td>{formatDate(tx.date)}</td>
                      <td className="muted">{accountName.get(tx.accountId)}</td>
                      <td>
                        {tx.splits.length > 1
                          ? t("Split ({count})", { count: tx.splits.length })
                          : tx.splits[0]?.categoryId
                            ? // The path with a subcategory, as the register names the line (A6-F71).
                              (lineCategoryName(budget, tx, tx.splits[0], categoryName) ?? t("Deleted category"))
                            : tx.splits[0]
                              ? noCategory(tx)
                              : ""}
                      </td>
                      <td className={`num ${tone(tx.amount)}`}>{money(tx.amount)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            ) : (
              <p className="muted">{t("No transactions yet.")}</p>
            )}
          </div>
        </section>
      ) : (
        <section className="panel empty-state compact">
          <h2>{t("No payees yet")}</h2>
          <p>{t("Payees appear here as you enter transactions.")}</p>
        </section>
      )}
    </div>
  );
}

/**
 * The names a payee goes by in bank files: the rules that give it this name, the bank text on
 * its transactions that no rule covers yet, and a way to apply them to earlier transactions.
 */
function BankNames({ budgetId = "", budget, transform, undo, payee }: Omit<Props, "edit"> & { payee: string }) {
  const toast = useToast();
  const reapply = useReapply({ transform, undo });
  const [text, setText] = useState("");
  useEditorCheckpoint(budgetId, text ? "bankNames" : null, {payee}, e => toast({message:errorText(e),tone:"error"}), {payee,text}, ".bank-names input");
  const [error, setError] = useState("");
  const rules = useMemo(() => (budget.payeeRules ?? []).filter((r) => r.payee === payee), [budget.payeeRules, payee]);
  const categoryName = (id: string) => budget.categories.find((c) => c.id === id)?.name ?? t("Deleted category");
  // Bank text on this payee's transactions that the rules would name something else.
  const seen = useMemo(() => {
    const found = new Map<string, { raw: string; match: string }>();
    for (const t of budget.transactions) {
      const raw = t.importedPayee?.trim();
      if (t.payee !== payee || !raw || found.has(normalizePayee(raw))) continue;
      const rule = ruleFor(budget, raw, payee);
      if (rule) found.set(normalizePayee(raw), { raw, match: rule.match });
    }
    return [...found.values()].slice(0, 5);
  }, [budget.transactions, budget.payeeRules, payee]);
  const ruleIds = useMemo(() => rules.map((r) => r.id), [rules]);
  const [shown, reread] = useRulePreview(budget, ruleIds);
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
      await transform((b) => api.action(b, { type: "savePayeeRule", rule: { id: id(), match, payee, categoryId: null } }));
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
      await transform((b) => api.action(b, { type: "deletePayeeRule", id: ruleId }));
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
            <li key={s.raw}>
              <span className="muted" title={t("As the bank file wrote it")}>
                {s.raw}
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
        {onCancel && (
          <button type="button" className="secondary" onClick={() => { draft.discard(); onCancel?.(); }}>
            {t("Cancel")}
          </button>
        )}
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
  );
}

function RuleList({ budgetId = "", budget, transform, undo }: Props) {
  const toast = useToast();
  const reapply = useReapply({ transform, undo });
  const [editing, setEditing] = useState<string | null>(null);
  const rules = budget.payeeRules ?? [];
  const [shown, reread] = useRulePreview(budget);
  const pending = shown?.count ?? 0;
  const save = (rule: Rule) => transform((b) => api.action(b, { type: "savePayeeRule", rule }));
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
      {pending > 0 && (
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
      )}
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
                          void transform((b) => api.action(b, { type: "deletePayeeRule", id: r.id })).then(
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
