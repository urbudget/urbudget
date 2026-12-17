// A category's subcategories in its inspector: add, rename, archive and restore them (the
// engine's createSubcategory, renameSubcategory and setSubcategoryArchived actions). They're
// labels on its spending: money, targets and Available stay the category's, so there's no
// delete and no moving one to another category; archiving keeps history's labels.
import { useRef, useState, type FormEvent } from "react";
import { Archive, ArchiveRestore, GraduationCap, Pencil, Plus } from "lucide-react";
import { api } from "./bridge";
import { openLearn } from "./guideState";
import { errorText } from "./format";
import { subcategoryIndex, subcategoryName } from "./categories";
import { id, type Budget, type Category, type Subcategory } from "./types";
import { t, tn } from "./i18n";
import "./subcategories.css";

type Transform = (fn: (b: Budget) => Promise<Budget>) => Promise<void>;

/** A new subcategory's id: `sc-` and an opaque rest, allocated once per name so a retry can't
 * add it twice. */
const newId = () => `sc-${id()}`;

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
  const pending = useRef({ name: "", id: newId() });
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
  if (!index.canHaveChildren(category.id)) return null;

  const run = async (action: Record<string, unknown>, message: string) => {
    setBusy(true);
    setError("");
    try {
      await transform((b) => api.action(b, action));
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
    const trimmed = name.trim();
    if (!trimmed || busy) return;
    // The same name again (after a failure) keeps its id, so the engine sees one subcategory.
    if (pending.current.name !== trimmed) pending.current = { name: trimmed, id: newId() };
    const added = await run(
      { type: "createSubcategory", id: pending.current.id, categoryId: category.id, name: trimmed },
      t("Added {name} to {category}.", { name: trimmed, category: category.name }),
    );
    if (added) {
      pending.current = { name: "", id: newId() };
      setName("");
      addField.current?.focus();
    }
  };
  const rename = async (e: FormEvent) => {
    e.preventDefault();
    if (!renaming || busy) return;
    const trimmed = renaming.name.trim();
    const before = index.get(renaming.id);
    if (!trimmed || trimmed === before?.name) return setRenaming(null);
    if (await run({ type: "renameSubcategory", id: renaming.id, name: trimmed }, t("Renamed to {name}.", { name: trimmed })))
      setRenaming(null);
  };
  const archive = (s: Subcategory, archived: boolean) =>
    void run(
      { type: "setSubcategoryArchived", id: s.id, archived },
      archived ? t("Archived {name}.", { name: s.name }) : t("Restored {name}.", { name: s.name }),
    );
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
