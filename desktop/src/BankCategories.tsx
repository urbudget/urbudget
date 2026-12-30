import { useId, useMemo, useState, useSyncExternalStore } from "react";
import { Check, CircleCheck, ChevronRight, Info } from "lucide-react";
import { engineRead } from "./bridge";
import { useBudgetAccess } from "./budgetAccess";
import { errorText, formatDate, money } from "./format";
import { Modal } from "./forms";
import { formatCount, t, tn } from "./i18n";
import { workflow } from "./steps";
import type { Budget } from "./types";
import { BusyLabel, Reveal, usePageData, useToast } from "./ui";
import { CategoryPicker } from "./ui/Pickers";
import type { Transform } from "./useBudget";
import "./import.css";

/** What the same payee's purchases got before (filing.rs `Suggestion`). */
export type FilingSuggestion = {
  categoryId: string;
  subcategoryId?: string | null;
  /** Sure enough to use unless it's changed; otherwise it's offered. */
  automatic: boolean;
  price: boolean;
  account: boolean;
  matches: number;
  total: number;
};
/** The category a review sends back with an imported purchase; a null one leaves it without. */
export type FilingPick = {
  categoryId: string | null;
  subcategoryId?: string;
  source: "history" | "manual";
};
/** The category a purchase gets here and where it comes from, with what past purchases suggest. */
export type Filing = {
  origin: "chosen" | "rule" | "history" | "none";
  categoryId?: string;
  subcategoryId?: string;
  past?: FilingSuggestion;
};

/** `row`'s categoryId is its payee's rule's; `pick` the choice made here. As Filing.swift and Filing.kt. */
export function filingOf(
  row: { categoryId?: string | null; subcategoryId?: string | null; suggestion?: FilingSuggestion | null },
  pick: FilingPick | undefined,
  suggests: boolean,
): Filing {
  const past = (suggests && row.suggestion) || undefined;
  if (pick?.categoryId) return { origin: "chosen", categoryId: pick.categoryId, subcategoryId: pick.subcategoryId, past };
  if (pick) return { origin: "none", past };
  if (row.categoryId) return { origin: "rule", categoryId: row.categoryId, subcategoryId: row.subcategoryId ?? undefined, past };
  if (past?.automatic) return { origin: "history", categoryId: past.categoryId, subcategoryId: past.subcategoryId ?? undefined, past };
  return { origin: "none", past };
}

/** What an import keeps of it: nothing for a rule's category (the engine applies it) or for none. */
export function reviewedFiling(filing: Filing, pick?: FilingPick): FilingPick | undefined {
  if (pick) return pick;
  if (filing.origin !== "history") return undefined;
  return { source: "history", categoryId: filing.categoryId!, ...(filing.subcategoryId ? { subcategoryId: filing.subcategoryId } : {}) };
}

/** "Same as the last 6 times", "3 of the last 5 times · Similar amount". */
function pastReason(s: FilingSuggestion) {
  return [
    s.total === 1
      ? t("Same as last time")
      : s.matches === s.total
        ? tn(s.total, "Same as the last {count} time", "Same as the last {count} times")
        : tn(s.total, "{matches} of the last {count} time", "{matches} of the last {count} times", { matches: formatCount(s.matches) }),
    s.price && t("Similar amount"),
    s.account && t("Same account"),
  ].filter(Boolean).join(" · ");
}
/** A suggestion as the choice it becomes when it's taken. */
const taken = (s: FilingSuggestion): FilingPick => ({ source: "manual", categoryId: s.categoryId, ...(s.subcategoryId ? { subcategoryId: s.subcategoryId } : {}) });
const reasonOf = (f: Filing) =>
  f.origin === "rule" ? t("From your payee rule") : f.origin === "history" || (f.origin === "none" && f.past) ? pastReason(f.past!) : "";

/** Whether past purchases suggest categories, one setting for every review ("rules": only payee rules do). */
const SETTING = "bankCategoryMode";
const listeners = new Set<() => void>();
const subscribe = (changed: () => void) => {
  listeners.add(changed);
  return () => void listeners.delete(changed);
};
export const useSuggestsCategories = () => useSyncExternalStore(subscribe, () => localStorage.getItem(SETTING) !== "rules");

export function SuggestCategories({ compact = false }: { compact?: boolean }) {
  const on = useSuggestsCategories();
  const about = useId();
  const input = (
    <input
      type="checkbox"
      role="switch"
      checked={on}
      aria-describedby={compact ? undefined : about}
      onChange={(e) => {
        localStorage.setItem(SETTING, e.target.checked ? "smart" : "rules");
        listeners.forEach((changed) => changed());
      }}
    />
  );
  const help = t("From what you chose for the same payee before. Payee rules always come first.");
  return compact ? (
    <label className="suggest-categories" title={help}>
      {t("Suggest categories")} {input}
    </label>
  ) : (
    <label className="setting-row toggle">
      <span>
        <strong>{t("Suggest categories")}</strong>
        <small id={about}>{help}</small>
      </span>
      {input}
    </label>
  );
}

/**
 * A purchase's category, to change in place, over a line that says why it's that one: a payee's rule
 * or its past purchases. One they only suggest is a button that takes it; once a category is chosen
 * here, the payee's other purchases without one can have it too.
 */
export function FilingField({ budget, available, payee, filing, busy, more = 0, onPick, onUseForMore }: {
  budget: Budget;
  available?: Map<string, number>;
  payee: string;
  filing: Filing;
  busy: boolean;
  /** How many more purchases of this payee could have the choice made here. */
  more?: number;
  onPick: (pick: FilingPick) => void;
  onUseForMore?: () => void;
}) {
  const pick = (categoryId: string | null, subcategoryId?: string | null) =>
    onPick({ source: "manual", categoryId, ...(subcategoryId ? { subcategoryId } : {}) });
  const past = filing.past;
  const offered = filing.origin === "none" ? past : undefined;
  const child = offered?.subcategoryId && budget.subcategories?.find((s) => s.id === offered.subcategoryId)?.name;
  const parent = offered && budget.categories.find((c) => c.id === offered.categoryId)?.name;
  const reason = reasonOf(filing);
  return (
    <div className="filing">
      <CategoryPicker
        budget={budget}
        available={available}
        className={filing.categoryId ? undefined : "needs-category"}
        label={t("Category for {item}", { item: payee })}
        placeholder={t("Needs a category")}
        disabled={busy}
        value={filing.categoryId ?? null}
        onChange={pick}
        onClear={() => pick(null)}
        subcategories={{ value: filing.subcategoryId, eligible: true, onChange: pick }}
      />
      {offered && parent ? (
        <span className="filing-why">
          <button type="button" className="filing-take" disabled={busy} title={reason} onClick={() => onPick(taken(offered))}>
            <Check size={12} aria-hidden />
            <span>{child ? `${parent} › ${child}` : parent}</span>
          </button>
          <small title={reason}>{reason}</small>
        </span>
      ) : filing.origin === "chosen" && more > 0 && onUseForMore ? (
        <span className="filing-why">
          <button type="button" className="link-button" disabled={busy} onClick={onUseForMore}>
            {tn(more, "Use for {count} more from this payee", "Use for {count} more from this payee")}
          </button>
        </span>
      ) : reason ? (
        <span className="filing-why">
          <small title={reason}>{reason}</small>
        </span>
      ) : null}
    </div>
  );
}

type Item = { id: string; payee: string; group?: string | null; date: string; amount: number; categoryId?: string | null; subcategoryId?: string | null; suggestion?: FilingSuggestion | null };
type Pending = { total: number; items: Item[] };
const usePending = (budget: Budget, wanted = true) =>
  usePageData<Pending>("categoryReview", "", wanted ? (signal) => engineRead<Pending>(budget, "categoryReview", {}, signal) : null, [budget]);

/** How many purchases need a category, and how many of them a rule or past purchases can file. */
export function useFilingCounts(budget: Budget, wanted = true) {
  const data = usePending(budget, wanted).data;
  const suggests = useSuggestsCategories();
  return useMemo(
    () => ({
      total: (wanted && data?.total) || 0,
      suggested: (wanted && data?.items.filter((i) => i.categoryId || (suggests && i.suggestion)).length) || 0,
    }),
    [data, suggests, wanted],
  );
}

/** Whether how many need a category is known (or can't be). */
export function useFilingReady(budget: Budget, on: boolean) {
  const { data, error } = usePending(budget, on);
  return !on || !!data || !!error;
}

/** Settings › Import: the way to the purchases that need a category, while there are any. */
export function NeedsCategoryRow({ budget, onOpen }: { budget: Budget; onOpen: () => void }) {
  const { readOnly } = useBudgetAccess();
  const { total } = useFilingCounts(budget, !readOnly);
  return (
    <Reveal open={total > 0}>
      <section className="panel">
        <button type="button" className="setting-row needs-category-row" onClick={onOpen}>
          <span>
            <strong>{tn(total, "{count} transaction needs a category", "{count} transactions need a category")}</strong>
            <small>{t("See what your past purchases suggest, and choose the rest")}</small>
          </span>
          <ChevronRight size={18} aria-hidden />
        </button>
      </section>
    </Reveal>
  );
}

/** Over the register's list of what needs a category: how many can be filed at once. */
export function SuggestedNotice({ budget, wanted, onOpen }: { budget: Budget; wanted: boolean; onOpen: () => void }) {
  const { suggested } = useFilingCounts(budget, wanted);
  return (
    <Reveal open={wanted && suggested > 0}>
      <div className="needs-banner" role="status">
        <Info size={18} aria-hidden />
        <p>
          <strong>{tn(suggested, "{count} of these has a suggested category", "{count} of these have a suggested category")}</strong>
        </p>
        <button type="button" className="needs-banner-review" onClick={onOpen}>
          {t("Review")}
          <ChevronRight size={15} aria-hidden />
        </button>
      </div>
    </Reveal>
  );
}

/**
 * Purchases that need a category (the engine's `categoryReview`), each with the one its payee's rule
 * or past purchases suggest, ticked when that's sure. One button gives those ticked their categories,
 * as one change that Undo takes back.
 */
export function NeedsCategory({ budget, available, transform, undo, ask, close }: {
  budget: Budget;
  available?: Map<string, number>;
  transform: Transform;
  undo?: () => void;
  /** Asks the assistant about these transactions. */
  ask?: (ids: string[]) => void;
  close: () => void;
}) {
  const page = usePending(budget);
  const suggests = useSuggestsCategories();
  const toast = useToast();
  const [picks, setPicks] = useState<Record<string, FilingPick>>({});
  // Ticked or not by hand; a row with a category is ticked until then.
  const [ticks, setTicks] = useState<Record<string, boolean>>({});
  const [busy, setBusy] = useState(false);
  const rows = (page.data?.items ?? []).map((item) => {
    const filing = filingOf(item, picks[item.id], suggests);
    const first = filingOf(item, undefined, suggests);
    // Placed by what it opened with, so a row stays where it is as it's filed.
    return { item, filing, suggested: first.origin !== "none" || !!first.past, on: !!filing.categoryId && ticks[item.id] !== false };
  });
  type Row = (typeof rows)[number];
  const chosen = rows.filter((r) => r.on);
  const left = rows.filter((r) => !r.filing.categoryId);
  const set = (ids: string[], pick: FilingPick) => {
    setPicks((was) => ({ ...was, ...Object.fromEntries(ids.map((id) => [id, pick])) }));
    setTicks((was) => Object.fromEntries(Object.entries(was).filter(([id]) => !ids.includes(id))));
  };
  const save = async () => {
    setBusy(true);
    const groups = new Map<string, Row[]>();
    for (const r of chosen) {
      const key = JSON.stringify([r.filing.categoryId, r.filing.subcategoryId]);
      groups.set(key, [...(groups.get(key) ?? []), r]);
    }
    try {
      await transform([...groups.values()].map((of) => workflow({
        type: "bulk",
        operation: "category",
        onlyUncategorized: true,
        ids: of.map((r) => r.item.id),
        value: of[0].filing.categoryId!,
        ...(of[0].filing.subcategoryId ? { subcategoryId: of[0].filing.subcategoryId } : {}),
      })));
      toast({
        message: t("Categorized {transactions}.", { transactions: tn(chosen.length, "{count} transaction", "{count} transactions") }),
        action: undo ? { label: t("Undo"), onClick: undo } : undefined,
      });
      close();
    } catch (e) {
      toast({ message: errorText(e), tone: "error" });
      setBusy(false);
    }
  };
  const section = (title: string, of: Row[]) => {
    const able = of.filter((r) => r.filing.categoryId);
    const all = able.length > 0 && able.every((r) => r.on);
    return of.length > 0 && (
      <tbody key={title}>
        <tr className="needed-title">
          <th colSpan={5} scope="rowgroup">
            <span>{title}</span>
            {able.length > 1 && (
              <button type="button" className="link-button" disabled={busy}
                onClick={() => setTicks((was) => ({ ...was, ...Object.fromEntries(able.map((r) => [r.item.id, !all])) }))}>
                {all ? t("Select none") : t("Select all")}
              </button>
            )}
          </th>
        </tr>
        {of.map((row) => {
          const { item, filing } = row;
          const same = filing.origin === "chosen" ? rows.filter((r) => r.item.id !== item.id && item.group && r.item.group === item.group && !picks[r.item.id]) : [];
          return (
            <tr key={item.id}>
              <td>
                {/* Ticking one without a category takes what's offered for it. */}
                <input type="checkbox" aria-label={item.payee} checked={row.on} disabled={busy || !(filing.categoryId || filing.past)}
                  onChange={(e) => filing.categoryId
                    ? setTicks((was) => ({ ...was, [item.id]: e.target.checked }))
                    : set([item.id], taken(filing.past!))} />
              </td>
              <td>{formatDate(item.date)}</td>
              <td className="needed-payee" title={item.payee}>{item.payee}</td>
              <td>
                <FilingField budget={budget} available={available} payee={item.payee} filing={filing} busy={busy} more={same.length}
                  onPick={(pick) => set([item.id], pick)}
                  onUseForMore={() => set(same.map((r) => r.item.id), picks[item.id])} />
              </td>
              <td className="num">{money(item.amount)}</td>
            </tr>
          );
        })}
      </tbody>
    );
  };
  const suggested = rows.filter((r) => r.suggested);
  const total = page.data?.total ?? 0;
  return (
    <Modal title={t("Needs a category")} close={() => !busy && close()} wide className="needs-category">
      {page.error && <p className="notice error" role="alert">{page.error}</p>}
      {page.data && !rows.length ? (
        <div className="needed-done">
          <CircleCheck size={32} aria-hidden />
          <p>{t("Every purchase has a category")}</p>
        </div>
      ) : page.data && (
        <>
          <SuggestCategories />
          <div className="table-scroll needed">
            <table>
              <colgroup>
                <col className="needed-tick-col" />
                <col className="needed-date-col" />
                <col className="needed-payee-col" />
                <col />
                <col className="needed-amount-col" />
              </colgroup>
              {section(t("Suggested"), suggested)}
              {section(suggested.length ? t("No suggestion") : t("Needs a category"), rows.filter((r) => !r.suggested))}
            </table>
          </div>
          {total > rows.length && <p className="help">{t("Showing the newest {shown} of {total}.", { shown: formatCount(rows.length), total: formatCount(total) })}</p>}
        </>
      )}
      <div className="form-actions">
        {ask && left.length > 0 && (
          <button type="button" className="secondary needed-ask" disabled={busy} title={t("Opens the assistant with these purchases. Nothing is sent until you press Send.")}
            onClick={() => (close(), ask(left.map((r) => r.item.id)))}>
            {t("Categorize with the assistant")}
          </button>
        )}
        <button type="button" className="secondary" disabled={busy} onClick={close}>{rows.length ? t("Cancel") : t("Close")}</button>
        {rows.length > 0 && (
          <button type="button" className="primary import-go" disabled={busy || !page.current || !chosen.length} onClick={() => void save()}>
            <BusyLabel busy={busy} working={t("Saving…")}
              idle={chosen.length ? tn(chosen.length, "Categorize {count} purchase", "Categorize {count} purchases") : t("Choose a category")} />
          </button>
        )}
      </div>
    </Modal>
  );
}
