import type { DateFormat, NumberFormat } from "./format";
import { id, type Budget, type BudgetTemplate } from "./types";

/** The budget schema every budget the app makes from nothing starts at (Request 35). */
export const NEW_BUDGET_SCHEMA = 3;

/** "copy" is Fresh Start, which the engine makes. */
export type BudgetStart = "template" | "blank" | "copy";
export type NewBudgetOptions = {
  name: string;
  currency: string;
  numberFormat: NumberFormat;
  dateFormat: DateFormat;
  start: BudgetStart;
  /** With "template", the template chosen. */
  template?: BudgetTemplate;
};

/**
 * A template's categories, with new ids, and their group order. The engine writes the names in
 * the language in use; from then on they're the person's own names (docs/LOCALIZATION.md).
 */
export const templateCategories = (template: BudgetTemplate): Pick<Budget, "categories" | "groupOrder"> => ({
  categories: template.groups.flatMap((group) =>
    group.categories.map((name) => ({ id: id(), name, group: group.name, target: 0 })),
  ),
  groupOrder: template.groups.map((group) => group.name),
});

/** The first contents of a new budget: empty, or a template's categories. Fresh Start is the engine's (`api.freshStart`). */
export function newBudget(o: NewBudgetOptions): Budget {
  const base: Budget = {
    // A new budget starts in the newer format (Request 35): schema 3, storage protocol 4.
    schemaVersion: NEW_BUDGET_SCHEMA,
    name: o.name.trim(),
    currency: o.currency,
    numberFormat: o.numberFormat,
    dateFormat: o.dateFormat,
    accounts: [],
    categories: [],
    transactions: [],
    assignments: [],
  };
  if (o.start === "template" && o.template?.groups.length) Object.assign(base, templateCategories(o.template));
  return base;
}

export const numberPresets: { label: string; format: Pick<NumberFormat, "decimal" | "group"> }[] = [
  { label: "1,234.56", format: { decimal: ".", group: "," } },
  { label: "1.234,56", format: { decimal: ",", group: "." } },
  { label: "1 234,56", format: { decimal: ",", group: " " } },
  { label: "1'234.56", format: { decimal: ".", group: "'" } },
  { label: "1234.56", format: { decimal: ".", group: "" } },
];
