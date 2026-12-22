import { AUTO_ASSIGN } from "./QuickAssign";
import { getLanguage, t } from "./i18n";

/** One line of a category's moves for a month. */
export type CategoryMove = {
  key: string;
  /** When it happened; null for the line that stands for changes that were not itemised. */
  at: string | null;
  what: string;
  detail?: string;
  /** `what` is the engine's own record, figures and all (hidden whole while amounts are). */
  raw?: boolean;
  /** The change to the category's Assigned. */
  amount: number;
};

/** One of a category's moves in a month as the engine lists it (search/moves.rs `CategoryMoveLine`). */
export type EngineMove = {
  /** Its position in the history: the line's key. */
  index: number;
  at: string;
  /** "unitemized": an entry the apps don't name themselves, shown as its own record. */
  kind: "assign" | "move" | "quickAssign" | "merge" | "unitemized";
  /** The quick-assign option, or the merged category's name. */
  detail?: string;
  /** The entry's own words, for an unitemized one. */
  description?: string;
  /** What it changed the category's Assigned by. */
  amount: number;
  /** For a move, the category on the other side. */
  otherCategoryId?: string;
};
/**
 * The engine's `categoryMoves` read (search/moves.rs `CategoryMovesRead`): a category's moves in a
 * month, oldest first, and `earlier`, Assigned less them when they don't add up to it (changes
 * made before moves were itemised, or an import); null otherwise.
 */
export type CategoryMovesRead = { assigned: number; moves: EngineMove[]; earlier: number | null };

/** A quick-assign option as the engine records it ("spent last month"), in the language in use. */
const optionName = (detail: string) => {
  if (getLanguage() === "en") return detail;
  const option = AUTO_ASSIGN.find((o) => o.label.toLowerCase() === detail.toLowerCase());
  return option ? t(option.label) : detail;
};

/** Names a move from its category's side: where its money came from or went. */
function describe(m: EngineMove, names: Map<string, string>): Pick<CategoryMove, "what" | "raw"> {
  if (m.kind === "quickAssign") return { what: m.detail ? t("Quick assign: {option}", { option: optionName(m.detail) }) : t("Quick assign") };
  if (m.kind === "merge")
    return { what: m.detail ? t("Merged from {name}", { name: m.detail }) : t("Merged from a deleted category") };
  if (m.kind === "move" && m.otherCategoryId !== undefined) {
    const name = names.get(m.otherCategoryId);
    if (name === undefined) return { what: m.amount > 0 ? t("Moved from a deleted category") : t("Moved to a deleted category") };
    return { what: m.amount > 0 ? t("Moved from {name}", { name }) : t("Moved to {name}", { name }) };
  }
  // Typed amounts, and moves to or from Unassigned.
  if (m.kind === "move" || m.kind === "assign") return { what: m.amount > 0 ? t("Assigned") : t("Returned to Unassigned") };
  // The engine's own record, kept as it was written.
  return { what: m.description ?? "", raw: true };
}

/**
 * The engine's moves of a category in a month as lines, oldest first, each named by where the
 * money came from or went, after "Earlier changes" when they don't add up to its Assigned: the
 * list always adds up to the month's Assigned.
 */
export function moveLines(read: CategoryMovesRead, names: Map<string, string>): CategoryMove[] {
  const lines: CategoryMove[] = read.moves.map((m) => ({ key: String(m.index), at: m.at, amount: m.amount, ...describe(m, names) }));
  if (read.earlier !== null)
    lines.unshift({ key: "earlier", at: null, what: t("Earlier changes"), detail: t("Not itemised"), amount: read.earlier });
  return lines;
}
