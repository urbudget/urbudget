import { supportsPlans } from "./budgetFeatures";
// A category's subcategories in its inspector: add, rename, archive and restore them (the
// engine's createSubcategory, renameSubcategory and setSubcategoryArchived actions). They're
// labels on its spending: money, targets and Available stay the category's, so there's no
// delete and no moving one to another category; archiving keeps history's labels.
import { useCallback, useRef, useState, type FormEvent } from "react";
import { Archive, ArchiveRestore, GraduationCap, Pencil, Plus } from "lucide-react";
import { workflow } from "./steps";
import type { Transform } from "./useBudget";
import { openLearn } from "./guideState";
import { errorText } from "./format";
import { subcategoryIndex, subcategoryName } from "./categories";
import { id, type Budget, type Category, type Subcategory } from "./types";
import { t, tn } from "./i18n";
import "./subcategories.css";


/** A new subcategory's id: `sc-` and an opaque rest, allocated once per name so a retry can't
 * add it twice. */
const newId = () => `sc-${id()}`;

/**
 * The Subcategories section's Add, for every place that adds one (this section, and the budget's
 * "Add subcategory" field and menu, Request 35): the engine's createSubcategory as one Undo step,
 * with its name checks. The first subcategory moves the budget to the newer format with no question
 * (the engine does it with the change). A change that's reviewed (EditReview.tsx) and declined
 * throws ReviewDeclined, and nothing is saved.
 * The same name again for the same category (after a failure) keeps its id, so the engine sees one
 * subcategory. Resolves once added; a failure throws.
 */
export function useAddSubcategory(transform: Transform, onSaved: (message: string) => void) {
  const pending = useRef({ key: "", id: newId() });
  return useCallback(
    async (category: Pick<Category, "id" | "name">, name: string) => {
      const trimmed = name.trim();
      const key = `${category.id}\n${trimmed}`;
      if (pending.current.key !== key) pending.current = { key, id: newId() };
      const { id: allocated } = pending.current;
      await transform([workflow({ type: "createSubcategory", id: allocated, categoryId: category.id, name: trimmed })]);
      pending.current = { key: "", id: newId() };
      onSaved(t("Added {name} to {category}.", { name: trimmed, category: category.name }));
    },
    [transform, onSaved],
  );
}

/** The Subcategories section's Rename and Archive or Restore, as actions with their messages: the
 * budget's subcategory rows offer the same in their menu. */
export const renameSubcategory = (s: Subcategory, name: string) => ({
  action: { type: "renameSubcategory", id: s.id, name },
  message: t("Renamed to {name}.", { name }),
});
export const archiveSubcategory = (s: Subcategory, archived: boolean) => ({
  action: { type: "setSubcategoryArchived", id: s.id, archived },
  message: archived ? t("Archived {name}.", { name: s.name }) : t("Restored {name}.", { name: s.name }),
});

export function SubcategoryManager({
  budget,
  category,
  transform,
  onSaved,
}: {
  budget: Budget;
  category: Category;
  transform: Transform;
  onSaved: (message: string) => void;
}) {
  const index = subcategoryIndex(budget);
  const all = index.children(category.id);
  const active = all.filter((s) => !s.archived);
  const archived = all.filter((s) => s.archived);
  const [name, setName] = useState("");
  const addSubcategory = useAddSubcategory(transform, onSaved);
  const [renaming, setRenaming] = useState<{ id: string; name: string } | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const addField = useRef<HTMLInputElement>(null);
  // Another category's list replaces this one in the same render, with nothing half-typed.
  const [shownFor, setShownFor] = useState(category.id);
  if (shownFor !== category.id) {
    setShownFor(category.id);
    setName("");
    setRenaming(null);
    setError("");
  }
  if (!supportsPlans(budget) || !index.canHaveChildren(category.id)) return null;

  const run = async (action: Record<string, unknown>, message: string) => {
    setBusy(true);
    setError("");
    try {
      await transform([workflow(action)]);
      onSaved(message);
      return true;
    } catch (e) {
      setError(errorText(e));
      return false;
    } finally {
      setBusy(false);
    }
  };
  const add = async (e: FormEvent) => {
    e.preventDefault();
    if (!name.trim() || busy) return;
    setBusy(true);
    setError("");
    try {
      await addSubcategory(category, name);
      setName("");
      addField.current?.focus();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  const rename = async (e: FormEvent) => {
    e.preventDefault();
    if (!renaming || busy) return;
    const trimmed = renaming.name.trim();
    const before = index.get(renaming.id);
    if (!trimmed || !before || trimmed === before.name) return setRenaming(null);
    const change = renameSubcategory(before, trimmed);
    if (await run(change.action, change.message)) setRenaming(null);
  };
  const archive = (s: Subcategory, archived: boolean) => {
    const change = archiveSubcategory(s, archived);
    void run(change.action, change.message);
  };
  const row = (s: Subcategory) => {
    const shown = subcategoryName(index, s);
    if (renaming?.id === s.id)
      return (
        <li key={s.id}>
          <form className="subcategory-rename" onSubmit={rename}>
            <input
              autoFocus
              aria-label={t("Rename {name}", { name: shown })}
              value={renaming.name}
              maxLength={200}
              onChange={(e) => setRenaming({ id: s.id, name: e.target.value })}
              onKeyDown={(e) => {
                if (e.key === "Escape") {
                  e.stopPropagation();
                  setRenaming(null);
                }
              }}
            />
            <button type="submit" className="primary" disabled={busy}>
              {t("Save")}
            </button>
            <button type="button" className="secondary" onClick={() => setRenaming(null)}>
              {t("Cancel")}
            </button>
          </form>
        </li>
      );
    return (
      <li key={s.id}>
        <span className="subcategory-name">{shown}</span>
        {!s.archived && (
          <button
            type="button"
            className="icon-button"
            aria-label={t("Rename {name}", { name: shown })}
            title={t("Rename")}
            disabled={busy}
            onClick={() => setRenaming({ id: s.id, name: s.name })}
          >
            <Pencil size={14} aria-hidden />
          </button>
        )}
        <button
          type="button"
          className="icon-button"
          aria-label={s.archived ? t("Restore {name}", { name: shown }) : t("Archive {name}", { name: shown })}
          title={s.archived ? t("Restore") : t("Archive")}
          disabled={busy}
          onClick={() => archive(s, !s.archived)}
        >
          {s.archived ? <ArchiveRestore size={14} aria-hidden /> : <Archive size={14} aria-hidden />}
        </button>
      </li>
    );
  };
  const heading = `subcategories-${category.id}`;
  return (
    <section className="subcategory-manager" aria-labelledby={heading}>
      <h3 id={heading}>{t("Subcategories")}</h3>
      <p className="muted">
        {t("Every subcategory spends from {category}: its money, target and Available stay the category’s.", { category: category.name })}{" "}
        {/* Learn's example of Food with Groceries and Coffee (guide/content.rs, Request 35). */}
        <button type="button" className="link-button subcategory-learn" onClick={() => openLearn("subcategories")}>
          <GraduationCap size={12} aria-hidden /> {t("Learn more")}
        </button>
      </p>
      {active.length > 0 && <ul aria-label={t("Subcategories of {category}", { category: category.name })}>{active.map(row)}</ul>}
      <form className="subcategory-add" onSubmit={add}>
        <input
          ref={addField}
          aria-label={t("New subcategory of {category}", { category: category.name })}
          placeholder={t("New subcategory")}
          value={name}
          maxLength={200}
          onChange={(e) => setName(e.target.value)}
        />
        <button type="submit" className="secondary" disabled={busy || !name.trim()}>
          <Plus size={14} aria-hidden /> {t("Add")}
        </button>
      </form>
      {error && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
      {archived.length > 0 && (
        <details className="subcategory-archived">
          <summary>{tn(archived.length, "{count} archived", "{count} archived")}</summary>
          <ul aria-label={t("Archived subcategories of {category}", { category: category.name })}>{archived.map(row)}</ul>
        </details>
      )}
    </section>
  );
}
