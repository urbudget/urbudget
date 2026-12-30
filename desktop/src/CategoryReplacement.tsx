import { supportsPlans } from "./budgetFeatures";
import { useEffect, useMemo, useState } from "react";
import { api } from "./bridge";
import { workflow } from "./steps";
import type { Transform } from "./useBudget";
import { Modal } from "./forms";
import { CategoryPicker, Placeholder, READY_TO_ASSIGN } from "./ui";
import { errorText, monthName } from "./format";
import { codeOf } from "./engineCall";
import type { CategoryReplacementPreview, ReplacementFigures } from "./engineReads";
import { formatCount, list, t, tn } from "./i18n";
import { id, type Budget, type Category } from "./types";
import { RevealButton, RevealScope, useMasked, useMoney, useReveal } from "./ui/privacy";

type Loans = "move" | "unlink";
/** A new subcategory's ID, as subcategories.rs takes them: `sc-` and an opaque rest. */
const newSubcategoryId = () => `sc-${id()}`;

/**
 * Deleting a category: its history moves to another category or to Unassigned, and it can stay
 * on as a subcategory of the one it moves to (brief 03b; category_replace.rs). The engine's
 * preview says what moves, what gets the subcategory, and each affected month's figures; the
 * delete carries that preview's key, so a budget that changed meanwhile asks again.
 */
export function DeleteCategory({
  budget,
  category,
  available,
  transform,
  close,
  done,
}: {
  budget: Budget;
  category: Category;
  available: Map<string, number>;
  transform: Transform;
  close: () => void;
  /** After it's deleted, with what to say. */
  done: (message: string) => void;
}) {
  const [target, setTarget] = useState<string | null>(READY_TO_ASSIGN);
  const [keep, setKeep] = useState(false);
  const [name, setName] = useState(category.name);
  // One ID per dialog, so a retry after a save that landed isn't a second subcategory.
  const [childId] = useState(newSubcategoryId);
  const [loans, setLoans] = useState<Loans | null>(null);
  const [relink, setRelink] = useState(false);
  const [shared, setShared] = useState(false);
  const [shown, setShown] = useState<CategoryReplacementPreview | null>(null);
  const [error, setError] = useState("");
  const [changed, setChanged] = useState(false);
  const [busy, setBusy] = useState(false);
  const [reread, setReread] = useState(0);
  const masked = useMasked();
  const reveal = useReveal();
  const replacement = target === READY_TO_ASSIGN ? null : target;
  const same = shown?.sameName ?? [];
  const active = same.find((s) => !s.archived);
  const archived = same.find((s) => s.archived);
  const keeping = supportsPlans(budget) && keep && !!shown?.keepOffered && !!replacement;
  const request = useMemo(() => {
    const r: Record<string, unknown> = { id: category.id, replacement };
    if (keeping)
      r.keepAsSubcategory = active
        ? { mode: "reuse", id: active.id }
        : archived
          ? { mode: "restore", id: archived.id }
          : { mode: "create", id: childId, name: name.trim() || category.name };
    if (loans) r.loans = loans;
    if (relink) r.relinkTarget = true;
    if (shared) r.confirmSharedLoans = true;
    return r;
  }, [category.id, replacement, keeping, active?.id, archived?.id, childId, name, loans, relink, shared]);
  const asked = JSON.stringify(request);
  useEffect(() => {
    const controller = new AbortController();
    api.categoryReplacementPreview(budget, request, controller.signal).then(
      (p) => !controller.signal.aborted && setShown(p),
      (e) => !controller.signal.aborted && setError(errorText(e)),
    );
    return () => controller.abort();
  }, [budget, asked, reread]);
  // What was confirmed belongs to the request: changing it is a new question.
  useEffect(() => setChanged(false), [asked]);

  const used = shown?.used ?? false;
  const ready = !!shown && shown.id === category.id && shown.replacement === replacement && !shown.error;
  const usage = shown?.counts ?? shown?.usage;
  const destination = budget.categories.find((c) => c.id === replacement)?.name ?? "";
  const moves = usage
    ? list(
        [
          usage.transactions ? tn(usage.transactions, "{count} transaction", "{count} transactions", { count: formatCount(usage.transactions) }) : "",
          usage.schedules ? tn(usage.schedules, "{count} schedule", "{count} schedules", { count: formatCount(usage.schedules) }) : "",
          usage.payees ? tn(usage.payees, "{count} payee default", "{count} payee defaults", { count: formatCount(usage.payees) }) : "",
          usage.rules ? tn(usage.rules, "{count} rule", "{count} rules", { count: formatCount(usage.rules) }) : "",
          usage.loans ? tn(usage.loans, "{count} loan", "{count} loans", { count: formatCount(usage.loans) }) : "",
          usage.termDeposits ? tn(usage.termDeposits, "{count} term deposit", "{count} term deposits", { count: formatCount(usage.termDeposits) }) : "",
          usage.savingsGoals ? tn(usage.savingsGoals, "{count} savings goal", "{count} savings goals", { count: formatCount(usage.savingsGoals) }) : "",
          usage.assignments ? t("its assigned money") : "",
        ].filter(Boolean),
      )
    : "";
  // The engine's summary month (this month, or a later one the delete moves); the last of `months`
  // is the rollover after it, January on 17 December.
  const month = shown?.summaryMonth ? shown.months?.find((m) => m.month === shown.summaryMonth) : undefined;

  const submit = async () => {
    if (!ready || busy) return;
    setBusy(true);
    setError("");
    try {
      // Unused, it goes without a replacement, which the engine allows only for a category nothing uses.
      const action = used || keeping
        ? { type: "deleteCategory", ...request, confirmedPreviewKey: shown!.previewKey }
        : { type: "deleteCategory", id: category.id };
      await transform([workflow(action)]);
      done(
        keeping
          ? t("Deleted {name}. It's a subcategory of {category} now.", { name: category.name, category: destination })
          : t("Deleted {name}.", { name: category.name }),
      );
    } catch (e) {
      if (codeOf(e) === "STALE_PREVIEW") {
        // Nothing changed: read again and ask again.
        setChanged(true);
        setReread((n) => n + 1);
      } else setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal title={t("Delete {name}?", { name: category.name })} close={close} className="replace-category" ready={!!shown || !!error}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        {!shown ? (
          <Placeholder height={48} />
        ) : used ? (
          <>
            <p>{t("It has {what}.", { what: moves })}</p>
            <label>
              {t("Move its transactions, scheduled transactions and assigned money to")}
              <CategoryPicker
                budget={budget}
                value={target}
                onChange={(c) => {
                  setTarget(c);
                  setLoans(null);
                  setRelink(false);
                  setShared(false);
                }}
                available={available}
                exclude={category.id}
                readyToAssign={t("Unassigned (release its money)")}
                includeHidden
                label={t("Move history to")}
                // The dialog chose its focus while the preview was still loading (A6-F34).
                autoFocus
              />
            </label>
          </>
        ) : (
          <p>{t("It has no transactions or assigned money.")}</p>
        )}
        {supportsPlans(budget) && shown?.keepOffered && replacement && (
          <fieldset className="replace-keep">
            <label className="checkbox-label">
              <input type="checkbox" checked={keep} onChange={(e) => setKeep(e.target.checked)} />
              {t("Keep {name} as a subcategory of {category}", { name: category.name, category: destination })}
            </label>
            {keep &&
              (active ? (
                <p className="help">{t("Uses {category}'s subcategory {name}.", { category: destination, name: active.name })}</p>
              ) : archived ? (
                <p className="help">{t("Restores {category}'s archived subcategory {name}.", { category: destination, name: archived.name })}</p>
              ) : (
                <label>
                  {t("Subcategory name")}
                  <input value={name} maxLength={200} onChange={(e) => setName(e.target.value)} />
                </label>
              ))}
            {keep && shown.counts && (
              <p className="help">
                {tn(shown.counts.labeled, "{count} line gets the subcategory.", "{count} lines get the subcategory.", { count: formatCount(shown.counts.labeled) })}{" "}
                {shown.counts.keptPlain > 0 &&
                  tn(shown.counts.keptPlain, "{count} line can't have one and stays {category}'s own.", "{count} lines can't have one and stay {category}'s own.", {
                    count: formatCount(shown.counts.keptPlain),
                    category: destination,
                  })}
              </p>
            )}
          </fieldset>
        )}
        {shown && shown.fundedLoans.length > 0 && replacement && (
          <fieldset className="replace-loans">
            <legend>{t("Loan payoff plan")}</legend>
            <label className="checkbox-label">
              <input type="radio" name="replace-loans" checked={loans === "move"} onChange={() => setLoans("move")} />
              {t("Fund it from {category}", { category: destination })}
            </label>
            <label className="checkbox-label">
              <input type="radio" name="replace-loans" checked={loans === "unlink"} onChange={() => setLoans("unlink")} />
              {t("Stop funding it from a category")}
            </label>
            {loans === "move" && shown.replacementTarget === "other" && (
              <label className="checkbox-label">
                <input type="checkbox" checked={relink} onChange={(e) => setRelink(e.target.checked)} />
                {t("Replace {category}'s own target with the loan's", { category: destination })}
              </label>
            )}
            {loans === "move" && shown.replacementTarget === "loan" && (
              <label className="checkbox-label">
                <input type="checkbox" checked={shared} onChange={(e) => setShared(e.target.checked)} />
                {t("Fund this loan from {category} along with the loans it funds already", { category: destination })}
              </label>
            )}
          </fieldset>
        )}
        {month && ready && used && (
          // Hide amounts (F16): the figures to check before deleting are a review of money; its eye
          // shows them until the dialog closes or the window is left.
          <RevealScope revealed={reveal.revealed}>
          {masked && (
            <div className="masked-block-bar">
              <RevealButton revealed={reveal.revealed} onToggle={reveal.toggle} label={t("Show amounts")} />
            </div>
          )}
          <div className="replace-figures">
          <table className="data-table" aria-label={t("Before and after, {month}", { month: monthName(month.month) })}>
            <thead>
              <tr>
                <th />
                <th className="num">{t("Before")}</th>
                <th className="num">{t("After")}</th>
              </tr>
            </thead>
            <tbody>
              <Row label={t("Unassigned")} pick={(f) => f.readyToAssign} before={month.before} after={month.after} />
              {replacement && <Row label={destination} pick={(f) => f.replacement ?? 0} before={month.before} after={month.after} />}
              <Row label={t("Overspending")} pick={(f) => f.overspending} before={month.before} after={month.after} />
              <Row label={t("Set aside for card payments")} pick={(f) => f.reserved} before={month.before} after={month.after} />
            </tbody>
          </table>
          </div>
          </RevealScope>
        )}
        {changed && (
          <p className="form-error" role="alert">
            {t("The category or its history changed since you checked. Check the figures again and confirm.")}
          </p>
        )}
        {(error || shown?.error) && !changed && (
          <p className="form-error" role="alert">
            {error || shown?.error}
          </p>
        )}
        <div className="modal-actions">
          <button type="button" className="secondary" onClick={close}>
            {t("Cancel")}
          </button>
          <button className="danger" disabled={!ready || busy || (keep && !name.trim())}>
            {t("Delete category")}
          </button>
        </div>
      </form>
    </Modal>
  );
}

function Row({
  label,
  pick,
  before,
  after,
}: {
  label: string;
  pick: (f: ReplacementFigures) => number;
  before: ReplacementFigures;
  after: ReplacementFigures;
}) {
  const money = useMoney();
  return (
    <tr>
      <th scope="row">{label}</th>
      <td className="num">{money(pick(before))}</td>
      <td className="num">{money(pick(after))}</td>
    </tr>
  );
}
