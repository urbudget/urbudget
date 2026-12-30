import { useMemo } from "react";
import { ArrowLeftRight } from "lucide-react";
import { Popover, useOpenWhenReady, usePageData, type Anchor } from "./ui";
import { money, monthName } from "./format";
import { MASK } from "./privacy";
import { Masked } from "./ui/privacy";
import { engineRead } from "./bridge";
import { moveLines, type CategoryMove, type CategoryMovesRead } from "./moves";
import type { Budget } from "./types";
import { localDate, localDateTime, t, useLanguage } from "./i18n";

/** A move's day, as "15 Oct" (in the language in use). */
export const moveDay = (at: string) => localDate(new Date(at), { day: "numeric", month: "short" });
/** When exactly, for a tooltip. */
const when = (at: string) => localDateTime(new Date(at), { dateStyle: "medium", timeStyle: "short" });
const signed = (n: number) => {
  const text = money(Math.abs(n));
  // Hidden, the sign goes with the figure.
  return text === MASK ? text : `${n < 0 ? "−" : "+"}${text}`;
};

/**
 * A category's moves in a month as the engine lists them (`categoryMoves`), named in the language
 * in use; none while they're read, or with no category. Read again when moves or assignments change.
 */
export const useCategoryMoves = (budget: Budget, categoryId: string | null, month: string): CategoryMove[] => useMovesRead(budget, categoryId, month).lines;
/** useCategoryMoves, and whether they're in (or can't be read). */
function useMovesRead(budget: Budget, categoryId: string | null, month: string): { lines: CategoryMove[]; ready: boolean } {
  const language = useLanguage();
  const moves = usePageData<CategoryMovesRead>(
    "category-moves",
    { categoryId, month },
    categoryId ? (signal) => engineRead<CategoryMovesRead>(budget, "categoryMoves", { categoryId, month }, signal) : null,
    [budget.moneyMoves, budget.assignments],
  );
  const data = categoryId ? moves.data : undefined;
  const lines = useMemo(
    () => (data ? moveLines(data, new Map(budget.categories.map((c) => [c.id, c.name]))) : []),
    [data, budget.categories, language],
  );
  return { lines, ready: !!data || !!moves.error };
}

/** A category's moves: when, what (where the money came from or went), and the change. */
export function MoveList({ lines, label }: { lines: CategoryMove[]; label: string }) {
  return (
    <ul className="move-list" aria-label={label}>
      {lines.map((l) => (
        <li key={l.key} className={l.at ? undefined : "earlier"}>
          {l.at ? (
            <time dateTime={l.at} title={when(l.at)}>
              {moveDay(l.at)}
            </time>
          ) : (
            <span />
          )}
          <span>
            {l.raw ? <Masked label={t("Change hidden while amounts are hidden")}>{l.what}</Masked> : l.what}
            {l.detail && <small>{l.detail}</small>}
          </span>
          <span className="move-amount">{signed(l.amount)}</span>
        </li>
      ))}
    </ul>
  );
}

/** The moves behind a category's Assigned for the month, adding up to it. */
export function MovesPopover({
  budget,
  categoryId,
  categoryName,
  month,
  assigned,
  anchor,
  onClose,
  onMoveFunds,
}: {
  budget: Budget;
  categoryId: string;
  categoryName: string;
  month: string;
  assigned: number;
  anchor: Anchor;
  onClose: () => void;
  onMoveFunds: () => void;
}) {
  const { lines, ready } = useMovesRead(budget, categoryId, month);
  // It opens with its moves, as tall as they make it.
  if (!useOpenWhenReady(ready)) return null;
  return (
    <Popover open onClose={onClose} anchor={anchor} placement="bottom-end" label={t("{name} moves", { name: categoryName })} className="activity-popover moves-popover">
      <div className="activity-head">
        <strong>{categoryName}</strong>
        <span className="muted">{t("Moves in {month}", { month: monthName(month) })}</span>
      </div>
      {lines.length ? (
        <MoveList lines={lines} label={t("{name} moves", { name: categoryName })} />
      ) : (
        <p className="muted activity-empty">{t("Nothing assigned or moved in this category this month.")}</p>
      )}
      <div className="activity-foot">
        <span>
          {t("Assigned · {amount}", { amount: <strong>{money(assigned)}</strong> })}
        </span>
        <button className="link-button" data-autofocus onClick={onMoveFunds}>
          <ArrowLeftRight size={13} /> {t("Move funds…")}
        </button>
      </div>
    </Popover>
  );
}
