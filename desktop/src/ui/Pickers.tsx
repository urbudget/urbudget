import { useMemo, type KeyboardEvent } from "react";
import { useAmountsHidden } from "./privacy";
import { Combobox, type Option } from "./Combobox";
import {
  HIDDEN_GROUP,
  activeChildren,
  orderedGroups,
  subcategoryIndex,
  subcategoryName,
  subcategoryPath,
  type IndexedBudget,
} from "../categories";
import { usePayees, type PayeeRow } from "../payees";
import { money, tone } from "../format";
import type { Budget } from "../types";
import { t, useLanguage } from "../i18n";

/** Sentinel value for "Unassigned" (income, or no category). */
export const READY_TO_ASSIGN = "__rta";
/** A subcategory's option, by its id: never a category's id, never saved. */
const CHILD = "\u0000subcategory:";

/** A spending line's subcategory, for a CategoryPicker that offers them (`subcategories`). */
export type SubcategoryChoice = {
  /** The line's child as it is: kept and shown, archived too, while its category stays chosen. */
  value: string | null | undefined;
  /** Whether the line can carry one (index.eligible): spending or a refund with a budget side. */
  eligible: boolean;
  /** Called in place of the picker's `onChange`: the category, with the child chosen with it or
   * null for the category alone. */
  onChange: (categoryId: string, subcategoryId: string | null) => void;
};

/** Searchable category list grouped like the budget, with available balances when given. */
export function CategoryPicker({
  budget,
  value,
  onChange,
  available,
  readyToAssign = false,
  readyToAssignLast = false,
  includeHidden = false,
  includePayment = false,
  exclude,
  label = t("Category"),
  placeholder,
  autoFocus,
  className,
  onKeyDown,
  onCreate,
  onClear,
  disabled,
  subcategories,
}: {
  budget: Pick<Budget, "categories" | "categoryOrder" | "groupOrder"> & Partial<Pick<Budget, "accounts" | "subcategories" | "investments">>;
  /** A category id, READY_TO_ASSIGN, or null for none chosen. */
  value: string | null;
  /** Not called with `subcategories`, which has its own. */
  onChange: (id: string) => void;
  /**
   * Spending editors: offers each category's active subcategories as well, listed under it (its
   * button, or →) and found by name or path, so a category and its detail are one choice. The
   * category itself stays a choice of its own: picking it alone clears the detail.
   */
  subcategories?: SubcategoryChoice;
  /** Available amount per category id, shown on the right. */
  available?: Map<string, number>;
  /** Offer "Unassigned" first; a string replaces its label. */
  readyToAssign?: boolean | string;
  /** List it last instead, under Other: spending already taken from Unassigned keeps showing as
   * that, after the categories it's meant for. */
  readyToAssignLast?: boolean;
  includeHidden?: boolean;
  /** Include credit card payment categories. */
  includePayment?: boolean;
  exclude?: string;
  label?: string;
  placeholder?: string;
  autoFocus?: boolean;
  className?: string;
  onKeyDown?: (e: KeyboardEvent<HTMLInputElement>) => void;
  /** Offers "Create category “…”" for a name no category has; gets the typed name. */
  onCreate?: (name: string) => void;
  /** Emptying the field leaves no category chosen (otherwise the last choice comes back). */
  onClear?: () => void;
  disabled?: boolean;
}) {
  const language = useLanguage();
  // Hide amounts: the amounts beside categories follow it.
  const hidden = useAmountsHidden();
  const create = useMemo(
    () => (onCreate ? { label: t("Create category"), blank: t("New category…"), onCreate } : undefined),
    [onCreate, language],
  );
  const index = subcategories && budget.accounts ? subcategoryIndex(budget as IndexedBudget) : null;
  const offered = !!index && subcategories!.eligible;
  const child = subcategories?.value ?? null;
  // The line's own child shows as chosen while it holds under the category; one that doesn't
  // (removed, another category's, or the line can't carry one) is marked, to clear or replace.
  const own = index && child ? index.get(child) : undefined;
  const holds = !!own && own.categoryId === value && offered;
  const options = useMemo<Option[]>(() => {
    const unassigned: Option[] = readyToAssign
      ? [
          {
            id: READY_TO_ASSIGN,
            label: typeof readyToAssign === "string" ? readyToAssign : t("Unassigned"),
            group: readyToAssignLast ? t("Other") : t("Income"),
            keywords: "income inflow unassigned ready to assign",
          },
        ]
      : [];
    const list: Option[] = readyToAssignLast ? [] : unassigned;
    for (const group of orderedGroups(budget, { hidden: includeHidden }))
      for (const c of group.categories) {
        if ((!includePayment && c.paymentAccountId) || c.id === exclude) continue;
        const amount = available?.get(c.id);
        const groupName = group.name === HIDDEN_GROUP ? t("Hidden") : group.name;
        list.push({
          id: c.id,
          label: c.name,
          group: groupName,
          detail: amount === undefined ? undefined : money(amount),
          detailTone: amount === undefined ? undefined : tone(amount),
        });
        if (!offered) continue;
        // Active children only, and the line's own archived one so it shows as chosen.
        const children = activeChildren(index!, c.id);
        if (holds && own!.archived && own!.categoryId === c.id) children.push(own!);
        for (const s of children) {
          const name = subcategoryName(index!, s);
          list.push({
            id: CHILD + s.id,
            label: subcategoryPath(c.name, name),
            short: name,
            parent: c.id,
            group: groupName,
            description: s.archived ? t("Archived") : undefined,
            // The money is the category's: shown once on it, and named as its when a search
            // lists the subcategory on its own.
            searchDetail:
              amount === undefined ? undefined : (
                <span title={t("Available in {category}", { category: c.name })}>
                  <span className="sr-only">{t("Available in {category}", { category: c.name })} </span>
                  {money(amount)}
                </span>
              ),
            detailTone: amount === undefined ? undefined : tone(amount),
          });
        }
      }
    return readyToAssignLast ? [...list, ...unassigned] : list;
  }, [budget.categories, budget.categoryOrder, budget.groupOrder, budget.subcategories, offered, holds, own, available, readyToAssign, readyToAssignLast, includeHidden, includePayment, exclude, language, hidden]);
  const stale = !!subcategories && !!child && !!value && value !== READY_TO_ASSIGN && !holds;
  const picker = (
    <Combobox
      options={options}
      value={holds ? CHILD + child : value}
      onChange={
        subcategories
          ? (id) => {
              if (!id.startsWith(CHILD)) return subcategories.onChange(id, null);
              const s = index?.get(id.slice(CHILD.length));
              if (s) subcategories.onChange(s.categoryId, s.id);
            }
          : onChange
      }
      label={label}
      placeholder={placeholder ?? t("Choose a category")}
      autoFocus={autoFocus}
      className={className}
      onKeyDown={onKeyDown}
      create={create}
      onClear={onClear}
      disabled={disabled}
    />
  );
  if (!stale) return picker;
  // A saved choice that no longer holds here: it counts as the category's own spending, and
  // stays as it is until cleared or replaced.
  return (
    <span className="with-subcategory-note">
      {picker}
      <small className="subcategory-unavailable">
        {t("Subcategory unavailable")}{" "}
        <button type="button" className="link-button" onClick={() => subcategories!.onChange(value!, null)}>
          {t("Clear")}
        </button>
      </small>
    </span>
  );
}

const TRANSFER = "\u0000transfer:";
/** How a transfer to or from another account reads in the payee field. */
export const transferPayee = (name: string) => t("Transfer: {name}", { name });

/**
 * Payee field with suggestions, most used first, as the engine lists them (payees.ts). `onPick`
 * gets the payee chosen from the list. With `transfers`, the other accounts are offered first ("Transfer: Savings"), as in YNAB.
 */
export function PayeeInput({
  budget,
  value,
  onChange,
  onPick,
  transfers,
  onTransfer,
  label = t("Payee"),
  placeholder = t("Payee"),
  autoFocus,
  className,
  onKeyDown,
}: {
  budget: Budget;
  value: string;
  onChange: (name: string) => void;
  onPick?: (payee: PayeeRow) => void;
  /** Accounts that can be chosen as a transfer. */
  transfers?: { id: string; name: string }[];
  onTransfer?: (accountId: string) => void;
  label?: string;
  placeholder?: string;
  autoFocus?: boolean;
  className?: string;
  onKeyDown?: (e: KeyboardEvent<HTMLInputElement>) => void;
}) {
  const listed = usePayees(budget)?.payees;
  const payees = useMemo(() => listed ?? [], [listed]);
  // A name no payee has yet is kept as typed: the transaction makes it a payee once it's saved.
  const language = useLanguage();
  const create = useMemo(() => ({ label: t("New payee"), onCreate: () => {} }), [language]);
  const options = useMemo<Option[]>(
    () => [
      ...(transfers ?? []).map((a) => ({
        id: TRANSFER + a.id,
        label: transferPayee(a.name),
        group: t("Transfers"),
        keywords: "transfer move",
      })),
      ...payees.map((p) => ({ id: p.name, label: p.name, group: transfers?.length ? t("Payees") : undefined })),
    ],
    [payees, transfers, language],
  );
  return (
    <Combobox
      freeText
      options={options}
      text={value}
      onTextChange={onChange}
      onChange={(name) => {
        if (name.startsWith(TRANSFER)) return onTransfer?.(name.slice(TRANSFER.length));
        const info = payees.find((p) => p.name === name);
        if (info) onPick?.(info);
      }}
      label={label}
      placeholder={placeholder}
      autoFocus={autoFocus}
      className={className}
      onKeyDown={onKeyDown}
      groupHints={false}
      create={create}
    />
  );
}
