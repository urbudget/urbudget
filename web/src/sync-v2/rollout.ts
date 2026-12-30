import type { Env } from "../env";

// Stable account buckets. Preserve the deployed live and sponsor assignments.
export type Cohort = "live" | "fast" | "private" | "sharing" | "import";
export const cohorts: Cohort[] = ["live", "fast", "private", "sharing", "import"];
export function included(key: string, percent?: string) {
  if (!percent || !/^(?:100|[1-9]?\d)$/.test(percent)) return false;
  let bucket = 2166136261;
  for (const c of key) bucket = Math.imul(bucket ^ c.charCodeAt(0), 16777619);
  return (bucket >>> 0) % 100 < Number(percent);
}

// Optional secret. Its presence restricts the selected accounts, never opens
// a closed feature. Missing keys and malformed lists exclude everyone.
export function pilot(env: Env, feature: Cohort): string[] | null {
  if (env.SYNC_ROLLOUT_PILOTS === undefined) return null;
  try {
    const list = JSON.parse(env.SYNC_ROLLOUT_PILOTS)?.[feature];
    if (Array.isArray(list) && list.every(id => typeof id === "string" && id.length > 0)) return list;
  } catch { /* fail closed */ }
  return [];
}
export function percentage(env: Env, feature: Cohort) {
  return ({
    live:env.SYNC_LIVE_PERCENT, fast:env.SYNC_FAST_SAVES_PERCENT, private:env.SYNC_EFFECTS_PERCENT,
    sharing:env.SYNC_SHARING_PERCENT, import:env.SYNC_IMPORT_PERCENT,
  })[feature];
}
export function selected(env: Env, feature: Cohort, user: string) {
  const key = feature === "live" || feature === "fast" ? user : feature + "/" + user;
  return included(key, percentage(env, feature)) && (pilot(env, feature)?.includes(user) ?? true);
}
export const sponsoring = (env: Env, user: string) => env.SYNC_SHARING_ENABLED === "1" && selected(env,"sharing",user);
export const importing = (env: Env, user: string) => env.SYNC_V2_ENABLED === "1" && selected(env,"import",user);

export function privatePolicy(env: Env, user: string) {
  const mode = env.SYNC_EFFECTS_ENABLED;
  // The historical forced-conversion mode is only for local regression fixtures.
  if (mode === "1" && env.DEV_LOGIN_CODES === "1" && /^http:\/\/(?:localhost|127\.0\.0\.1)(:\d+)?$/.test(env.APP_URL)) return "1";
  return (mode === "updated" || mode === "budget") && selected(env,"private",user) ? mode : "0";
}

// SQL fragments are reused inside the serialised mutation and membership
// decisions. Never trust bootstrap, a cached count, or last-seen age at commit.
const active = (user: string) => `device.user_id=${user} AND device.status='active' AND device.cut_off=0`;
export const registered = (user: string, id?: string) =>
  `EXISTS(SELECT 1 FROM sync_installations_v2 device WHERE ${active(user)}${id ? ` AND device.installation_id=${id}` : ""})`;
export const oldReader = (user: string) =>
  `EXISTS(SELECT 1 FROM sync_installations_v2 device WHERE ${active(user)} AND device.updated<>1)`;
export const privateReady = `(${registered("$user","$id")} AND NOT ${oldReader("$user")})`;

// Only qualified releases. The generic private-reader bit is also sent by
// 1.1.2. This is compatibility evidence, never identity or access authority.
// Explicitly qualify each reader. Keep the exact reported version in confirmed_scope,
// so even an upgrade between supported versions needs fresh sync evidence.
export const sharingReleases = ["1.2.0", "1.2.1"] as const;
export const qualifiedReader = (column: "device.app_version" | "$version" | "app_version") =>
  `COALESCE(${column} IN (${sharingReleases.map(v => `'${v}'`).join(",")}),0)`;
export function sharingReady(user: string, guest = false, id?: string) {
  const scope = "device.platform,device.app_version,acct.key_generation,acct.catalog_epoch";
  // A new unpaid guest has no budget to complete until after acceptance.
  // Only that guest may use the unlocked empty-catalog evidence.
  const empty = guest ? ` OR (device.confirmed_scope=json_array(${scope},'empty')
    AND NOT EXISTS(SELECT 1 FROM sync_heads_v2 h0 WHERE h0.user_id=device.user_id AND h0.state='active')
    AND NOT EXISTS(SELECT 1 FROM sync_members m0 WHERE m0.user_id=device.user_id AND m0.status='active'))` : "";
  return `(${registered(user,id)} AND NOT EXISTS(
    SELECT 1 FROM sync_installations_v2 device LEFT JOIN sync_accounts_v2 acct ON acct.user_id=device.user_id
    WHERE ${active(user)} AND (device.updated<>1 OR NOT ${qualifiedReader("device.app_version")}
      OR device.platform IS NULL OR acct.protocol IS NOT 2 OR acct.key_generation IS NULL
      OR device.confirmed_scope IS NULL OR NOT (device.confirmed_scope=json_array(${scope})${empty}))))`;
}
