import type { Env } from "../env";
import type { Defer } from "./live";
import { cohorts, percentage, sharingReleases, type Cohort } from "./rollout";
import { sha256 } from "../util";

export type Feature = Cohort | "guest" | "publication";
type Decision = "selected" | "outside" | "closed" | "plan" | "older" | "unverified";
export type Observation = {
  feature: Feature;
  decision?: Decision;
  offered?: boolean;
  attempted?: boolean;
  completed?: boolean;
  refused?: boolean;
};

export const monitoring = (env: Env) => env.SYNC_ROLLOUT_MONITOR === "1" && !env.reviewRecipient;
export function configuration(env: Env) {
  const flags = {
    live: env.SYNC_LIVE_ENABLED === "1" && !!env.SYNC_LIVE,
    fast: env.SYNC_FAST_SAVES === "1",
    private: env.SYNC_EFFECTS_ENABLED ?? "0",
    sharing: env.SYNC_SHARING_ENABLED === "1",
    import: env.SYNC_V2_ENABLED === "1",
  };
  return {
    enabled: monitoring(env), sharingRelease: sharingReleases.join(" / "), sharingReleases,
    conversion: env.SYNC_LEGACY_CONVERSION_ENABLED === "1",
    revision: env.SYNC_ROLLOUT_REVISION ?? "unlabelled",
    restricted: env.SYNC_ROLLOUT_PILOTS !== undefined,
    shadow: env.SYNC_LIVE_SHADOW === "1",
    paused: env.SYNC_V2_PUBLICATION_PAUSED === "1",
    admissions: env.SYNC_ADMISSIONS_ENABLED === "1",
    sharedPaused: env.SYNC_SHARED_WRITES_PAUSED === "1",
    features: cohorts.map(feature => ({feature, mode: flags[feature], percent: percentage(env, feature) ?? null})),
  };
}

// Separate configuration changes even within a day. No pilot list enters the dashboard.
export async function policyId(env: Env) {
  return (await sha256(JSON.stringify([configuration(env), env.SYNC_ROLLOUT_PILOTS]))).slice(0,16);
}

// This is deliberately outside publication and receipt transactions. A crash
// can undercount activity but cannot change a result. Replays merge by account.
export function observe(env: Env, user: string, rows: Observation[], defer?: Defer) {
  if (!monitoring(env) || !rows.length) return;
  const at = new Date().toISOString();
  const record = async () => {
    const policy = await policyId(env);
    const data = rows.map(r => [r.feature, r.decision ?? null, +!!r.offered, +!!r.attempted, +!!r.completed, +!!r.refused]);
    await env.DB.prepare(`INSERT INTO sync_rollout_daily
      (day,policy,user_id,feature,evaluated_at,decision,offered,attempted,completed,refused)
      SELECT substr(?1,1,10),?2,?3,json_extract(value,'$[0]'),
        CASE WHEN json_extract(value,'$[1]') IS NOT NULL THEN ?1 END,json_extract(value,'$[1]'),
        json_extract(value,'$[2]'),json_extract(value,'$[3]'),json_extract(value,'$[4]'),json_extract(value,'$[5]')
      FROM json_each(?4) WHERE EXISTS(SELECT 1 FROM users WHERE id=?3)
      ON CONFLICT(day,policy,user_id,feature) DO UPDATE SET
        decision=CASE WHEN excluded.evaluated_at>=coalesce(evaluated_at,'') THEN excluded.decision ELSE decision END,
        evaluated_at=CASE WHEN excluded.evaluated_at>=coalesce(evaluated_at,'') THEN excluded.evaluated_at ELSE evaluated_at END,
        offered=max(offered,excluded.offered),attempted=max(attempted,excluded.attempted),
        completed=max(completed,excluded.completed),refused=max(refused,excluded.refused)
      WHERE (excluded.evaluated_at>=coalesce(evaluated_at,'') AND excluded.decision IS NOT decision)
        OR excluded.offered>offered OR excluded.attempted>attempted
        OR excluded.completed>completed OR excluded.refused>refused`)
      .bind(at,policy,user,JSON.stringify(data)).run();
  };
  const job = record().catch(() => { console.warn("sync_rollout_observation_failed"); });
  try { defer?.(job); } catch { /* local hosts may have no execution context */ }
}

export function offer(feature: Cohort, offered: boolean, open: boolean, held?: Decision): Observation {
  return { feature, offered, decision: held ?? (!open ? "closed" : offered ? "selected" : "outside") };
}

export function publication(env: Env, user: string, results: D1Result[], defer?: Defer) {
  if (!monitoring(env)) return;
  let feature: Feature | undefined, outcome: string | undefined;
  for (const result of results) for (const row of result.results ?? []) {
    const { first_feature, publication_code, first_guest } = row as Record<string,unknown>;
    if (first_feature === "private" || first_feature === "sharing" || first_feature === "import") feature = first_feature;
    if (typeof publication_code === "string") outcome = publication_code;
    if (typeof first_guest === "string") observe(env, first_guest, [{feature:"guest",completed:true}], defer);
  }
  const rows: Observation[] = [];
  if (outcome) rows.push({feature:"publication",attempted:true,completed:outcome==="accepted",refused:outcome!=="accepted"});
  if (feature) rows.push({feature,attempted:true,completed:outcome==="accepted",refused:!!outcome && outcome!=="accepted"});
  observe(env,user,rows,defer);
}
