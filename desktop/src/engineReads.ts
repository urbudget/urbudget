/** Brief 03b's engine reads (payee_rules.rs and category_replace.rs), as they come back. */

/** What a payee rule edit and running the rules again would change. */
export type PayeeRulePreview = {
  count: number;
  renamed: number;
  filled: number;
  transactionIds: string[];
  previewKey: string;
};

export type ReplacementUsage = {
  transactions: number;
  lines: number;
  labeled: number;
  keptPlain: number;
  termDeposits?: number;
  savingsGoals?: number;
  schedules: number;
  payees: number;
  rules: number;
  assignments: number;
  loans: number;
  subcategories: number;
};
export type ReplacementFigures = {
  source?: number;
  replacement?: number;
  readyToAssign: number;
  overspending: number;
  reserved: number;
};
/** What deleting a category into a replacement would do. `error` says why it can't as asked. */
export type CategoryReplacementPreview = {
  id: string;
  name: string;
  replacement: string | null;
  usage: ReplacementUsage;
  used: boolean;
  keepOffered: boolean;
  keepRefusal: string | null;
  /** The replacement's subcategories with the deleted category's name. */
  sameName: { id: string; name: string; archived: boolean }[];
  fundedLoans: string[];
  replacementTarget: "none" | "loan" | "other" | null;
  error?: string;
  counts?: ReplacementUsage;
  months?: { month: string; before: ReplacementFigures; after: ReplacementFigures }[];
  /** The month of `months` a summary shows: this month, or a later one the delete moves. The last of `months` is the rollover after it. */
  summaryMonth?: string | null;
  sameAsPlain?: boolean;
  previewKey?: string;
};
