import type { Env } from "../env";
import { configuration, policyId } from "./monitor";
import { STAGING_MS } from "./protocol";
import { sharingReady, qualifiedReader } from "./rollout";

// Run on an explicit admin read only. Inventory includes dormant installations.
// It is deliberately separate from the recent activity sample on the Usage page.
export async function rolloutReport(env: Env) {
  const at = new Date().toISOString();
  const [policy, inventory, history] = await Promise.all([
    policyId(env),
    env.DB.prepare(`WITH devices AS (
        SELECT user_id, updated, app_version, coalesce(last_seen_at,created_at)>=?1 AS recent
        FROM sync_installations_v2 WHERE status='active' AND cut_off=0
      ), households AS (
        SELECT user_id,count(*) AS n,sum(updated=1) AS ready,sum(recent) AS seen,
          sum(recent AND updated=1) AS seen_ready FROM devices GROUP BY user_id
      ), legacy AS (
        SELECT user_id FROM sync_keys UNION SELECT user_id FROM sync_budgets
      )
      SELECT
        (SELECT count(*) FROM devices) AS installations,
        (SELECT count(*) FROM devices WHERE app_version IS NULL) AS unknownVersions,
        (SELECT count(*) FROM devices WHERE ${qualifiedReader("app_version")}) AS currentVersion,
        (SELECT count(*) FROM devices WHERE updated<>1 AND NOT recent) AS dormant,
        (SELECT count(*) FROM households WHERE n>1) AS multi,
        (SELECT count(*) FROM households WHERE n>1 AND ready=n) AS multiReady,
        (SELECT count(*) FROM households WHERE seen>0 AND seen_ready=seen AND n>ready) AS hidden,
        (SELECT count(*) FROM legacy l LEFT JOIN sync_accounts_v2 a USING(user_id)
          WHERE coalesce(a.protocol,1)=1) AS legacy,
        (SELECT count(*) FROM sync_accounts_v2 WHERE protocol=2) AS accounts,
        (SELECT count(*) FROM sync_accounts_v2 a LEFT JOIN households h USING(user_id)
          WHERE a.protocol=2 AND h.n IS NULL) AS missing,
        (SELECT count(*) FROM sync_accounts_v2 a JOIN households h USING(user_id)
          WHERE a.protocol=2 AND h.n=h.ready) AS readers,
        (SELECT count(*) FROM sync_accounts_v2 a WHERE a.protocol=2 AND ${sharingReady("a.user_id")}) AS owners,
        (SELECT count(*) FROM sync_heads_v2 h JOIN sync_accounts_v2 a USING(user_id)
          WHERE h.state='active' AND h.upgrade_scope=json_array(h.key_generation,a.catalog_epoch,h.incarnation)
          AND json_extract(h.payload,'$.context.writer') IS NULL) AS reservations,
        (SELECT count(*) FROM sync_heads_v2 h JOIN sync_budget_identities i USING(user_id,budget_id)
          WHERE h.state='active' AND i.key_epoch>0) AS shared,
        (SELECT count(*) FROM sync_members WHERE status='accepted') AS waiting,
        (SELECT count(*) FROM sync_members WHERE status='active') AS members,
        (SELECT count(*) FROM sync_staging_v2) AS staged,
        (SELECT count(*) FROM sync_staging_v2 WHERE expires_at<=?2) AS expired,
        (SELECT max(0,CAST((unixepoch(?2)-unixepoch(min(expires_at))+${STAGING_MS/1000})/60 AS INTEGER))
          FROM sync_staging_v2) AS oldestMinutes,
        (SELECT count(*) FROM sync_recovery_files) AS holds`)
      .bind(new Date(Date.parse(at)-30*86400000).toISOString(), at).first(),
    env.DB.prepare(`SELECT day,policy,feature,count(decision) AS evaluated,
      sum(CASE WHEN decision IN ('selected','outside') THEN 1 ELSE 0 END) AS eligible,
      sum(CASE WHEN decision='selected' THEN 1 ELSE 0 END) AS selected,
      sum(CASE WHEN decision='plan' THEN 1 ELSE 0 END) AS plan,
      sum(CASE WHEN decision='older' THEN 1 ELSE 0 END) AS older,
      sum(CASE WHEN decision='unverified' THEN 1 ELSE 0 END) AS unverified,
      sum(CASE WHEN decision='closed' THEN 1 ELSE 0 END) AS closed,
      sum(offered) AS offered, sum(attempted) AS attempted, sum(completed) AS completed,
      sum(refused) AS refused FROM sync_rollout_daily WHERE day>=date(?1,'-13 days')
      GROUP BY day,policy,feature ORDER BY day DESC,policy,feature`).bind(at).all(),
  ]);
  return { at, policy, settings: configuration(env), inventory, history: history.results };
}
