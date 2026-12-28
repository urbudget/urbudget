import { statement, headJson, entitlement } from "./repository";
import type { Manifest } from "./protocol";
import type { Env } from "../env";
import { now, randomId, ApiError, normalizeEmail } from "../util";
import { type Defer, dispatch } from "./live";
import { validId } from "./protocol";
import { observe } from "./monitor";
import { sharingReady, sponsoring } from "./rollout";
export { sponsoring } from "./rollout";

// First admission is distinct from subsequent key maintenance. Suppress
// only the waiting guest's first envelope, never rotation for existing members.
export const canDeliver = (owner: string, guest: string) =>
  `($admissions=1 AND ${sharingReady(owner)} AND ${sharingReady(guest,true)})`;

export async function invited(db: D1Database, email: string) {
  return !!(await statement(db, `SELECT 1 FROM sync_invitations
    WHERE recipient=$email AND expires_at>$at LIMIT 1`, { email, at: now() }).first());
}

// Exact set shown to the signed-in owner, including every membership revision.
// A stale confirmation cannot close a newly shared or transferred budget.
export const ownedShares = `(SELECT json_group_array(json_array(budget_uid,roster,key_epoch))
  FROM (SELECT budget_uid,roster,key_epoch FROM sync_budget_identities
    WHERE user_id=$user AND key_epoch>0 ORDER BY budget_uid))`;
export async function closure(db:D1Database,user:string) {
  const value = await statement(db,`SELECT ${ownedShares} AS owned`,{user}).first<string>("owned");
  return value && value !== "[]" ? value : undefined;
}

type Params = Record<string, string | number | null>;

const installed = (rule = "") => `EXISTS(SELECT 1 FROM sessions WHERE id=$session AND user_id=$user AND expires_at>$at)
 AND EXISTS(SELECT 1 FROM sync_installations_v2 WHERE user_id=$user AND installation_id=$id AND status='active'${rule})`;
// Whether the device is signed in, and whether it may also be handed what only the account's
// present key opens. A reset on another device cuts it off from the second alone: it still asks
// what became of its budgets, which is how it learns of the reset.
export const signedIn = installed();
export const validSession = installed(" AND cut_off=0");
// What a client may be told of. One that knows shared budgets ($capable) needs its envelope. One
// from before them sees a budget it shares as an ordinary one, whose content it is refused
// (`needsUpdate`), and nothing of the budgets others share with it.
export const readable = `sync_heads_v2 h JOIN sync_access r ON h.user_id=r.owner_id AND h.budget_id=r.storage_id
 AND r.status='active' AND (r.role='owner' OR h.state='active')
 AND (r.key_epoch=0 OR CASE WHEN $capable=1 THEN r.sealed IS NOT NULL AND ${validSession} ELSE r.role='owner' END)`;
// Keep every head in the owner's catalog, so an old device can neither
// mistake a changed budget for a deletion nor upload an obsolete replacement.
// Only reads of the incompatible budget need an update.
export const needsUpdate = `$capable=0 AND (r.key_epoch>0 OR
  coalesce(json_extract(h.payload,'$.context.writer'),'') IN ('effects-base-1','effects-1'))`;
const introductions = `(SELECT json_group_array(json_object('epoch',epoch,'ownerKey',owner_key,'sealed',sealed)) FROM
 (SELECT * FROM sync_introductions n WHERE n.budget_uid=r.budget_uid AND n.grant_id=r.grant_id ORDER BY n.epoch))`;
export const personalStamp = (user = "r.user_id", uid = "r.budget_uid") =>
  `MAX((SELECT COALESCE(MAX(version),0) FROM sync_personal WHERE user_id=${user} AND budget_uid=${uid}),
       COALESCE((SELECT version FROM sync_personal_floor WHERE user_id=${user} AND budget_uid=${uid}),0))`;
export function visibleHead() {
  return `CASE WHEN r.key_epoch=0 OR $capable=0 THEN ${headJson()} ELSE json_set(${headJson()},
    '$.budgetId',r.alias,'$.keyGeneration',r.generation,'$.device','',
    '$.updatedSequence','0','$.legacy',NULL,
    '$.access',json_object('grant',r.grant_id,'role',r.role,'writeRevision',r.write_revision,
    'epoch',r.key_epoch,'roster',r.roster,'rotating',r.rotating,'sealed',r.sealed,
    'ownerKey',r.owner_key,'keyId',r.key_id,'personal',${personalStamp()},'introductions',json(${introductions}))) END`;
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
    successor: r.successor ?? null,
    session: session ?? "",
    sharing: sponsoring(env, m.accountId) ? 1 : 0,
    sharedWritesPaused: env.SYNC_SHARED_WRITES_PAUSED === "1" ? 1 : 0,
    admissions: env.SYNC_ADMISSIONS_ENABLED === "1" ? 1 : 0,
  };
}
// Work only one of the owner's devices can do: a key change after someone left, a hand-over the
// other side agreed to, or a member who has no key yet. A hint: the device checks its own record.
// A pilot may shrink between the promotion request and its first checkpoint. Leave the
// private head usable and retry only after the owner is included again. Never suppress a
// rotation at a nonzero epoch.
export const needsMaintenance = `(r.role='owner' AND (i.key_epoch>0 OR $promoting=1)
  AND (i.rotating=1 OR i.consent=1 OR EXISTS(
    SELECT 1 FROM sync_members m WHERE m.budget_uid=i.budget_uid AND NOT EXISTS(
      SELECT 1 FROM sync_envelopes e WHERE e.budget_uid=m.budget_uid AND e.grant_id=m.grant_id AND e.epoch=i.key_epoch))))`;
export const addressed = "user_id=$owner AND budget_id=$address";
export const published = `EXISTS(SELECT 1 FROM sync_heads_v2 JOIN sync_budget_identities USING(user_id,budget_id) WHERE budget_uid=$uid AND applied_by=$claim)`;
export const owned = "budget_uid=$uid AND claim=$claim";
const heir = "(SELECT user_id FROM sync_members WHERE budget_uid=$uid AND grant_id=$successor)";
export function authorize(m: Manifest) {
  const transition = !!m.resource?.wraps;
  const handover = !!m.resource?.successor;
  const write = !transition && m.kind === "update";
  // Whoever pays for the budget once this lands.
  const sponsor = handover ? heir : "$owner";
  return ` WHEN NOT (${validSession}) THEN 'access_changed'
    WHEN NOT EXISTS(SELECT 1 FROM sync_access r WHERE r.user_id=$user AND r.budget_uid=$uid AND r.alias=$budget
      AND r.owner_id=$owner AND r.storage_id=$address AND r.grant_id=$grant AND r.write_revision=$write
      AND r.status='active' ${m.payload ? "AND r.key_id IS NOT NULL AND (r.key_epoch=0 OR r.sealed IS NOT NULL)" : ""}
      AND ${write ? "r.role IN ('editor','owner')" : "r.role='owner'"}
      AND r.key_epoch=$keyEpoch AND r.roster=$roster
      AND NOT EXISTS(SELECT 1 FROM account_deletions WHERE user_id=r.owner_id)) THEN 'access_changed'
    ${transition ? `WHEN NOT EXISTS(SELECT 1 FROM sync_budget_identities WHERE budget_uid=$uid AND $successor IS CASE WHEN consent=1 THEN successor END) THEN 'access_changed'` : ""}
    WHEN NOT EXISTS(SELECT 1 FROM sync_heads_v2 WHERE ${addressed} AND incarnation=$incarnation AND version=$version
       AND state='${m.kind === "restore" || m.kind === "purge" ? "trashed" : "active"}' AND CAST(version AS INTEGER)<CAST($maxCounter AS INTEGER)
       AND json_extract(payload,'$.context.writer') IN ('effects-1','effects-base-1')) THEN 'conflict'
    ${m.kind === "restore" ? `WHEN NOT EXISTS(SELECT 1 FROM sync_heads_v2 WHERE ${addressed} AND retained_until>$at AND json_extract(payload,'$.sha256') IS $sourceSha) THEN 'source_missing'` : ""}
    ${
      transition
        ? `WHEN $keyEpoch=0 AND ($sharing=0 OR $admissions=0 OR NOT ${sharingReady("$owner",false,"$id")}) THEN 'activation_disabled'
      WHEN EXISTS(SELECT 1 FROM sync_members m JOIN json_each($wraps) e ON json_extract(e.value,'$.grant')=m.grant_id
        WHERE m.budget_uid=$uid AND m.status='accepted' AND NOT ${canDeliver("$owner","m.user_id")}) THEN 'activation_disabled'
      WHEN EXISTS(SELECT 1 FROM json_each($wraps) e WHERE NOT EXISTS(SELECT 1 FROM sync_access r WHERE r.budget_uid=$uid
          AND r.grant_id=json_extract(e.value,'$.grant') AND r.key_id=json_extract(e.value,'$.keyId')
          ${handover ? "AND r.role<>'owner'" : ""} AND NOT EXISTS(SELECT 1 FROM account_deletions WHERE user_id=r.user_id)))
        OR NOT EXISTS(SELECT 1 FROM json_each($wraps) e WHERE json_extract(e.value,'$.grant')=${handover ? "$successor" : "$grant"})
        THEN 'invalid_envelopes'`
        : write
          ? `WHEN EXISTS(SELECT 1 FROM sync_budget_identities WHERE budget_uid=$uid AND rotating=1) THEN 'rotation_required'
            WHEN $sharedWritesPaused=1 THEN 'shared_writes_paused'`
          : ""
    }
    ${
      m.payload
        ? `WHEN NOT ${entitlement.replaceAll("$user", sponsor)}
      ${transition && !handover ? "AND NOT EXISTS(SELECT 1 FROM sync_budget_identities WHERE budget_uid=$uid AND rotating=1 AND key_epoch>0)" : ""} THEN 'subscription_required'
      WHEN (SELECT COALESCE(SUM(size),0) FROM sync_heads_v2 WHERE user_id=${sponsor})
      - ${m.payload.context.writer === "effects-1" || handover ? "0" : "(SELECT size FROM sync_heads_v2 WHERE user_id=$owner AND budget_id=$address)"}+$bytes>$maxBytes THEN 'quota'
      ${handover ? `WHEN (SELECT COUNT(*) FROM sync_heads_v2 WHERE user_id=${heir} AND state='active')>=$maxBudgets THEN 'too_many_budgets'` : ""}`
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
/** One event for every captured recipient. It names the recipient's own alias and nothing else; a
 * recipient captured without one is told to look at everything again. */
export function announce(db: D1Database, p: Params) {
  return [
    statement(
      db,
      `UPDATE sync_accounts_v2 SET catalog_sequence=CAST(CAST(catalog_sequence AS INTEGER)+1 AS TEXT),updated_at=$at
      WHERE user_id IN (SELECT user_id FROM sync_delivery_targets WHERE claim=$claim)`,
      p,
    ),
    statement(
      db,
      `INSERT INTO sync_events_v2(user_id,sequence,epoch,event,created_at)
      SELECT t.user_id,a.catalog_sequence,a.catalog_epoch,CASE WHEN t.alias='' THEN json_object('type','refresh')
        ELSE json_object('type','access','budgetId',t.alias) END,$at
      FROM sync_delivery_targets t JOIN sync_accounts_v2 a USING(user_id) WHERE t.claim=$claim
      RETURNING user_id AS live_recipient,epoch AS live_epoch,sequence AS live_sequence`,
      p,
    ),
    statement(db, "DELETE FROM sync_delivery_targets WHERE claim=$claim", p),
  ];
}
export function fanout(db: D1Database, p: Params) {
  return [
    capture(db, p),
    ...announce(db, p),
    statement(db, "UPDATE sync_budget_identities SET claim=NULL WHERE budget_uid=$uid AND claim=$claim", p),
  ];
}

/** The one way a budget stops being shared: everyone else's access, keys and invitations go, and
 * every account's own record of it. Needs no key. The caller has claimed the budgets it means,
 * and captured who hears of it. */
export function endSharing(db: D1Database, p: Params) {
  const mine = "budget_uid IN (SELECT budget_uid FROM sync_budget_identities WHERE claim=$claim AND user_id=$user)";
  return [
    ...["sync_members", "sync_invitations", "sync_envelopes", "sync_introductions", "sync_personal"].map((table) =>
      statement(db, `DELETE FROM ${table} WHERE ${mine}`, p),
    ),
    statement(
      db,
      `UPDATE sync_budget_identities SET key_epoch=0,rotating=0,roster=roster+1,successor=NULL,consent=0
      WHERE claim=$claim AND user_id=$user`,
      p,
    ),
  ];
}
/** One member's access, key and own record. */
function dismiss(db: D1Database, p: Params, who: string, where: string) {
  const grants = `(SELECT grant_id FROM sync_members WHERE ${who} AND ${where})`;
  return [
    statement(
      db,
      `DELETE FROM sync_personal WHERE (user_id,budget_uid) IN (SELECT user_id,budget_uid FROM sync_members WHERE ${who} AND ${where})`,
      p,
    ),
    statement(db, `DELETE FROM sync_envelopes WHERE grant_id IN ${grants}`, p),
    statement(db, `DELETE FROM sync_introductions WHERE grant_id IN ${grants}`, p),
    statement(db, `DELETE FROM sync_members WHERE ${who} AND ${where}`, p),
  ];
}
/** An account leaves everything it shares, under the transaction that destroys its credentials: a
 * reset or a deletion. What it owns ends; what it was a member of is told to change its key. */
export function depart(db: D1Database, p: Params, allowed: string) {
  const claimed = "budget_uid IN (SELECT budget_uid FROM sync_budget_identities WHERE claim=$claim)";
  const member = `EXISTS(SELECT 1 FROM sync_members m WHERE m.budget_uid=i.budget_uid AND m.user_id=$user`;
  return [
    statement(
      db,
      `UPDATE sync_budget_identities AS i SET claim=$claim,roster=roster+1,successor=NULL,consent=0,
      rotating=MAX(rotating,${member} AND m.status='active'))
      WHERE (${member}) OR (i.user_id=$user AND i.key_epoch>0)) AND ${allowed}`,
      p,
    ),
    statement(
      db,
      `INSERT INTO sync_delivery_targets SELECT DISTINCT $claim,r.user_id,'' FROM sync_readers r
      JOIN sync_budget_identities i USING(budget_uid) WHERE i.claim=$claim AND r.status='active' AND r.user_id<>$user`,
      p,
    ),
    // A recreated account must never inherit a claim or a targeted invitation.
    statement(db, `DELETE FROM sync_invitations
      WHERE (claimed_by=$user OR recipient=(SELECT email FROM users WHERE id=$user)) AND ${allowed}`, p),
    ...dismiss(db, p, "user_id=$user", claimed),
    ...endSharing(db, p),
    ...announce(db, p),
    statement(db, "UPDATE sync_budget_identities SET claim=NULL WHERE claim=$claim", p),
  ];
}

/** Installs a new key: its envelopes, the members who now have one, and on a hand-over the new owner. */
export function rekey(db: D1Database, p: Params) {
  const applied = `EXISTS(SELECT 1 FROM sync_budget_identities WHERE ${owned})`;
  const steps = [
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
      AND grant_id IN (SELECT grant_id FROM sync_envelopes WHERE budget_uid=$uid)
      ${p.monitor ? "RETURNING user_id AS first_guest" : ""}`,
      p,
    ),
  ];
  if (p.successor !== null)
    steps.push(
      statement(
        db,
        `INSERT INTO sync_introductions SELECT $uid,json_extract(value,'$.grant'),$keyEpoch+1,
        (SELECT key_id FROM sync_sharing_keys WHERE user_id=$user),json_extract(value,'$.sealed') FROM json_each($wraps) WHERE ${applied}`,
        p,
      ),
      // The checkpoint is fresh, so nothing before it has to move with the budget.
      statement(db, `DELETE FROM sync_conversion_backups WHERE ${addressed} AND ${applied}`, p),
      statement(
        db,
        `UPDATE sync_objects_v2 SET user_id=${heir} WHERE object_key IN
        (SELECT object_key FROM sync_heads_v2 WHERE ${addressed}) AND ${applied}`,
        p,
      ),
      statement(
        db,
        `UPDATE sync_heads_v2 SET key_generation=(SELECT key_generation FROM sync_accounts_v2 WHERE user_id=${heir}),
        legacy=NULL,user_id=${heir},budget_id='grant_'||$successor WHERE ${addressed} AND ${applied}`,
        p,
      ),
      statement(db, `DELETE FROM sync_personal WHERE budget_uid=$uid AND user_id=$owner AND ${applied}`, p),
      // An invitation names the owner who made it.
      statement(db, `DELETE FROM sync_invitations WHERE budget_uid=$uid AND ${applied}`, p),
      // The new owner stops being a member before the budget is theirs: nobody is ever both.
      statement(db, `UPDATE sync_budget_identities SET successor=${heir} WHERE ${owned}`, p),
      statement(db, `DELETE FROM sync_members WHERE budget_uid=$uid AND grant_id=$successor AND ${applied}`, p),
      statement(
        db,
        `UPDATE sync_budget_identities SET user_id=successor,budget_id='grant_'||$successor,owner_grant=$successor,
        successor=NULL,consent=0 WHERE ${owned}`,
        p,
      ),
    );
  steps.push(
    statement(
      db,
      // Whoever handed the budget over made this key and is out: the new owner makes the next.
      `UPDATE sync_budget_identities SET key_epoch=key_epoch+1,roster=roster+1,rotating=${p.successor === null ? 0 : 1} WHERE ${owned}`,
      p,
    ),
  );
  return steps;
}

export type Caller = { user: string; session: string; id: string; generation: string; epoch: string };
export const unlocked = `${validSession} AND EXISTS(SELECT 1 FROM sync_accounts_v2 WHERE user_id=$user AND key_generation=$generation AND catalog_epoch=$epoch AND protocol=2)
 AND NOT EXISTS(SELECT 1 FROM account_deletions WHERE user_id=$user)`;

/** Whether an account may sync: with its own plan, or because someone shares a budget with it. */
export const guestAccess = `(EXISTS(SELECT 1 FROM sync_members WHERE user_id=$user)
  OR EXISTS(SELECT 1 FROM sync_invitations WHERE claimed_by=$user AND expires_at>$at))`;
export async function shareable(db: D1Database, user: string) {
  return !!(await statement(db, `SELECT 1 WHERE ${guestAccess}`, { user, at: now() }).first());
}
/** Ties an invitation to the account it was given to. It may have no plan and no key yet. */
export async function claim(env: Env, user: string, grant: unknown) {
  if (!validId(grant)) throw new ApiError(400, "invalid_scope", "Invalid invitation.");
  if (env.SYNC_ADMISSIONS_ENABLED !== "1") throw new ApiError(409, "activation_disabled", "Admissions paused.");
  const row = await statement(
    env.DB,
    `UPDATE sync_invitations SET claimed_by=$user WHERE grant_id=$grant AND expires_at>$at AND (claimed_by IS NULL OR claimed_by=$user)
    AND recipient=(SELECT email FROM users WHERE id=$user)
    AND NOT EXISTS(SELECT 1 FROM sync_readers r WHERE r.budget_uid=sync_invitations.budget_uid AND r.user_id=$user)
    AND NOT EXISTS(SELECT 1 FROM account_deletions WHERE user_id=$user) RETURNING budget_uid AS uid,role,
    (SELECT roster FROM sync_budget_identities i WHERE i.budget_uid=sync_invitations.budget_uid) AS roster`,
    { user, grant, at: now() },
  ).first<{ uid: string; role: string; roster: number }>();
  if (!row) throw new ApiError(404, "invitation_unavailable", "This invitation was used, withdrawn or has expired.");
  return row;
}

// Declining should never require a plan, a sync key or even claiming the invitation.
export async function decline(env: Env, user: string, grant: unknown) {
  if (!validId(grant)) throw new ApiError(400, "invalid_scope", "Invalid invitation.");
  const row = await statement(env.DB, `DELETE FROM sync_invitations WHERE grant_id=$grant
    AND recipient=(SELECT email FROM users WHERE id=$user) AND (claimed_by IS NULL OR claimed_by=$user)
    RETURNING grant_id`, {user, grant}).first();
  if (!row) throw new ApiError(404, "invitation_unavailable", "Invitation unavailable.");
  return {declined:true};
}

// These are authenticated internal commands. No invitation secrets, key
// bundles or account IDs are copied into catalog events or socket hints.
export async function membership(env: Env, caller: Caller, b: Record<string, unknown>, defer?: Defer) {
  const { uid, action, grant, role, roster, proof } = b;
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
    role: role === "viewer" ? "viewer" : role === "editor" ? "editor" : "",
    answered: typeof b.answeredAt === "string" && b.answeredAt.length <= 40 &&
      Math.abs(Date.parse(b.answeredAt) - Date.now()) <= 300000 ? b.answeredAt : "",
    dated: typeof b.datedProof === "string" && /^[A-Za-z0-9_-]{43}$/.test(b.datedProof) ? b.datedProof : "",
    proof: typeof proof === "string" && /^[A-Za-z0-9_-]{43}$/.test(proof) ? proof : "",
    email: action === "invite" ? normalizeEmail(b.email) : "",
    expiry: new Date(Date.now() + 7 * 86400000).toISOString(),
  };
  const guard = `EXISTS(SELECT 1 FROM sync_budget_identities WHERE ${owned})`;
  const member = (condition: string) =>
    `EXISTS(SELECT 1 FROM sync_members m WHERE m.budget_uid=$uid AND m.grant_id=$grant AND ${condition})`;
  const invited = "SELECT 1 FROM sync_invitations v WHERE v.budget_uid=$uid AND v.grant_id=$grant";
  const owner = "i.user_id=$user";
  const active =
    "EXISTS(SELECT 1 FROM sync_heads_v2 h WHERE h.user_id=i.user_id AND h.budget_id=i.budget_id AND h.state='active')";
  let rule: string,
    changes: D1PreparedStatement[] = [],
    update = "successor=NULL,consent=0";
  switch (action) {
    case "promote":
      if (!sponsoring(env, caller.user) || env.SYNC_ADMISSIONS_ENABLED !== "1") throw new ApiError(409, "activation_disabled", "Promotion paused.");
      rule = `${owner} AND ${sharingReady("$user",false,"$id")} AND i.owner_grant=$grant AND i.key_epoch=0 AND i.rotating=0 AND ${active} AND ${entitlement}
        AND EXISTS(SELECT 1 FROM sync_heads_v2 h WHERE h.user_id=i.user_id AND h.budget_id=i.budget_id
          AND json_extract(h.payload,'$.context.writer') IN ('effects-1','effects-base-1'))`;
      update = "rotating=1";
      break;
    // The owner's device names the grant, having already written it and its secret in its record.
    case "invite":
      if (!sponsoring(env, caller.user) || env.SYNC_ADMISSIONS_ENABLED !== "1") throw new ApiError(409, "activation_disabled", "Admissions paused.");
      if (env.reviewRecipient && env.reviewRecipient !== p.email)
        throw new ApiError(403, "review_recipient", "Use the paired review account for this invitation.");
      rule = `${owner} AND ${sharingReady("$user",false,"$id")} AND i.key_epoch>0 AND i.successor IS NULL
        AND NOT EXISTS(SELECT 1 FROM sync_readers r JOIN users u ON u.id=r.user_id WHERE r.budget_uid=$uid AND u.email=$email)
        AND NOT EXISTS(SELECT 1 FROM sync_invitations WHERE budget_uid=$uid AND recipient=$email AND expires_at>$at) AND ${active} AND ${entitlement} AND $role<>''
        AND NOT EXISTS(SELECT 1 FROM sync_readers WHERE grant_id=$grant) AND NOT EXISTS(SELECT 1 FROM sync_invitations WHERE grant_id=$grant)
        AND (SELECT COUNT(*) FROM sync_members WHERE budget_uid=$uid)
          +(SELECT COUNT(*) FROM sync_invitations WHERE budget_uid=$uid AND expires_at>$at)<7`;
      update = "successor=successor";
      changes = [
        statement(db, `DELETE FROM sync_invitations WHERE budget_uid=$uid AND expires_at<=$at AND ${guard}`, p),
        statement(
          db,
          `INSERT INTO sync_invitations(grant_id,budget_uid,role,expires_at,recipient) SELECT $grant,$uid,$role,$expiry,$email WHERE ${guard}`,
          p,
        ),
      ];
      break;
    case "accept":
      if (env.SYNC_ADMISSIONS_ENABLED !== "1") throw new ApiError(409, "activation_disabled", "Admissions paused.");
      rule = `${active} AND ${sharingReady("i.user_id")} AND ${sharingReady("$user",true,"$id")} AND i.successor IS NULL AND ${entitlement.replaceAll("$user", "i.user_id")}
        AND EXISTS(SELECT 1 FROM users WHERE id=$user AND email=(SELECT recipient FROM sync_invitations WHERE grant_id=$grant)) AND $proof<>'' AND EXISTS(SELECT 1 FROM sync_sharing_keys WHERE user_id=$user)
        AND EXISTS(${invited} AND v.claimed_by=$user AND v.expires_at>$at)`;
      update = "successor=successor";
      changes = [
        statement(
          db,
          `INSERT INTO sync_members(budget_uid,user_id,grant_id,role,proof,status,answered_at,dated_proof)
          SELECT budget_uid,$user,grant_id,role,$proof,'accepted',NULLIF($answered,''),NULLIF($dated,'') FROM sync_invitations WHERE grant_id=$grant AND ${guard}`,
          p,
        ),
        statement(db, `DELETE FROM sync_invitations WHERE grant_id=$grant AND ${guard}`, p),
      ];
      break;
    case "role":
      rule = `${owner} AND ${active} AND $role<>'' AND ${member("m.status='active' AND m.role<>$role")}`;
      changes = [
        statement(
          db,
          `UPDATE sync_members SET role=$role,write_revision=write_revision+1 WHERE grant_id=$grant AND ${guard}`,
          p,
        ),
      ];
      break;
    case "offer":
      rule = `${owner} AND ${active} AND i.rotating=0 AND i.successor IS NULL
        AND NOT EXISTS(SELECT 1 FROM sync_members WHERE budget_uid=$uid AND status='accepted') AND ${member("m.status='active'")}`;
      update = "successor=$grant,consent=0";
      break;
    case "cancel":
      rule = `i.successor=$grant AND (${owner} OR ${member("m.user_id=$user AND m.status='active'")})`;
      break;
    case "consent":
      rule = `i.successor=$grant AND i.consent=0 AND ${active} AND ${entitlement} AND ${member("m.user_id=$user AND m.status='active'")}`;
      update = "consent=1";
      break;
    case "leave":
    case "remove":
      rule = action === "leave" ? member("m.user_id=$user") : `${owner} AND (${member("1")} OR EXISTS(${invited}))`;
      update += `,rotating=MAX(rotating,${member("m.status='active'")})`;
      changes = [
        ...dismiss(db, p, "grant_id=$grant", guard),
        statement(db, `DELETE FROM sync_invitations WHERE grant_id=$grant AND ${guard}`, p),
      ];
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
    ...changes,
    ...fanout(db, p),
  ]);
  if (action === "promote" || action === "accept") {
    observe(env, caller.user, [{feature:action === "promote" ? "sharing" : "guest",
      attempted:true,refused:!results[0].results.length}],defer);
  }
  if (!results[0].results.length) throw new ApiError(409, "access_changed", "Refresh membership.");
  await dispatch(env, results, caller.user, defer);
  return { roster: p.roster + 1, grant };
}
