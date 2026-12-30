// Only the reporting Worker has these bindings. We never restore the erasure log
// along with a summary snapshot. Each transaction can be replayed independently.
import type { Env } from "./env";

export function stores(env: Env) {
  const db = env.REPORT_DB,
    log = env.REPORT_ERASURES;
  if (!db || !log || db === log || db === env.DB || log === env.DB) return;
  return { db, log };
}

export async function withdraw(env: Env, owner: string, until: string) {
  const pair = stores(env);
  if (!pair) throw new Error("Reports unavailable");
  const { log } = pair;
  // Commit the durable intent first. Duplicate requests reuse the same sequence.
  await log.batch([
    log
      .prepare(
        "INSERT OR IGNORE INTO erasure_log SELECT high+1, ?1, ?2 FROM erasure_head WHERE id=1",
      )
      .bind(owner, until),
    log.prepare(
      "UPDATE erasure_head SET high=MAX(high,(SELECT COALESCE(MAX(seq),0) FROM erasure_log)) WHERE id=1",
    ),
  ]);
  const recorded = await log
    .prepare("SELECT seq FROM erasure_log WHERE owner=?1")
    .bind(owner)
    .first<number>("seq");
  if (!recorded || !(await reconcile(env)))
    throw new Error("Reporting deletion pending");
}

// Bound each pass. A large rollback may require several passes before intake
// or aggregate views reopen. The control row survives expiration of log entries.
export async function reconcile(env: Env): Promise<boolean> {
  const pair = stores(env);
  if (!pair) return false;
  const { db, log } = pair;
  const applied = await db
    .prepare("SELECT applied FROM erasure_cursor WHERE id=1")
    .first<number>("applied");
  const high = await log
    .prepare("SELECT high FROM erasure_head WHERE id=1")
    .first<number>("high");
  if (applied === null || high === null || applied > high) return false;
  if (applied === high) return true;
  const { results } = await log
    .prepare(
      "SELECT seq,owner,until_day FROM erasure_log WHERE seq>?1 AND seq<=?2 ORDER BY seq LIMIT 32",
    )
    .bind(applied, high)
    .all<{ seq: number; owner: string; until_day: string }>();
  const through = results.length === 32 ? results[31].seq : high;
  // Every mutation and the watermark share one transaction. Concurrent replays
  // may repeat an erasure but cannot move the cursor backwards.
  await db.batch([
    ...results.flatMap((r) => [
      db
        .prepare(
          "INSERT OR REPLACE INTO withdrawn(owner,until_day) VALUES(?1,?2)",
        )
        .bind(r.owner, r.until_day),
      db.prepare("DELETE FROM summary WHERE owner=?1").bind(r.owner),
    ]),
    db
      .prepare("UPDATE erasure_cursor SET applied=MAX(applied,?1) WHERE id=1")
      .bind(through),
  ]);
  return through === high;
}
