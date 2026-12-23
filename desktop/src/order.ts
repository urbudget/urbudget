import type { Transaction } from "./types";

type Added = Pick<Transaction, "id" | "date" | "createdAt">;
const compare = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

// Rust compares UTF-8 bytes. Code point order is identical, including for
// imported IDs outside the BMP where UTF-16 string comparison differs.
function compareId(a: string, b: string) {
  for (let i = 0; i < a.length && i < b.length; i++) {
    const left = a.codePointAt(i)!;
    const right = b.codePointAt(i)!;
    if (left !== right) return left < right ? -1 : 1;
    if (left > 0xffff) i++;
  }
  return Math.sign(a.length - b.length);
}

/**
 * The order transactions were added in, oldest first: by date, then by when each was added
 * (`createdAt`; one without, from before the app kept it or from YNAB, counts as older). Two
 * without a time keep the order the register always gave them, by id, so upgrading doesn't
 * reshuffle a day or its running balances. Sort a list in the budget's own order with it: sorting
 * is stable, so ones added at the same moment keep the order they're saved in. Mirrors
 * added_order in domain.rs.
 */
export const byAdded = (a: Added, b: Added) =>
  compare(a.date, b.date) ||
  (a.createdAt || b.createdAt
    ? // A missing time compares as "", before every time.
      compare(a.createdAt || "", b.createdAt || "")
    : compareId(a.id, b.id));
