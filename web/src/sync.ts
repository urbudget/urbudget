// Shared subscription, usage and object cleanup for current and imported accounts.
import type { AppEnv } from "./env";
import { SYNC_STATUSES } from "./billing/provider";
import { now } from "./util";
import { reclaimObjects } from "./sync-v2/objects";

export async function syncActive(db: D1Database, userId: string): Promise<boolean> {
  const row = await db
    .prepare(
      `SELECT 1 FROM subscriptions WHERE user_id = ?1 AND status IN (${SYNC_STATUSES.map((s) => `'${s}'`).join(",")})
       AND ((id NOT LIKE 'google:%' AND id NOT LIKE 'apple:%') OR current_period_end > ?2) LIMIT 1`,
    )
    .bind(userId, now())
    .first();
  return !!row;
}

export async function syncUsage(db: D1Database, userId: string | null = null) {
  const query = db.prepare(`SELECT COALESCE(SUM(active),0) AS budgets,
    COUNT(DISTINCT CASE WHEN active=1 THEN user_id END) AS users,COALESCE(SUM(size),0) AS bytes
    FROM (SELECT user_id,size,1 AS active FROM sync_budgets
      UNION ALL SELECT user_id,size,state='active' AS active FROM sync_heads_v2)
    ${userId === null ? "" : "WHERE user_id=?1"}`);
  return (userId === null ? query : query.bind(userId)).first<{ budgets: number; users: number; bytes: number }>();
}

/** Cleanup failures remain queued by the database triggers for the next sweep. */
async function cleanObjects(env: AppEnv["Bindings"], keys: string[]) {
  await reclaimObjects(env, keys);
}

export async function cleanupSyncObjects(env: AppEnv["Bindings"], owner?: string) {
  const deadline = Date.now() + 10_000;
  let after = "";
  // Bound each sweep's work and time between batches. Failed keys are retried next
  // sweep rather than monopolizing its first page. Owner cleanup bypasses backlog.
  for (let page = 0; page < 20 && Date.now() < deadline; page++) {
    const rows = await env.DB.prepare(owner
      ? `SELECT object_key FROM sync_objects_v2 WHERE user_id=?1 AND object_key>?2 ORDER BY object_key LIMIT 1000`
      : `SELECT object_key FROM sync_object_garbage WHERE object_key>?1 ORDER BY object_key LIMIT 1000`)
      .bind(...(owner ? [owner, after] : [after])).all<{ object_key: string }>();
    if (!rows.results.length) break;
    await cleanObjects(env, rows.results.map(row => row.object_key));
    after = rows.results.at(-1)!.object_key;
    if (rows.results.length < 1000) break;
  }
}
