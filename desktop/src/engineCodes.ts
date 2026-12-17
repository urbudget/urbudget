/**
 * The engine's coded refusals that a form answers itself rather than showing (brief 03b). Each
 * starts the error's message; `errorText` drops it, so the code never reaches the screen.
 * Neither changes anything: the form reads afresh and asks the person again. Never retried by
 * itself.
 */
export const STALE_PREVIEW = "STALE_PREVIEW:";
/** Money back fits a deposit only with less subcategory detail (reimburse.rs). */
export const CONFIRM_REDUCED_DETAIL = "CONFIRM_REDUCED_DETAIL:";

const CODES = [STALE_PREVIEW, CONFIRM_REDUCED_DETAIL] as const;
export type EngineCode = (typeof CODES)[number];

/** The code a thrown value starts with, read before any formatting. */
export function engineCode(e: unknown): EngineCode | null {
  const raw = String(e instanceof Error ? e.message : e).replace(/^(Error: )+/, "");
  return CODES.find((code) => raw.startsWith(code)) ?? null;
}
