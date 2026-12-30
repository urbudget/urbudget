import { useEffect, useRef, useState, type ReactNode } from "react";
import { reportingSignal } from "./useReporting";
import { createPortal } from "react-dom";
import { AlertTriangle, ChevronRight } from "lucide-react";
import { api } from "./bridge";
import { useCalculationDay } from "./useCalculationMonth";
import { Modal } from "./forms";
import { money, monthOnly, shiftMonth } from "./format";
import type { Budget } from "./types";
import { getLanguage, msg, t, tn } from "./i18n";
import { PageProgress, Reveal, SlowSpinner, useMeanwhile, useOpenWhenReady, usePageData, warmPage } from "./ui";
import { useSelectionLimit, type AutoAssignEffect, type AutoAssignPreview, type UnderfundedPreview } from "./quickAssignLimit";
import { MASK } from "./privacy";
import { RevealButton, useMasked, useReveal } from "./ui/privacy";

export type Group = "fund" | "history" | "cleanup";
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
  expectedUnassignedAfter?: number,
  expectedFunding?: FundingConfirmation,
) => ({
  type: "autoAssign",
  month,
  mode,
  categories,
  limitToAvailable,
  ...(expectedFunding ? { expectedFunding } : {}),
  ...(expectedUnassignedAfter !== undefined ? { expectedUnassignedAfter } : {}),
  ...(asOfMonth ? { expectedAsOfMonth: asOfMonth } : {}),
  // Each with what the preview showed it had (`before`) and would have (`after`): the engine refuses
  // the action when a category's Assigned is no longer `before`, as another edit since leaves it.
  ...(expectedChanges ? { expectedChanges: expectedChanges.map(({ id, before, after }) => ({ id, before, after })) } : {}),
  // The day the preview was worked out on: a loan minimum due overnight asks for a fresh one.
  ...(expectedAsOfDate ? { expectedAsOfDate } : {}),
});

export type Change = { id: string; before: number; after: number };
/** What a confirmation checks, as the option's preview has it: a capacity only for Underfunded. */
export function fundingConfirmation(after: Pick<AutoAssignPreview, "futureReadyToAssign" | "futureShortfalls">, capacity?: number): FundingConfirmation {
  return { futureReadyToAssign: after.futureReadyToAssign, futureShortfalls: after.futureShortfalls, capacity };
}

type FundingConfirmation = { capacity?: number; futureReadyToAssign: number; futureShortfalls: AutoAssignPreview["futureShortfalls"] };
/** How selected Underfunded was applied: limited or not, and the changes its preview showed. */
export type UnderfundedChoice = { expectedFunding?: FundingConfirmation; limit: boolean; expectedChanges: Change[]; expectedUnassignedAfter: number; asOfDate?: string };

type Preview = Record<string, AutoAssignEffect | null>;

/**
 * What each quick-assign option would do, the engine's figures in one call (`autoAssignOptions`;
 * ui/page.tsx keeps it, per month and selection): `preview` is null while it works. `shown` is what
 * to show meanwhile: after an edit, the same categories' last figures, rather than every option
 * blanking at each change. As categories are ticked one by one, the last selection's hold until
 * the next are in (its options can't be opened: `held`), dimmed once that's slow; never another
 * month's.
 */
function useAutoAssignPreview(budget: Budget, month: string, ids: string[], limit: boolean, asOfDate: string, all: boolean) {
  const asOfMonth = asOfDate.slice(0, 7);
  const read = (month: string) =>
    ["quickAssign", [month, asOfDate, limit, ids], (signal: AbortSignal) => api.autoAssignOptions(budget, month, ids, limit, { asOfMonth, asOfDate, signal }), [budget]] as const;
  const page = usePageData<Preview>(...read(month));
  // Once the month's is in, the months either side are worked out ahead, for This month's panel to
  // come with the rest of the page.
  useEffect(() => {
    if (!all || !page.current) return;
    const stops = [-1, 1].map((step) => warmPage<Preview>(...read(shiftMonth(month, step))));
    return () => stops.forEach((stop) => stop());
  }, [all, page.current, budget, month, asOfDate, limit, ids.join(",")]); // eslint-disable-line react-hooks/exhaustive-deps
  const shown = useMeanwhile(page, month) ?? null;
  return { preview: page.current ? page.data! : null, shown, slow: page.slow, error: !!page.error, retry: page.reload };
}

/** "+1,234.56" or "−1,234.56", with a real minus sign; while amounts are hidden, the mask alone (the sign is hidden too). */
const signed = (n: number, show: (cents: number) => string = money) => {
  const amount = show(Math.abs(n));
  return amount === MASK ? amount : `${n < 0 ? "−" : "+"}${amount}`;
};

export type QuickAssignProps = {
  budget: Budget;
  /** Where a selection's remembered "Only use available money" is kept (quickAssignLimit.ts). */
  budgetId?: string;
  month: string;
  ids: string[];
  /** Every visible category, rather than a selection. */
  all: boolean;
  readyToAssign: number;
  /** Underfunded also says how it was applied, so the action does what its preview showed. */
  onApply: (mode: string, label: string, change: number, asOfMonth: string, underfunded?: UnderfundedChoice) => void;
};

/**
 * Quick assign's figures and the dialog an option opens, for a panel that lays its options out
 * itself (This month, Request 68). `open(mode)` shows an option's dialog; `dialog` is to render.
 */
export function useQuickAssign({ budget, budgetId = "", month, ids, all, readyToAssign, onApply }: QuickAssignProps) {
  // The day too: Tauri refers this month's previews to today, and the apply checks it.
  const asOfDate = useCalculationDay();
  const asOfMonth = asOfDate.slice(0, 7);
  // A selection's Underfunded can be limited to the money there is; every category's always is.
  const selection = useSelectionLimit(budgetId, `${month}\n${ids.join(",")}`);
  const limit = all || selection.limit;
  const { preview, shown, slow, error, retry } = useAutoAssignPreview(budget, month, ids, limit, asOfDate, all);
  // The option open, and the title of the button that opened it when that isn't the option's own
  // name (This month's Fund targets and Return to Unassigned).
  const [opened, setOpened] = useState<{ mode: string; title?: string } | null>(null);
  const option = AUTO_ASSIGN.find((o) => o.mode === opened?.mode);
  // Figures held from before an edit can't be opened until they're worked out again: the window's
  // line, and dimming them, only once that's slow. With none yet, the spinner beside the title.
  const held = !!shown && !preview && !error;
  const dialog =
    option &&
    createPortal(
      <QuickAssignDialog
        key={option.mode}
        option={option}
        title={opened?.title}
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
        readyToAssign={readyToAssign}
        close={() => setOpened(null)}
        confirm={(change, remember, expectedUnassignedAfter, expectedFunding, expectedChanges) => {
          setOpened(null);
          // The toast names what was pressed: "Fund targets: assigned …".
          const label = opened?.title ?? t(option.label);
          if (option.mode !== "underfunded") return onApply(option.mode, label, change, asOfMonth);
          // Only an explicit Remember keeps the choice; otherwise it was for this time. Unticked,
          // a remembered one is forgotten.
          if (!all) {
            if (remember) selection.remember(limit);
            else if (selection.remembered !== null) selection.remember(null);
            else selection.done();
          }
          onApply(option.mode, label, change, asOfMonth, {
            limit, expectedUnassignedAfter, expectedFunding, asOfDate,
            expectedChanges: expectedChanges.map(({ id, before, after }) => ({ id, before, after })),
          });
        }}
      />,
      document.body,
    );
  const open = (mode: string | null, title?: string) => setOpened(mode ? { mode, title } : null);
  return { preview, shown, slow, error, retry, held, open, dialog };
}
export type QuickAssignState = ReturnType<typeof useQuickAssign>;

/** What an option would change: the amount, and where it goes ("to categories", or back "to Unassigned"), or "No change". */
export function quickEffect(qa: QuickAssignState, mode: string) {
  const outcome = qa.shown?.[mode];
  const change = outcome?.net ?? 0;
  if (qa.shown === null) return { amount: "", where: "" as ReactNode, change, none: false };
  if (outcome === null) return { amount: "—", where: "—" as ReactNode, change, none: true };
  if (!outcome?.count) return { amount: t("No change"), where: t("No change") as ReactNode, change, none: true };
  const amount = money(Math.abs(change));
  return {
    amount,
    where: change >= 0 ? t("{amount} to categories", { amount: <b>{amount}</b> }) : t("{amount} back to Unassigned", { amount: <b>{amount}</b> }),
    change,
    none: false,
  };
}

/**
 * An option: its name over what it does, and what it would change in words, so the list reads
 * without opening each one (Request 68). Its dialog shows every change before anything is applied.
 */
export function QuickOption({ qa, mode }: { qa: QuickAssignState; mode: string }) {
  const option = AUTO_ASSIGN.find((o) => o.mode === mode)!;
  const effect = quickEffect(qa, mode);
  return (
    <button className="quick-row" disabled={qa.error || effect.none} onClick={() => qa.open(mode)}>
      <span className="quick-label">{t(option.label)}</span>
      <ChevronRight size={14} className="quick-chevron" aria-hidden />
      <span className={`quick-amount${effect.none ? "" : effect.change > 0 ? " up" : effect.change < 0 ? " down" : ""}`}>{effect.where}</span>
      <span className="quick-what">{t(option.hint)}</span>
    </button>
  );
}

/** Says when the options couldn't be worked out, with a way to try again. */
export function QuickAssignError({ qa }: { qa: QuickAssignState }) {
  if (!qa.error) return null;
  return (
    <p className="form-error" role="alert">
      {t("Could not calculate these options.")} <button className="link-button" onClick={qa.retry}>{t("Retry preview")}</button>
    </p>
  );
}

/** Every option for a selection of categories, in its groups. */
export function QuickAssign(props: QuickAssignProps) {
  const qa = useQuickAssign(props);
  return (
    <section className={`quick-assign${qa.slow && qa.shown ? " stale" : ""}`} aria-label={t("Quick assign")} aria-busy={!qa.preview && !qa.error}>
      <PageProgress active={qa.slow && qa.held} />
      <h3>
        {t("Quick assign")} {!qa.shown && !qa.error && <SlowSpinner size={12} label={t("Calculating")} />}
      </h3>
      <p className="quick-hint">{t("Each option shows its changes first.")}</p>
      <QuickAssignError qa={qa} />
      <QuickGroups qa={qa} groups={["fund", "history", "cleanup"]} />
      {qa.dialog}
    </section>
  );
}

/** Options in their groups, each group under its title. */
export function QuickGroups({ qa, groups, skip = [] }: { qa: QuickAssignState; groups: Group[]; skip?: string[] }) {
  return (
    <>
      {GROUPS.filter((g) => groups.includes(g.id)).map((g) => (
        <div key={g.id} className="quick-group" role="group" aria-label={t(g.title)} inert={qa.held || undefined}>
          <h4>{t(g.title)}</h4>
          {AUTO_ASSIGN.filter((o) => o.group === g.id && !skip.includes(o.mode)).map(({ mode }) => (
            <QuickOption key={mode} qa={qa} mode={mode} />
          ))}
        </div>
      ))}
    </>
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
  title,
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
  readyToAssign,
  close,
  confirm,
}: {
  option: (typeof AUTO_ASSIGN)[number];
  /** The title of the button that opened it, when that isn't the option's name. */
  title?: string;
  /** Undefined while the options are still being worked out; null when this one can't run. */
  outcome: AutoAssignEffect | null | undefined;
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
  readyToAssign: number;
  close: () => void;
  /** `remember`: keep the selection's limit for this budget; `changes`, what its preview showed. */
  confirm: (change: number, remember: boolean, unassignedAfter: number, funding: FundingConfirmation, changes: Change[]) => void;
}) {
  // A change from elsewhere while it's open (a sync, say) works it out again: the last figures
  // stay meanwhile, rather than the dialog emptying, and only fresh ones can be applied.
  useEffect(() => { reportingSignal("assign"); }, []);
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
  // The option in the engine's figures (`autoAssignPreview`): every change, Unassigned after, and
  // what a confirmation checks.
  const result = usePageData<AutoAssignPreview>(
    "quickAssignResult",
    [month, asOfDate, option.mode, ids, all || limit],
    shownOutcome === null ? null : (signal) => api.autoAssignPreview(budget, month, option.mode, ids, all || limit, { asOfMonth, asOfDate, signal }),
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
  const resultError = result.error ?? (underfunded ? funding.error : undefined);
  const resultFresh = result.current && (!underfunded || funding.current) && !resultError;
  // It opens once its figures are in, when that's soon, so it doesn't open small and grow.
  // When they take longer it opens saying it's working them out, and grows to them.
  const pending = !resultError && shownOutcome !== null && (!after || (underfunded && !figures));
  const visible = useOpenWhenReady(!pending);
  const reset = RESETS.has(option.mode);
  const name = (id: string) => budget.categories.find((c) => c.id === id)?.name ?? id;
  const rows: Row[] = (after?.changes ?? [])
    .map((c) => ({ ...c, name: name(c.id), card: !!budget.categories.find((x) => x.id === c.id)?.paymentAccountId }))
    .sort((a, b) => Math.abs(b.after - b.before) - Math.abs(a.after - a.before) || a.name.localeCompare(b.name));
  // The example names a category that gets money where it can: "spent 0.00 on average" explains little.
  const sample = RESETS.has(option.mode) ? rows[0] : (rows.find((r) => r.after > 0) ?? rows[0]);
  const total = after?.net ?? 0;
  // What Apply names: the categories the options counted, known before the rest is worked out.
  const changing = resultError || !shownOutcome ? 0 : shownOutcome.count;
  const unassignedAfter = after?.unassignedAfter ?? 0;
  const shortfalls = after?.futureShortfalls ?? [];
  const overspent = after?.overspentAfter ?? 0;
  const scope = all
    ? tn(count, "The {count} visible category in {month}", "All {count} visible categories in {month}", { month: monthOnly(month) })
    : tn(count, "{count} selected category in {month}", "{count} selected categories in {month}", { month: monthOnly(month) });
  if (!visible) return null;
  return (
    <Modal title={title ?? t("Quick assign: {option}", { option: t(option.label) })} close={close}>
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
            disabled={!resultFresh || !after?.count}
            data-autofocus={!reset || undefined}
            onClick={() => after && confirm(after.net, remember, after.unassignedAfter, fundingConfirmation(after, underfunded ? after.capacity : undefined), after.changes)}
          >
            {changing ? tn(changing, "Apply to {count} category", "Apply to {count} categories") : t("Apply")}
          </button>
        </div>
      </div>
    </Modal>
  );
}
