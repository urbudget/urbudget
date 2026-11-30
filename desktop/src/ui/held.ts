import { useRef } from "react";

/**
 * What a filtered list shows: what fits the filter (`matching`), and whatever it has shown since
 * it was chosen. A row changed so that it no longer fits (a category funded in Underfunded, a line
 * fixed in Need attention) stays where it is, under the pointer, showing its change, rather than
 * vanishing and pulling the rows below it up; one that comes to fit joins it. The list starts
 * afresh whenever `key` changes: another filter, month or budget, or the same filter chosen
 * again. Null when there's no filter (`matching` is null).
 */
export function useHeldView(key: string, matching: ReadonlySet<string> | null): ReadonlySet<string> | null {
  const held = useRef<{ key: string; from: ReadonlySet<string>; ids: ReadonlySet<string> } | null>(null);
  if (!matching) held.current = null;
  else if (held.current?.key !== key) held.current = { key, from: matching, ids: matching };
  else if (held.current.from !== matching) {
    const added = [...matching].filter((id) => !held.current!.ids.has(id));
    // A new set only when it grows, so what's worked out from it is worked out again only then.
    held.current = { key, from: matching, ids: added.length ? new Set([...held.current.ids, ...added]) : held.current.ids };
  }
  return held.current?.ids ?? null;
}
