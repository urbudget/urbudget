import { announce, personalStamp, unlocked, type Caller } from "./resources";
import { statement } from "./repository";
import type { Env } from "../env";
import { ApiError, now, randomId } from "../util";
import { type Defer, dispatch } from "./live";
import { validId } from "./protocol";

/** An account's own record for one shared budget: cells sealed with its account key. The server
 * keeps them in order and shows them to nobody else. Migration 0027 says what is in them. */
export const MAX_CELL = 1_500_000;
export const MAX_CELLS_BODY = 6_000_000;
const cellName = (value: string) => value === "trust" || /^p([0-9]|[12][0-9]|3[01])$/.test(value);
// A member reads and writes their own. So does whoever has claimed an invitation, since a new
// member writes down the owner's key before joining.
const mine = `(EXISTS(SELECT 1 FROM sync_readers WHERE budget_uid=$uid AND user_id=$user)
 OR EXISTS(SELECT 1 FROM sync_invitations WHERE budget_uid=$uid AND claimed_by=$user AND expires_at>$at))`;
const stamp = personalStamp("$user", "$uid");

/** Replaces cells, all or none, for a device that has seen everything up to `after`. */
export async function writeCells(env: Env, caller: Caller, b: Record<string, unknown>, defer?: Defer) {
  const { uid, after, cells } = b;
  const list = cells && typeof cells === "object" && !Array.isArray(cells) ? Object.entries(cells) : [];
  if (!validId(uid) || !Number.isSafeInteger(after) || Number(after) < 0 || !list.length || list.length > 33 ||
      !list.every(([name, sealed]) => cellName(name) && typeof sealed === "string" && sealed.length <= MAX_CELL && /^[A-Za-z0-9_-]+$/.test(sealed)))
    throw new ApiError(400, "invalid_cells", "Invalid personal record.");
  // A pending invitation may pin only the account's small owner-trust
  // record. Test the membership in the same statement as the version CAS.
  const trustOnly = list.length === 1 && list[0][0] === "trust" && (list[0][1] as string).length <= 16384;
  const writer = trustOnly ? mine : "EXISTS(SELECT 1 FROM sync_readers WHERE budget_uid=$uid AND user_id=$user AND status='active')";
  const p = { ...caller, at: now(), uid, after: Number(after), claim: randomId("personal") };
  const db = env.DB, taken = "EXISTS(SELECT 1 FROM sync_delivery_targets WHERE claim=$claim)";
  const results = await db.batch([
    // The account's own devices hear of it, and this row says the write may go ahead.
    statement(db, `INSERT INTO sync_delivery_targets SELECT $claim,$user,COALESCE((SELECT alias FROM sync_readers
      WHERE budget_uid=$uid AND user_id=$user AND status='active'),'') WHERE ${unlocked} AND ${writer} AND ${stamp}=$after RETURNING user_id`, p),
    ...list.map(([cell, sealed]) => statement(db, `INSERT INTO sync_personal(user_id,budget_uid,cell,version,sealed)
      SELECT $user,$uid,$cell,$after+1,$sealed WHERE ${taken}
      ON CONFLICT(user_id,budget_uid,cell) DO UPDATE SET version=excluded.version,sealed=excluded.sealed`, { ...p, cell, sealed: sealed as string })),
    ...announce(db, p),
  ]);
  if (!results[0].results.length) {
    const current = await statement(db, `SELECT ${stamp} AS stamp,${writer} AS mine`, p).first<{ stamp: number; mine: number }>();
    if (!current?.mine) throw new ApiError(409, "access_changed", "Refresh membership.");
    throw new ApiError(409, "personal_changed", "Another of your devices saved first.", { stamp: current.stamp });
  }
  await dispatch(env, results, caller.user, defer);
  return { stamp: Number(after) + 1 };
}
/** The cells changed after `after`, a few megabytes at a time in name order, or only `cell`. */
export async function readCells(env: Env, caller: Caller, uid: string, after: number, from: string, cell: string) {
  const p = { ...caller, at: now(), uid, after, from, cell, room: MAX_CELLS_BODY };
  const [head, page] = await env.DB.batch([
    statement(env.DB, `SELECT ${stamp} AS stamp,(${unlocked} AND ${mine}) AS allowed,
      (SELECT MAX(cell) FROM sync_personal WHERE user_id=$user AND budget_uid=$uid AND version>$after AND $cell IN ('',cell)) AS last`, p),
    statement(env.DB, `SELECT cell,version,sealed FROM (SELECT cell,version,sealed,
        SUM(LENGTH(sealed)) OVER (ORDER BY cell)-LENGTH(sealed) AS before FROM sync_personal
        WHERE user_id=$user AND budget_uid=$uid AND version>$after AND cell>$from AND $cell IN ('',cell)) WHERE before<$room ORDER BY cell`, p),
  ]);
  const { stamp: current, allowed, last } = head.results[0] as { stamp: number; allowed: number; last: string | null };
  if (!allowed) throw new ApiError(409, "access_changed", "Refresh membership.");
  const cells = page.results as { cell: string; version: number; sealed: string }[];
  return { stamp: current, cells, more: !!cells.length && cells.at(-1)!.cell !== last };
}
