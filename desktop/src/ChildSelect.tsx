import { useId } from "react";
import { subcategoryIndex, subcategoryPath } from "./categories";
import type { Budget } from "./types";
import { t } from "./i18n";

/**
 * The subcategory a payee's default or a payee rule fills in with its category (brief 03b):
 * "No subcategory" or an active child of `parent`. A configured child that can't be used any
 * more (archived, deleted, another category's) shows as needing an update, and only the parent
 * is filled in meanwhile. Nothing shows for a category without active children unless one is set.
 */
export function ChildSelect({
  budget,
  parent,
  value,
  onChange,
  label,
  disabled,
}: {
  budget: Budget;
  parent: string | null | undefined;
  value: string | null | undefined;
  onChange: (child: string | null) => void;
  label: string;
  disabled?: boolean;
}) {
  const help = useId();
  const index = subcategoryIndex(budget);
  if (!parent || !index.canHaveChildren(parent)) return null;
  const active = index.children(parent).filter((c) => !c.archived);
  const resolution = index.resolveDefault({ categoryId: parent, subcategoryId: value ?? null });
  const unavailable = !!value && !(resolution.kind === "valid" && !resolution.subcategory.archived);
  if (!active.length && !value) return null;
  const stale = value ? index.get(value) : undefined;
  const category = budget.categories.find((c) => c.id === parent)?.name ?? "";
  return (
    <div className="field child-select">
      <label>
        <span>{label}</span>
        <select
          value={unavailable ? "" : (value ?? "")}
          disabled={disabled}
          aria-describedby={unavailable ? help : undefined}
          onChange={(e) => onChange(e.target.value || null)}
        >
          <option value="">{t("No subcategory")}</option>
          {active.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </select>
      </label>
      {unavailable && (
        <small id={help} className="help warning-text">
          {stale
            ? t("Needs updating: {name} can't be chosen any more, so {category} alone is filled in.", { name: stale.name, category })
            : t("Needs updating: its subcategory no longer exists, so {category} alone is filled in.", { category })}
        </small>
      )}
    </div>
  );
}

/** A category and its child as one label ("Food › Coffee"), the child only while it holds. */
export function pairLabel(budget: Budget, categoryId: string | null | undefined, child: string | null | undefined) {
  const parent = categoryId ? (budget.categories.find((c) => c.id === categoryId)?.name ?? t("Deleted category")) : null;
  if (!parent || !child) return parent;
  const resolution = subcategoryIndex(budget).resolveDefault({ categoryId, subcategoryId: child });
  return resolution.kind === "valid" && !resolution.subcategory.archived ? subcategoryPath(parent, resolution.subcategory.name) : parent;
}
