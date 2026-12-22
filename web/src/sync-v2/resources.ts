import { statement, headJson, entitlement } from "./repository";
import type { Manifest } from "./protocol";
import type { Env } from "../env";
import { now, randomId, ApiError } from "../util";
import { dispatch } from "./live";
import { validId } from "./protocol";
type Params = Record<string, string | number | null>;

export const validSession = `EXISTS(SELECT 1 FROM sessions WHERE id=$session AND user_id=$user AND expires_at>$at)
 AND EXISTS(SELECT 1 FROM sync_installations_v2 WHERE user_id=$user AND installation_id=$id AND status='active' AND cut_off=0)`;
export const readable = `sync_heads_v2 h JOIN sync_access r ON h.user_id=r.owner_id AND h.budget_id=r.storage_id
 AND r.status='active' AND (r.role='owner' OR h.state='active')
 AND (r.key_epoch=0 OR CASE WHEN $capable=1 THEN r.sealed IS NOT NULL AND ${validSession} ELSE r.role='owner' END)`;
export function visibleHead() {
  return `CASE WHEN r.key_epoch=0 OR $capable=0 THEN ${headJson()} ELSE json_set(${headJson()},
    '$.budgetId',r.alias,'$.keyGeneration',r.generation,'$.device','',
    '$.updatedSequence','0','$.legacy',NULL,
    '$.access',json_object('grant',r.grant_id,'role',r.role,'writeRevision',r.write_revision,
    'epoch',r.key_epoch,'roster',r.roster,'rotating',r.rotating,'sealed',r.sealed,
    'ownerKey',r.owner_key,'ownerPublic',r.owner_public,'keyId',r.key_id)) END`;
}
export async function address(env: Env, m: Manifest, session?: string): Promise<Params> {
  const r = m.resource;
  if (!r) return {};
  const row = await statement(
    env.DB,
    `SELECT owner_id,storage_id FROM sync_access
    WHERE user_id=$user AND budget_uid=$uid AND grant_id=$grant`,
    { user: m.accountId, uid: r.uid, grant: r.grant },
  ).first<{ owner_id: string; storage_id: string }>();
  return {
    owner: row?.owner_id ?? "",
    address: row?.storage_id ?? "",
    uid: r.uid,
    grant: r.grant,
    roster: r.roster,
    write: r.writeRevision,
    keyEpoch: r.epoch,
    wraps: JSON.stringify(r.wraps ?? []),
    session: session ?? "",
    sharing: env.SYNC_SHARING_ENABLED === "1" ? 1 : 0,
    admissions: env.SYNC_ADMISSIONS_ENABLED === "1" ? 1 : 0,
  };
}
// Evaluate exactly the same work predicate at bootstrap and on the roster
// listing. Only owners with a readable copy can repair an absent guest wrap.
export const needsMaintenance = `CASE WHEN i.consent=1 THEN i.successor=r.grant_id
  ELSE r.role='owner' AND (i.rotating=1 OR EXISTS(
    SELECT 1 FROM sync_members m WHERE m.budget_uid=i.budget_uid AND
     (m.status='accepted' OR (m.status='active' AND NOT EXISTS(
        SELECT 1 FROM sync_envelopes e WHERE e.budget_uid=m.budget_uid AND e.grant_id=m.grant_id AND e.epoch=i.key_epoch))))) END`;
export const addressed = "user_id=$owner AND budget_id=$address";
export const published = `EXISTS(SELECT 1 FROM sync_heads_v2 JOIN sync_budget_identities USING(user_id,budget_id) WHERE budget_uid=$uid AND applied_by=$claim)`;
export const owned = "budget_uid=$uid AND claim=$claim";
const audience = `SELECT * FROM sync_access WHERE budget_uid=$uid AND status IN ('active','accepted')
 AND (status='active' OR NOT EXISTS(SELECT 1 FROM sync_budget_identities WHERE budget_uid=$uid AND rotating=1))
 AND (role<>'owner' OR NOT EXISTS(SELECT 1 FROM sync_budget_identities WHERE budget_uid=$uid AND consent=1))`;
export function authorize(m: Manifest) {
  const transition = !!m.resource?.wraps;
  const write = !transition && m.kind === "update";
  return ` WHEN NOT (${validSession}) THEN 'access_changed'
    WHEN NOT EXISTS(SELECT 1 FROM sync_access r WHERE r.user_id=$user AND r.budget_uid=$uid AND r.alias=$budget
      AND r.owner_id=$owner AND r.storage_id=$address AND r.grant_id=$grant AND r.write_revision=$write
      AND r.status='active' AND r.key_id IS NOT NULL AND (r.key_epoch=0 OR r.sealed IS NOT NULL) AND ${
        transition
          ? `EXISTS(SELECT 1 FROM sync_budget_identities i WHERE i.budget_uid=$uid AND
          ((i.consent=0 AND r.role='owner') OR (i.consent=1 AND i.successor=$grant AND $kind='update' AND ${entitlement}
            AND (SELECT COALESCE(SUM(size),0) FROM sync_heads_v2 WHERE user_id=$user)+$bytes<=$maxBytes
            AND (SELECT COUNT(*) FROM sync_heads_v2 WHERE user_id=$user AND state='active')<$maxBudgets)))`
          : write
            ? "r.role IN ('editor','owner')"
            : "r.role='owner'"
      }
      AND r.key_epoch=$keyEpoch AND r.roster=$roster
      AND NOT EXISTS(SELECT 1 FROM account_deletions WHERE user_id=r.owner_id)) THEN 'access_changed'
    WHEN NOT EXISTS(SELECT 1 FROM sync_heads_v2 WHERE ${addressed} AND incarnation=$incarnation AND version=$version
       AND state='${m.kind === "restore" || m.kind === "purge" ? "trashed" : "active"}' AND CAST(version AS INTEGER)<CAST($maxCounter AS INTEGER)
       AND json_extract(payload,'$.context.writer') IN ('effects-1','effects-base-1')) THEN 'conflict'
    ${m.kind === "restore" ? `WHEN NOT EXISTS(SELECT 1 FROM sync_heads_v2 WHERE ${addressed} AND retained_until>$at AND json_extract(payload,'$.sha256') IS $sourceSha) THEN 'source_missing'` : ""}
    ${
      transition
        ? `WHEN $keyEpoch=0 AND $sharing=0 THEN 'activation_disabled'
      WHEN EXISTS(SELECT 1 FROM sync_members WHERE budget_uid=$uid AND status='accepted') AND $admissions=0 AND NOT EXISTS(SELECT 1 FROM sync_budget_identities WHERE budget_uid=$uid AND rotating=1) THEN 'activation_disabled'
      WHEN (SELECT COUNT(*) FROM (${audience}))<>json_array_length($wraps) OR EXISTS(
        SELECT 1 FROM (${audience}) r WHERE NOT EXISTS(SELECT 1 FROM json_each($wraps) e
          WHERE json_extract(e.value,'$.grant')=r.grant_id AND json_extract(e.value,'$.keyId')=r.key_id)
          OR EXISTS(SELECT 1 FROM account_deletions WHERE user_id=r.user_id)) THEN 'invalid_envelopes'`
        : write
          ? `WHEN EXISTS(SELECT 1 FROM sync_budget_identities WHERE budget_uid=$uid AND rotating=1) THEN 'rotation_required'`
          : ""
    }
    ${
      m.payload
        ? `WHEN NOT ${entitlement.replaceAll("$user", "$owner")}
      ${transition ? "AND NOT EXISTS(SELECT 1 FROM sync_budget_identities WHERE budget_uid=$uid AND ((rotating=1 AND key_epoch>0) OR consent=1))" : ""} THEN 'subscription_required'
      WHEN ${transition ? "NOT EXISTS(SELECT 1 FROM sync_budget_identities WHERE budget_uid=$uid AND consent=1) AND " : ""}(SELECT COALESCE(SUM(size),0) FROM sync_heads_v2 WHERE user_id=$owner)
      - ${m.payload.context.writer === "effects-1" ? "0" : "(SELECT size FROM sync_heads_v2 WHERE user_id=$owner AND budget_id=$address)"}+$bytes>$maxBytes THEN 'quota'`
        : ""
    }`;
}

// Capture before revocation and after activation. Missing accounts abort via FK.
export function capture(db: D1Database, p: Params) {
  return statement(
    db,
    `INSERT INTO sync_delivery_targets SELECT $claim,r.user_id,r.alias FROM sync_readers r
    JOIN sync_budget_identities i USING(budget_uid) WHERE i.budget_uid=$uid AND i.claim=$claim AND r.status='active'
    ON CONFLICT(claim,user_id) DO UPDATE SET alias=excluded.alias`,
    p,
  );
}
export function fanout(db: D1Database, p: Params) {
  return [
    capture(db, p),
    statement(
      db,
      `UPDATE sync_accounts_v2 SET catalog_sequence=CAST(CAST(catalog_sequence AS INTEGER)+1 AS TEXT),updated_at=$at
      WHERE user_id IN (SELECT user_id FROM sync_delivery_targets WHERE claim=$claim)`,
      p,
    ),
    statement(
      db,
      `INSERT INTO sync_events_v2(user_id,sequence,epoch,event,created_at)
      SELECT t.user_id,a.catalog_sequence,a.catalog_epoch,json_object('type','access','budgetId',t.alias),$at
      FROM sync_delivery_targets t JOIN sync_accounts_v2 a USING(user_id) WHERE t.claim=$claim
      RETURNING user_id AS live_recipient,epoch AS live_epoch,sequence AS live_sequence`,
      p,
    ),
    statement(db, "DELETE FROM sync_delivery_targets WHERE claim=$claim", p),
    statement(db, "UPDATE sync_budget_identities SET claim=NULL WHERE budget_uid=$uid AND claim=$claim", p),
  ];
}
export function release(db: D1Database, p: Params) {
  return [
    statement(
      db,
      `DELETE FROM sync_members WHERE budget_uid=$uid AND EXISTS(SELECT 1 FROM sync_budget_identities WHERE ${owned})`,
      p,
    ),
    statement(
      db,
      `DELETE FROM sync_envelopes WHERE budget_uid=$uid AND EXISTS(SELECT 1 FROM sync_budget_identities WHERE ${owned})`,
      p,
    ),
    statement(
      db,
      `UPDATE sync_budget_identities SET key_epoch=0,rotating=0,roster=roster+1,successor=NULL,consent=0 WHERE ${owned}`,
      p,
    ),
  ];
}
export function rekey(db: D1Database, p: Params) {
  const applied = `EXISTS(SELECT 1 FROM sync_budget_identities WHERE ${owned})`;
  const transfer = `EXISTS(SELECT 1 FROM sync_budget_identities WHERE ${owned} AND consent=1 AND successor=$grant)`;
  return [
    statement(db, `DELETE FROM sync_envelopes WHERE budget_uid=$uid AND ${applied}`, p),
    statement(
      db,
      `INSERT INTO sync_envelopes SELECT $uid,json_extract(value,'$.grant'),$keyEpoch+1,
      json_extract(value,'$.keyId'),json_extract(value,'$.sealed') FROM json_each($wraps) WHERE ${applied}`,
      p,
    ),
    statement(
      db,
      `UPDATE sync_members SET status='active' WHERE budget_uid=$uid AND status='accepted' AND ${applied}
      AND grant_id IN (SELECT grant_id FROM sync_envelopes WHERE budget_uid=$uid)`,
      p,
    ),
    // Promotion closes the old catalog prefix and strips historical replies.
    statement(
      db,
      `UPDATE sync_accounts_v2 SET min_cursor=catalog_sequence WHERE user_id=$owner AND $keyEpoch=0 AND ${applied}`,
      p,
    ),
    // Prior personal receipts stay with the original installation. December
    // readers still require budget.version to settle a lost acknowledgment.
    // Shared receipts omit the head from creation, even after a rotation.
    // The successor supplied a fresh checkpoint and authenticated envelopes.
    // The old chain has already been compacted by this transaction.
    statement(db, `DELETE FROM sync_conversion_backups WHERE ${addressed} AND ${transfer}`, p),
    statement(db, `DELETE FROM sync_members WHERE budget_uid=$uid AND grant_id=$grant AND ${transfer}`, p),
    statement(
      db,
      `UPDATE sync_objects_v2 SET user_id=$user WHERE object_key IN
      (SELECT object_key FROM sync_heads_v2 WHERE ${addressed}) AND ${transfer}`,
      p,
    ),
    statement(
      db,
      `UPDATE sync_heads_v2 SET user_id=$user,budget_id=$budget,key_generation=$generation,legacy=NULL
      WHERE ${addressed} AND ${transfer}`,
      p,
    ),
    statement(
      db,
      `UPDATE sync_budget_identities SET user_id=$user,budget_id=$budget,owner_grant=$grant,successor=NULL,consent=0
      WHERE ${owned} AND consent=1`,
      p,
    ),
    statement(
      db,
      `UPDATE sync_budget_identities SET key_epoch=key_epoch+1,roster=roster+1,rotating=0 WHERE ${owned}`,
      p,
    ),
  ];
}

export type Caller = { user: string; session: string; id: string; generation: string; epoch: string };
export const unlocked = `${validSession} AND EXISTS(SELECT 1 FROM sync_accounts_v2 WHERE user_id=$user AND key_generation=$generation AND catalog_epoch=$epoch AND protocol=2)
 AND NOT EXISTS(SELECT 1 FROM account_deletions WHERE user_id=$user)`;

// These are authenticated internal commands. No invitation secrets, key
// bundles or account IDs are copied into catalog events or socket hints.
export async function membership(env: Env, caller: Caller, b: Record<string, unknown>) {
  const { uid, action, grant, role, target, roster } = b;
  if (!validId(uid) || !validId(action) || !Number.isSafeInteger(roster) || !validId(grant))
    throw new ApiError(400, "invalid_scope", "Invalid membership request.");
  const db = env.DB;
  const p = {
    ...caller,
    at: now(),
    uid,
    grant,
    roster: Number(roster),
    claim: randomId("change"),
    target: validId(target) ? target : "",
    role: role === "viewer" ? "viewer" : role === "editor" ? "editor" : "",
    fresh: randomId("member"),
    expiry: new Date(Date.now() + 7 * 86400000).toISOString(),
  };
  const guard = `EXISTS(SELECT 1 FROM sync_budget_identities WHERE ${owned})`;
  const member = (condition: string) =>
    `EXISTS(SELECT 1 FROM sync_members m WHERE m.budget_uid=$uid AND m.grant_id=$grant AND ${condition})`;
  const owner = "i.user_id=$user";
  const active =
    "EXISTS(SELECT 1 FROM sync_heads_v2 h WHERE h.user_id=i.user_id AND h.budget_id=i.budget_id AND h.state='active')";
  let rule: string,
    change: string,
    update = "successor=NULL,consent=0";
  switch (action) {
    case "promote":
      if (env.SYNC_SHARING_ENABLED !== "1")
        throw new ApiError(409, "activation_disabled", "Promotion paused.");
      rule = `${owner} AND i.owner_grant=$grant AND i.key_epoch=0 AND ${active} AND ${entitlement}`;
      change = "SELECT 1";
      update = "rotating=1";
      break;
    case "invite":
      if (env.SYNC_ADMISSIONS_ENABLED !== "1")
        throw new ApiError(409, "activation_disabled", "Admissions paused.");
      rule = `${owner} AND i.owner_grant=$grant AND i.key_epoch>0 AND i.rotating=0 AND ${active} AND ${entitlement}
        AND $role<>'' AND $target<>$user AND EXISTS(SELECT 1 FROM sync_sharing_keys WHERE user_id=$target)
        AND NOT EXISTS(SELECT 1 FROM account_deletions WHERE user_id=$target)
        AND NOT EXISTS(SELECT 1 FROM sync_members WHERE budget_uid=$uid AND user_id=$target AND (status<>'invited' OR expires_at>$at))
        AND (SELECT COUNT(*) FROM sync_members WHERE budget_uid=$uid AND (status<>'invited' OR expires_at>$at))<7`;
      change = `INSERT INTO sync_members(budget_uid,user_id,grant_id,role,status,expires_at)
        SELECT $uid,$target,$fresh,$role,'invited',$expiry WHERE ${guard}`;
      break;
    case "accept":
      rule = `${active} AND i.rotating=0 AND ${member("m.user_id=$user AND status='invited' AND expires_at>$at")}`;
      change = `UPDATE sync_members SET status='accepted' WHERE grant_id=$grant AND ${guard}`;
      break;
    case "role":
      rule = `${owner} AND ${active} AND $role<>'' AND ${member("m.status='active' AND m.role<>$role")}`;
      change = `UPDATE sync_members SET role=$role,write_revision=write_revision+1 WHERE grant_id=$grant AND ${guard}`;
      break;
    case "offer":
      rule = `${owner} AND ${active} AND i.rotating=0 AND ${member("m.status='active'")}`;
      update = "successor=$grant,consent=0";
      change = "SELECT 1";
      break;
    case "consent":
      rule = `i.successor=$grant AND ${active} AND ${entitlement} AND ${member("m.user_id=$user AND m.status='active'")}`;
      update = "consent=1";
      change = "SELECT 1";
      break;
    case "leave":
    case "remove":
      rule = action === "leave" ? member("m.user_id=$user") : `${owner} AND ${member("1")}`;
      update += `,rotating=MAX(rotating,${member("m.status='active'")})`;
      change = `DELETE FROM sync_members WHERE grant_id=$grant AND ${guard}`;
      break;
    default:
      throw new ApiError(400, "invalid_action", "Unknown membership operation.");
  }
  const results = await db.batch([
    statement(
      db,
      `UPDATE sync_budget_identities AS i SET claim=$claim,roster=roster+1,${update}
      WHERE budget_uid=$uid AND roster=$roster AND ${unlocked} AND ${rule} RETURNING budget_uid`,
      p,
    ),
    capture(db, p),
    ...(action === "invite" ? [
      statement(db, `DELETE FROM sync_members WHERE budget_uid=$uid AND status='invited' AND expires_at<=$at AND ${guard}`, p),
    ] : []),
    statement(db, change, p),
    ...(action === "remove" || action === "leave"
      ? [
          statement(
            db,
            `DELETE FROM sync_envelopes WHERE grant_id=$grant AND budget_uid=$uid AND ${guard}`,
            p,
          ),
        ]
      : []),
    ...fanout(db, p),
  ]);
  if (!results[0].results.length) throw new ApiError(409, "access_changed", "Refresh membership.");
  await dispatch(env, results, caller.user);
  return { roster: p.roster + 1, grant: action === "invite" ? p.fresh : grant };
}

// Reset and deletion withdraw all memberships under the same transaction as
// credential destruction. Batch a recipient's affected resources into one
// refresh event. No account identifier or list of resources enters the wire.
// Exact set shown to the signed-in owner, including every membership revision.
// A stale confirmation cannot close a newly shared or transferred budget.
export const ownedShares = `(SELECT json_group_array(json_array(budget_uid,roster,key_epoch))
  FROM (SELECT budget_uid,roster,key_epoch FROM sync_budget_identities
    WHERE user_id=$user AND key_epoch>0 ORDER BY budget_uid))`;
export async function closure(db:D1Database,user:string) {
  const value = await statement(db,`SELECT ${ownedShares} AS owned`,{user}).first<string>("owned");
  return value && value !== "[]" ? value : undefined;
}

export function leaveAll(db: D1Database, p: Params, allowed: string) {
  const exists = `EXISTS(SELECT 1 FROM sync_members m WHERE m.budget_uid=i.budget_uid AND m.user_id=$user`;
  return [
    statement(
      db,
      `UPDATE sync_budget_identities AS i SET claim=$claim,roster=roster+1,successor=NULL,consent=0,
      rotating=MAX(rotating,${exists} AND m.status='active')) WHERE (${exists}) OR (i.user_id=$user AND i.key_epoch>0)) AND ${allowed}`,
      p,
    ),
    statement(
      db,
      `DELETE FROM sync_envelopes WHERE grant_id IN (SELECT grant_id FROM sync_members JOIN sync_budget_identities USING(budget_uid)
      WHERE sync_members.user_id=$user AND claim=$claim)`,
      p,
    ),
    statement(
      db,
      `DELETE FROM sync_members WHERE user_id=$user AND budget_uid IN (SELECT budget_uid FROM sync_budget_identities WHERE claim=$claim)`,
      p,
    ),
    statement(
      db,
      `INSERT INTO sync_delivery_targets SELECT DISTINCT $claim,r.user_id,'' FROM sync_readers r
      JOIN sync_budget_identities i USING(budget_uid) WHERE i.claim=$claim AND r.status='active' AND r.user_id<>$user`,
      p,
    ),
    statement(
      db,
      `UPDATE sync_accounts_v2 SET catalog_sequence=CAST(CAST(catalog_sequence AS INTEGER)+1 AS TEXT),updated_at=$at
      WHERE user_id IN (SELECT user_id FROM sync_delivery_targets WHERE claim=$claim)`,
      p,
    ),
    statement(
      db,
      `INSERT INTO sync_events_v2(user_id,sequence,epoch,event,created_at)
      SELECT user_id,catalog_sequence,catalog_epoch,json_object('type','refresh'),$at FROM sync_accounts_v2
      WHERE user_id IN (SELECT user_id FROM sync_delivery_targets WHERE claim=$claim)
      RETURNING user_id AS live_recipient,epoch AS live_epoch,sequence AS live_sequence`,
      p,
    ),
    statement(db, "DELETE FROM sync_delivery_targets WHERE claim=$claim", p),
    // Only inside the same reset/delete transaction as the guarded head deletion.
    statement(db, "UPDATE sync_budget_identities SET key_epoch=0 WHERE claim=$claim AND user_id=$user",p),
    statement(db, "UPDATE sync_budget_identities SET claim=NULL WHERE claim=$claim", p),
  ];
}
