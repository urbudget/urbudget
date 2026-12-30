import { useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { CalendarPlus } from "lucide-react";
import { api } from "./bridge";
import type { ScheduleStart } from "./forms";
import { formatDate, money } from "./format";
import { useGuideActions } from "./guideState";
import { formatCount, t } from "./i18n";
import { frequencies } from "./Planning";
import { id, today, type Budget } from "./types";
import { Reveal, useFlip, usePageData } from "./ui";

/** A payment that repeats in the register with no schedule yet, as the engine found it (`repeatingPayments`). */
export type RepeatingPayment = {
  /** Names it for "Not now". */
  key: string;
  payee: string;
  accountId: string;
  accountName: string;
  categoryId: string | null;
  categoryName: string | null;
  subcategoryId: string | null;
  /** What goes out each time, positive. */
  amount: number;
  /** A schedule's own frequency name. */
  frequency: string;
  nextDate: string;
  /** The date a schedule for it repeats from. */
  anchorDate: string;
  lastDate: string;
  count: number;
  /** What it was before its price changed lately. */
  previousAmount: number | null;
  monthly: number;
  transactionId: string;
};

/** How many show before "Show all": the ones that cost most come first. */
const FEW = 3;

// The ones hidden with "Not now", kept on this computer for each budget.
const keyOf = (budgetId: string) => `lb:repeating:hidden:${budgetId}`;
function hiddenIn(budgetId: string): string[] {
  try {
    const kept: unknown = JSON.parse(localStorage.getItem(keyOf(budgetId)) ?? "[]");
    return Array.isArray(kept) ? kept.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

/** The schedule form's start for a found payment: everything filled in, for the person to check and save. */
export const scheduleOf = (p: RepeatingPayment): ScheduleStart => ({
  frequency: p.frequency,
  nextDate: p.nextDate,
  anchorDate: p.anchorDate,
  transaction: {
    id: id(),
    date: p.nextDate,
    accountId: p.accountId,
    payee: p.payee,
    memo: "",
    amount: -p.amount,
    status: "uncleared",
    splits: [{ categoryId: p.categoryId, amount: -p.amount, ...(p.subcategoryId ? { subcategoryId: p.subcategoryId } : {}) }],
    transferAccountId: null,
    transferStatus: null,
  },
});

const useRepeating = (budget: Budget, dismissed: string[], on = true) =>
  usePageData<{ found: RepeatingPayment[] }>(
    "repeatingPayments",
    today(),
    on ? (signal) => api.engineRead(budget, "repeatingPayments", { today: today(), dismissed }, signal) : null,
    [budget, dismissed.join("\n")],
  );
/** Whether RepeatingPayments would show all it has: they're read, or can't be. What opens with them waits for it. */
export function useRepeatingReady(budget: Budget, on: boolean): boolean {
  const budgetId = useGuideActions().budgetId ?? "";
  const dismissed = useMemo(() => hiddenIn(budgetId), [budgetId, on]);
  const read = useRepeating(budget, dismissed, on);
  return !!read.data || !!read.error;
}

/**
 * Payments that repeat in the register and aren't scheduled yet, under the schedules that are:
 * Schedule opens the schedule form filled in, Not now hides one. With none, nothing shows. Once
 * scheduled, one leaves by itself, as the engine reads the budget again.
 */
export function RepeatingPayments({ budget, accountId, onSchedule }: { budget: Budget; accountId?: string; onSchedule: (start: ScheduleStart) => void }) {
  const budgetId = useGuideActions().budgetId ?? "";
  const [{ of, hidden }, setHidden] = useState(() => ({ of: budgetId, hidden: hiddenIn(budgetId) }));
  if (of !== budgetId) setHidden({ of: budgetId, hidden: hiddenIn(budgetId) });
  const read = useRepeating(budget, hidden).data;
  const found = useMemo(
    () => (read?.found ?? []).filter((p) => !hidden.includes(p.key) && (!accountId || p.accountId === accountId)),
    [read, hidden, accountId],
  );
  const [all, setAll] = useState(false);
  const hide = (key: string) => {
    const next = [...hidden, key];
    setHidden({ of: budgetId, hidden: next });
    try {
      localStorage.setItem(keyOf(budgetId), JSON.stringify(next));
    } catch {
      // Without storage it's hidden until the list closes.
    }
  };
  // One scheduled or hidden leaves and the rest close up, gliding, as the schedules above do.
  const list = useRef<HTMLUListElement>(null);
  const drawn = useRef(found);
  useFlip(list, drawn.current !== found);
  useLayoutEffect(() => {
    drawn.current = found;
  });
  const named = useId();
  return (
    <Reveal open={found.length > 0}>
      <section className="repeating" aria-label={t("Found in your transactions")}>
        <h3>{t("Found in your transactions")}</h3>
        <ul ref={list} className="schedule-list">
          {(all ? found : found.slice(0, FEW)).map((p, i) => (
            <li key={p.key} data-flip={p.key}>
              <span className="repeating-main">
                <span className="schedule-name" id={`${named}-${i}`}>{p.payee}</span>
                <span className="schedule-meta">
                  {t("{often} · next {date}", { often: t(frequencies[p.frequency] ?? p.frequency), date: formatDate(p.nextDate) })}
                </span>
              </span>
              <span className="schedule-amount">
                {money(-p.amount)}
                {p.previousAmount !== null && <small>{t("Was {amount}", { amount: money(-p.previousAmount) })}</small>}
              </span>
              <span className="repeating-actions">
                <button className="secondary" aria-describedby={`${named}-${i}`} onClick={() => onSchedule(scheduleOf(p))}>
                  <CalendarPlus size={14} aria-hidden /> {t("Schedule")}
                </button>
                <button className="link-button" aria-describedby={`${named}-${i}`} onClick={() => hide(p.key)}>
                  {t("Not now")}
                </button>
              </span>
            </li>
          ))}
        </ul>
        {found.length > FEW && (
          <button type="button" className="link-button" aria-expanded={all} onClick={() => setAll(!all)}>
            {all ? t("Show less") : t("Show all {count}", { count: formatCount(found.length) })}
          </button>
        )}
      </section>
    </Reveal>
  );
}
