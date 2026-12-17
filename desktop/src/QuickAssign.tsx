import { useRef, useState } from "react";
import { createPortal } from "react-dom";
import { AlertTriangle, ChevronRight } from "lucide-react";
import { api } from "./bridge";
import { useCalculationDay } from "./useCalculationMonth";
import { Modal } from "./forms";
import { money, monthOnly, shiftMonth } from "./format";
import type { CategorySummary } from "./CategoryRow";
import type { Budget, Summary } from "./types";
import { getLanguage, msg, t, tn } from "./i18n";
import { PageProgress, Reveal, SlowSpinner, useOpenWhenReady, usePageData } from "./ui";
import { useSelectionLimit, type UnderfundedPreview } from "./quickAssignLimit";
import { MASK } from "./privacy";
import { RevealButton, useMasked, useReveal } from "./ui/privacy";

type Group = "fund" | "history" | "cleanup";
export const AUTO_ASSIGN: { mode: string; label: string; group: Group; hint: string }[] = [
  // Labels and hints are English (history entries name options this way); show them with t().
  { mode: "underfunded", label: msg("Underfunded"), group: "fund", hint: msg("Assign what targets still need and cover overspending.") },
  { mode: "assignedLastMonth", label: msg("Assigned last month"), group: "history", hint: msg("Assign what each category got last month.") },
  { mode: "spentLastMonth", label: msg("Spent last month"), group: "history", hint: msg("Assign what each category spent last month.") },
  { mode: "averageAssigned", label: msg("Average assigned"), group: "history", hint: msg("Assign each category's 12-month average assignment.") },
  { mode: "averageSpent", label: msg("Average spent"), group: "history", hint: msg("Assign each category's 12-month average spending.") },
  { mode: "reduceOverfunding", label: msg("Reduce overfunding"), group: "cleanup", hint: msg("Return what's beyond each target to Unassigned.") },
  { mode: "resetAvailable", label: msg("Reset available amounts"), group: "cleanup", hint: msg("Bring every Available to 0.00.") },
  { mode: "resetAssigned", label: msg("Reset assigned amounts"), group: "cleanup", hint: msg("Set this month's assignments to 0.00.") },
];
const GROUPS: { id: Group; title: string }[] = [
  { id: "fund", title: msg("Fund targets") },
  { id: "history", title: msg("Repeat past months") },
  { id: "cleanup", title: msg("Clean up") },
];
/** Options that take money back from every category they touch. */
const RESETS = new Set(["resetAvailable", "resetAssigned"]);

/**
 * The action for an option. Assigning to every category never assigns more than Ready to Assign
 * holds (`limitToAvailable`); a selection does only when asked to. `expectedChanges`, the changes
 * the preview showed, makes the engine refuse when it would now do something else.
 */
export const autoAssignAction = (
  mode: string,
  month: string,
  categories: string[],
  limitToAvailable: boolean,
  asOfMonth?: string,
  expectedChanges?: Change[],
  expectedAsOfDate?: string,
) => ({
  type: "autoAssign",
  month,
  mode,
  categories,
  limitToAvailable,
  ...(asOfMonth ? { expectedAsOfMonth: asOfMonth } : {}),
  ...(expectedChanges ? { expectedChanges: expectedChanges.map(({ id, after }) => ({ id, after })) } : {}),
  // The day the preview was worked out on: a loan minimum due overnight asks for a fresh one.
  ...(expectedAsOfDate ? { expectedAsOfDate } : {}),
});

export type Change = { id: string; before: number; after: number };
/** How selected Underfunded was applied: limited or not, and the changes its preview showed. */
export type UnderfundedChoice = { limit: boolean; expectedChanges: Change[]; asOfDate?: string };
/** One option's effect: the net change to what's assigned, and each category it changes. */
type Outcome = { total: number; changes: Change[] };

type Preview = Record<string, Outcome | null>;

/**
 * What each quick-assign option would change, worked out in one call (ui/page.tsx keeps it, per
 * month and selection): `preview` is null while it works. `shown` is what to show meanwhile:
 * after an edit, the same categories' last figures, rather than every option blanking at each
 * change; never another selection's or month's.
 */
function useAutoAssignPreview(budget: Budget, month: string, ids: string[], limit: boolean, asOfDate: string) {
  const asOfMonth = asOfDate.slice(0, 7);
  const page = usePageData<Preview>(
    "quickAssign",
    [month, asOfDate, limit, ids],
    async (signal) => {
      const result = await api.autoAssignPreview(budget, month, ids, limit, { asOfMonth, signal });
      return Object.fromEntries(
        AUTO_ASSIGN.map(({ mode }) => {
          const changes = result[mode];
          return [mode, changes ? { total: changes.reduce((n, c) => n + c.after - c.before, 0), changes } : null];
        }),
      );
    },
    [budget],
  );
  return { preview: page.current ? page.data! : null, shown: page.data ?? null, slow: page.slow, error: !!page.error, retry: page.reload };
}

/** "+1,234.56" or "−1,234.56", with a real minus sign; while amounts are hidden, the mask alone (the sign is hidden too). */
const signed = (n: number, show: (cents: number) => string = money) => {
  const amount = show(Math.abs(n));
  return amount === MASK ? amount : `${n < 0 ? "−" : "+"}${amount}`;
};

export function QuickAssign({
  budget,
  budgetId = "",
  month,
  ids,
  all,
  summaries,
  readyToAssign,
  onApply,
}: {
  budget: Budget;
  /** Where a selection's remembered "Only use available money" is kept (quickAssignLimit.ts). */
  budgetId?: string;
  month: string;
  ids: string[];
  /** Every visible category, rather than a selection. */
  all: boolean;
  summaries: Map<string, CategorySummary>;
  readyToAssign: number;
  /** Underfunded also says how it was applied, so the action does what its preview showed. */
  onApply: (mode: string, label: string, change: number, asOfMonth: string, underfunded?: UnderfundedChoice) => void;
}) {
  // The day too: Tauri refers this month's previews to today, and the apply checks it.
  const asOfDate = useCalculationDay();
  const asOfMonth = asOfDate.slice(0, 7);
  // A selection's Underfunded can be limited to the money there is; every category's always is.
  const selection = useSelectionLimit(budgetId, `${month}\n${ids.join(",")}`);
  const limit = all || selection.limit;
  const { preview, shown, slow, error, retry } = useAutoAssignPreview(budget, month, ids, limit, asOfDate);
  const [open, setOpen] = useState<string | null>(null);
  const option = AUTO_ASSIGN.find((o) => o.mode === open);
  // Figures held from before an edit can't be opened until they're worked out again: the window's
  // line, and dimming them, only once that's slow. With none yet, the spinner beside the title.
  const held = !!shown && !preview && !error;
  return (
    <section className={`quick-assign${slow && shown ? " stale" : ""}`} aria-label={t("Quick assign")} aria-busy={!preview && !error}>
      <PageProgress active={slow && held} />
      <h3>
        {t("Quick assign")} {!shown && !error && <SlowSpinner size={12} label={t("Calculating")} />}
      </h3>
      <p className="quick-hint">{t("Each option shows its changes first.")}</p>
      {error && (
        <p className="form-error" role="alert">
          {t("Could not calculate these options.")} <button className="link-button" onClick={retry}>{t("Retry preview")}</button>
        </p>
      )}
      {GROUPS.map((g) => (
        <div key={g.id} className="quick-group" role="group" aria-label={t(g.title)} inert={held || undefined}>
          <h4>{t(g.title)}</h4>
          {AUTO_ASSIGN.filter((o) => o.group === g.id).map(({ mode, label, hint }) => {
            const outcome = shown?.[mode];
            const change = outcome?.total ?? 0;
            const ready = shown !== null;
            return (
              <button
                key={mode}
                className="quick-row"
                title={t(hint)}
                disabled={error || (ready && (!outcome || !outcome.changes.length))}
                onClick={() => setOpen(mode)}
              >
                <span className="quick-label">{t(label)}</span>
                <span className={`quick-amount${change > 0 ? " up" : change < 0 ? " down" : ""}`}>
                  {!ready ? "" : outcome === null ? "—" : outcome?.changes.length ? signed(change) : t("No change")}
                </span>
                <ChevronRight size={14} className="quick-chevron" aria-hidden />
              </button>
            );
          })}
        </div>
      ))}
      {option &&
        createPortal(
          <QuickAssignDialog
            key={option.mode}
            option={option}
            outcome={error ? null : preview ? preview[option.mode] : undefined}
            budget={budget}
            month={month}
            asOfMonth={asOfMonth}
            asOfDate={asOfDate}
            ids={ids}
            count={ids.length}
            all={all}
            limit={option.mode === "underfunded" && limit}
            limitControl={option.mode === "underfunded" && !all ? selection : undefined}
            summaries={summaries}
            readyToAssign={readyToAssign}
            close={() => setOpen(null)}
            confirm={(change, remember) => {
              setOpen(null);
              if (option.mode !== "underfunded") return onApply(option.mode, t(option.label), change, asOfMonth);
              // Only an explicit Remember keeps the choice; otherwise it was for this time. Unticked,
              // a remembered one is forgotten.
              if (!all) {
                if (remember) selection.remember(limit);
                else if (selection.remembered !== null) selection.remember(null);
                else selection.done();
              }
              onApply(option.mode, t(option.label), change, asOfMonth, { limit, expectedChanges: preview?.underfunded?.changes ?? [], asOfDate });
            }}
          />,
          document.body,
        )}
    </section>
  );
}

/** What an option does, in words, for this month. `all`: limited to Unassigned, as every category is. */
function explain(mode: string, month: string, all: boolean) {
  const now = monthOnly(month);
  const last = monthOnly(shiftMonth(month, -1));
  const values = { month: now, last };
  switch (mode) {
    case "underfunded":
      return all
        ? t("Assigns what each category still needs for its {month} target, and covers overspending. It never assigns more than Unassigned holds: overspent categories go first, then the targets due soonest, then credit card payments.", values)
        : t("Assigns what each category still needs for its {month} target, and covers overspending. Overspent categories go first, then the targets due soonest.", values);
    case "assignedLastMonth":
      return t("Replaces each category's {month} assignment with what you assigned to it in {last}.", values);
    case "spentLastMonth":
      return t("Replaces each category's {month} assignment with what it spent in {last}. Categories that spent nothing get 0.00, and credit card payments stay as they are.", values);
    case "averageAssigned":
      return t("Replaces each category's {month} assignment with its average monthly assignment over the last 12 months, counted from the first month it was assigned to or spent from.", values);
    case "averageSpent":
      return t("Replaces each category's {month} assignment with its average monthly spending over the last 12 months, counted from the first month it was assigned to or spent from. Credit card payments stay as they are.", values);
    case "reduceOverfunding":
      return t("Lowers the {month} assignment of categories holding more than their target needs, and returns the extra to Unassigned. A credit card payment without a target keeps what its card owes. Other categories without a target stay as they are.", values);
    case "resetAvailable":
      return t("Changes each category's {month} assignment so its Available becomes 0.00. Money set aside, including what carried over from {last}, returns to Unassigned, so a category holding older money gets a negative assignment. Overspent categories are covered.", values);
    case "resetAssigned":
      return t("Sets each category's {month} assignment to 0.00. Carried-over money and spending stay, so each Available drops by what was assigned.", values);
    default:
      return "";
  }
}

type Row = Change & { name: string; card: boolean; availableBefore: number; availableAfter: number };

/** The biggest change, told as a sentence with its real amounts. */
function example(mode: string, month: string, r: Row, money: (cents: number) => string) {
  const last = monthOnly(shiftMonth(month, -1));
  const now = monthOnly(month);
  // Each sentence whole, as the order of its parts differs between languages.
  const v = { name: r.name, month: now, last, before: money(r.before), after: money(r.after) };
  const why = (() => {
    switch (mode) {
      case "underfunded":
        return t("{name} still needs {amount}, so its {month} assignment goes from {before} to {after}.", { ...v, amount: money(r.after - r.before) });
      case "assignedLastMonth":
        return t("You assigned {amount} to {name} in {last}, so its {month} assignment goes from {before} to {after}.", { ...v, amount: money(r.after) });
      case "spentLastMonth":
        return t("{name} spent {amount} in {last}, so its {month} assignment goes from {before} to {after}.", { ...v, amount: money(r.after) });
      case "averageAssigned":
        return t("{name} was assigned {amount} a month on average, so its {month} assignment goes from {before} to {after}.", { ...v, amount: money(r.after) });
      case "averageSpent":
        return t("{name} spent {amount} a month on average, so its {month} assignment goes from {before} to {after}.", { ...v, amount: money(r.after) });
      case "reduceOverfunding":
        return r.card
          ? t("{name} holds {amount} more than its card owes, so its {month} assignment goes from {before} to {after}.", { ...v, amount: money(r.before - r.after) })
          : t("{name} holds {amount} more than its target needs, so its {month} assignment goes from {before} to {after}.", { ...v, amount: money(r.before - r.after) });
      case "resetAvailable":
        return t("{name} has {amount} available, so its {month} assignment goes from {before} to {after}.", { ...v, amount: money(r.availableBefore) });
      case "resetAssigned":
        return t("{name} has {amount} assigned in {month}, so its {month} assignment goes from {before} to {after}.", { ...v, amount: money(r.before) });
      default:
        return t("{name}: its {month} assignment goes from {before} to {after}.", v);
    }
  })();
  return `${why} ${t("Its Available goes from {before} to {after}.", { before: money(r.availableBefore), after: money(r.availableAfter) })}`;
}

/** Explains an option with the budget's own numbers, and applies it only on confirmation. */
function QuickAssignDialog({
  option,
  outcome,
  budget,
  month,
  asOfMonth,
  asOfDate,
  ids,
  count,
  all,
  limit,
  limitControl,
  summaries,
  readyToAssign,
  close,
  confirm,
}: {
  option: (typeof AUTO_ASSIGN)[number];
  /** Undefined while the preview is still being worked out; null when it failed. */
  outcome: Outcome | null | undefined;
  budget: Budget;
  month: string;
  asOfMonth: string;
  /** Its figures are refreshed on a new day, as the preview's are. */
  asOfDate: string;
  ids: string[];
  count: number;
  all: boolean;
  /** Assigns no more than can be assigned safely: always for every category, by choice for a selection. */
  limit: boolean;
  /** "Only use available money" for a selection's Underfunded. */
  limitControl?: ReturnType<typeof useSelectionLimit>;
  summaries: Map<string, CategorySummary>;
  readyToAssign: number;
  close: () => void;
  /** `remember`: keep the selection's limit for this budget. */
  confirm: (change: number, remember: boolean) => void;
}) {
  // A change from elsewhere while it's open (a sync, say) works it out again: the last figures
  // stay meanwhile, rather than the dialog emptying, and only fresh ones can be applied.
  const heldOutcome = useRef(outcome);
  if (outcome !== undefined) heldOutcome.current = outcome;
  const shownOutcome = outcome !== undefined ? outcome : heldOutcome.current;
  const underfunded = option.mode === "underfunded";
  // Hide amounts (F16): the preview is a review of money; its eye shows this dialog's figures
  // until it closes or the window is left.
  const masked = useMasked();
  const reveal = useReveal();
  const shown = (cents: number) => money(cents, { exact: !masked || reveal.revealed });
  const [remember, setRemember] = useState(() => limitControl?.remembered != null);
  const result = usePageData<Summary>(
    "quickAssignResult",
    [month, asOfDate, option.mode, ids, all || limit],
    shownOutcome === null ? null : (signal) => api.autoAssignResult(budget, month, option.mode, ids, all || limit, { asOfMonth, signal }),
    [budget],
  );
  // Underfunded's own figures: what it leaves needed, and what later months hold back.
  const funding = usePageData<UnderfundedPreview>(
    "quickAssignUnderfunded",
    [month, asOfDate, ids, limit],
    underfunded && shownOutcome !== null ? (signal) => api.underfundedPreview(budget, month, ids, limit, { asOfMonth, signal }) : null,
    [budget],
  );
  const after = result.data;
  const figures = underfunded ? funding.data : undefined;
  // Every category the preview changes is in the budget it leaves, or the figures don't add up.
  const missing = !!after && !!shownOutcome && shownOutcome.changes.some((c) => !after.categories.some((x) => x.id === c.id));
  const resultError = result.error ?? (underfunded ? funding.error : undefined) ?? (missing ? "missing" : undefined);
  const resultFresh = result.current && (!underfunded || funding.current) && !resultError;
  // It opens once its figures are in, when that's soon, so it doesn't open small and grow.
  // When they take longer it opens saying it's working them out, and grows to them.
  const pending = !resultError && shownOutcome !== null && (!after || (underfunded && !figures));
  const visible = useOpenWhenReady(!pending);
  const reset = RESETS.has(option.mode);
  const name = (id: string) => budget.categories.find((c) => c.id === id)?.name ?? id;
  const availableAfter = new Map(after?.categories.map((c) => [c.id, c.available]) ?? []);
  const rows: Row[] = (after ? shownOutcome?.changes ?? [] : [])
    .map((c) => {
      const availableBefore = summaries.get(c.id)?.available ?? 0;
      const card = !!budget.categories.find((x) => x.id === c.id)?.paymentAccountId;
      return { ...c, name: name(c.id), card, availableBefore, availableAfter: availableAfter.get(c.id)! };
    })
    .sort((a, b) => Math.abs(b.after - b.before) - Math.abs(a.after - a.before) || a.name.localeCompare(b.name));
  // The example names a category that gets money where it can: "spent 0.00 on average" explains little.
  const sample = RESETS.has(option.mode) ? rows[0] : (rows.find((r) => r.after > 0) ?? rows[0]);
  const total = shownOutcome?.total ?? 0;
  // What Apply names: the categories the preview counted, known before the rest is worked out.
  const changing = resultError || !shownOutcome ? 0 : shownOutcome.changes.length;
  const unassignedAfter = after?.readyToAssign ?? 0;
  const shortfalls = after?.futureShortfalls ?? [];
  const overspent = rows.filter((r) => r.availableAfter < 0 && r.availableAfter < r.availableBefore).length;
  const scope = all
    ? tn(count, "All {count} visible category in {month}", "All {count} visible categories in {month}", { month: monthOnly(month) })
    : tn(count, "{count} selected category in {month}", "{count} selected categories in {month}", { month: monthOnly(month) });
  if (!visible) return null;
  return (
    <Modal title={t("Quick assign: {option}", { option: t(option.label) })} close={close}>
      <div className="qa-dialog">
        <p className="qa-lead">{explain(option.mode, month, all || limit)}</p>
        <p className="qa-scope">{scope}</p>
        {limitControl && (
          <div className="qa-limit">
            <label className="checkbox-label">
              <input type="checkbox" checked={limit} onChange={(e) => limitControl.choose(e.target.checked)} />
              {t("Only use available money")}
            </label>
            <label className="checkbox-label">
              <input type="checkbox" checked={remember} onChange={(e) => setRemember(e.target.checked)} />
              {t("Remember for this budget")}
            </label>
            {limitControl.remembered !== null && (
              <button
                type="button"
                className="link-button"
                onClick={() => {
                  limitControl.remember(null);
                  setRemember(false);
                }}
              >
                {t("Reset")}
              </button>
            )}
          </div>
        )}
        {resultError ? (
          <p className="notice error" role="alert">
            {t("Could not calculate the resulting budget.")}{" "}
            <button
              className="link-button"
              onClick={() => {
                result.reload();
                if (underfunded) funding.reload();
              }}
            >
              {t("Retry result")}
            </button>
          </p>
        ) : (
          shownOutcome === null && <p className="notice error">{t("This option can’t be worked out for these categories.")}</p>
        )}
        {/* Open while waiting only when that's slow: say so at once. */}
        <Reveal open={pending}>
          <p className="qa-loading">
            <SlowSpinner size={14} wait={0}>{t("Working out the changes…")}</SlowSpinner>
          </p>
        </Reveal>
        <Reveal open={!resultError && !!shownOutcome && !!after}>
          <div className="qa-result">
            {masked && (
              <div className="masked-block-bar">
                <RevealButton revealed={reveal.revealed} onToggle={reveal.toggle} label={t("Show amounts")} />
              </div>
            )}
            <div className="qa-stats">
              <div>
                <span>{total >= 0 ? t("Assigns") : t("Returns")}</span>
                <strong className={total > 0 ? "positive" : ""}>{shown(Math.abs(total))}</strong>
                <small>{total >= 0 ? t("to categories") : t("from assignments")}</small>
              </div>
              <div>
                <span>{t("Unassigned")}</span>
                <strong className={unassignedAfter < 0 ? "negative" : ""}>{shown(unassignedAfter)}</strong>
                <small>{t("now {amount}", { amount: shown(readyToAssign) })}</small>
              </div>
              {figures ? (
                <div>
                  <span>{t("Still needed")}</span>
                  <strong>{shown(figures.remainingNeed)}</strong>
                  <small>{t("now {amount}", { amount: shown(figures.neededBefore) })}</small>
                </div>
              ) : (
                <div>
                  <span>{t("Categories")}</span>
                  <strong>{rows.length}</strong>
                  <small>{t("of {count} change", { count })}</small>
                </div>
              )}
            </div>
            {figures && figures.protected > 0 && (
              <p className="qa-same">
                {t("{protected} of Unassigned is held for what later months already have assigned, so {capacity} can be assigned safely now.", {
                  protected: shown(figures.protected),
                  capacity: shown(figures.capacity),
                })}
              </p>
            )}
            {sample && (
              <p className="qa-example">
                <span>{t("For example")}</span>
                {example(option.mode, month, sample, shown)}
              </p>
            )}
            {shortfalls.length > 0 && (
              <p className="qa-warning" role="alert">
                <AlertTriangle size={15} />
                <span>
                  {t("Future funding still needs attention: {shortfalls}. Returned money covers these shortfalls before becoming Unassigned.", {
                    shortfalls: shortfalls
                      .map((s) => t("{month} is short by {amount}", { month: monthOnly(s.month), amount: shown(s.amount) }))
                      .join(getLanguage() === "ar" ? "؛ " : getLanguage() === "ja" || getLanguage() === "zh-Hans" || getLanguage() === "zh-Hant" ? "、" : "; "),
                  })}
                </span>
              </p>
            )}
            <div className="qa-table" role="table" aria-label={t("Changes by category")}>
              <div className="qa-tr qa-th" role="row">
                <span role="columnheader">{t("Category")}</span>
                <span role="columnheader">{t("Assigned")}</span>
                <span role="columnheader">{t("Change")}</span>
                <span role="columnheader">{t("Available after")}</span>
              </div>
              <div className="qa-body">
                {rows.map((r) => (
                  <div key={r.id} className="qa-tr" role="row">
                    <span role="cell" className="qa-name">
                      {r.name}
                    </span>
                    <span role="cell" className="num qa-change">
                      {/* Each amount stays whole with its currency; a narrow column breaks after the arrow (A6-F15). */}
                      <span className="muted"><span>{shown(r.before)}</span> →</span> <span>{shown(r.after)}</span>
                    </span>
                    <span role="cell" className={`num ${r.after > r.before ? "positive" : "muted"}`}>
                      {signed(r.after - r.before, shown)}
                    </span>
                    <span role="cell" className={`num${r.availableAfter < 0 ? " negative" : ""}`}>
                      {shown(r.availableAfter)}
                    </span>
                  </div>
                ))}
              </div>
            </div>
            {count > rows.length && (
              <p className="qa-same">
                {tn(count - rows.length, "{count} category stays the same.", "{count} categories stay the same.")}
              </p>
            )}
            {(unassignedAfter < 0 || overspent > 0) && (
              <p className="qa-warning" role="alert">
                <AlertTriangle size={15} />
                <span>
                  {unassignedAfter < 0 && `${t("This assigns more than you have: Unassigned would be {amount}.", { amount: shown(unassignedAfter) })} `}
                  {overspent > 0 &&
                    tn(overspent, "{count} category ends up overspent, with Available below 0.00.", "{count} categories end up overspent, with Available below 0.00.")}
                </span>
              </p>
            )}
          </div>
        </Reveal>
        <div className="modal-actions qa-actions">
          <small className="muted">{t("You can undo this afterwards.")}</small>
          <button className="secondary" onClick={close} data-autofocus={reset || undefined}>
            {t("Cancel")}
          </button>
          <button
            className={reset ? "danger" : "primary"}
            disabled={!resultFresh || !after || !outcome?.changes.length}
            data-autofocus={!reset || undefined}
            onClick={() => confirm(total, remember)}
          >
            {changing ? tn(changing, "Apply to {count} category", "Apply to {count} categories") : t("Apply")}
          </button>
        </div>
      </div>
    </Modal>
  );
}
