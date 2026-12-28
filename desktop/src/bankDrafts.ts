import type { BankRow } from "./bridge";
import type { FilingPick } from "./BankCategories";
import type { ReviewChoices } from "./BankImport";

// The service fingerprints the exact statement and candidate sets. Persist only
// sparse decisions. The view's own filing keys contain payees and amounts.
const storage = "simplefin.review.1";
type Draft = { key: string; at: number; choices: [number, string | undefined, FilingPick | undefined][] };
export const filingKey = (r: BankRow) => JSON.stringify([r.id, r.payee, r.date, r.amount, r.categoryId, r.filing]);
function recent(): Draft[] {
  try {
    const items: Draft[] = JSON.parse(localStorage.getItem(storage) || "[]");
    return items.filter((d) => d.at > Date.now() - 7 * 86400000 && Array.isArray(d.choices));
  } catch {
    return [];
  }
}
export function clearDrafts(key?: string) {
  try {
    if (key) localStorage.setItem(storage, JSON.stringify(recent().filter((d) => d.key !== key)));
    else localStorage.removeItem(storage);
  } catch {
    /* Storage may be disabled. In-memory review is still usable. */
  }
}
export function persistDraft(key: string, rows: BankRow[], next: ReviewChoices) {
  if (key.length !== 64) return;
  const choices: Draft["choices"] = [];
  rows.forEach((r, i) => {
    const action = next.picked[r.id];
    const pick = next.categories?.[filingKey(r)];
    if (action || pick) choices.push([i, action, pick]);
  });
  if (!choices.length) return clearDrafts(key);
  const rest = recent()
    .filter((d) => d.key !== key)
    .slice(0, 7);
  try {
    localStorage.setItem(storage, JSON.stringify([{ key, at: Date.now(), choices }, ...rest]));
  } catch {
    clearDrafts(key);
  }
}
export function readDraft(
  key: string | undefined,
  rows: BankRow[],
  evidence: (row: BankRow) => string,
): ReviewChoices | undefined {
  if (!key || key.length !== 64) return;
  const draft = recent().find((d) => d.key === key);
  if (!draft) return;
  const picked: Record<string, string> = {},
    categories: Record<string, FilingPick> = {},
    seen: Record<string, string> = {};
  try {
    for (const [index, action, pick] of draft.choices) {
      const row = rows[index];
      if (!row) return;
      if (action && typeof action === "string") {
        picked[row.id] = action;
        seen[row.id] = evidence(row);
      }
      if (pick?.source === "manual") categories[filingKey(row)] = pick;
    }
    return { picked, categories, evidence: seen };
  } catch {
    return;
  }
}
