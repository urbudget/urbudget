import { monitoring, publication } from "./monitor";
import { privatePolicy, privateReady, oldReader, sharingReady, importing } from "./rollout";
import { ownedShares } from "./resources";
import { isEffects, supportedWriter } from "./protocol";
import { depart, address, authorize, published, addressed, capture, endSharing, fanout, rekey } from "./resources";
import { dispatch, type Defer } from "./live";
import { competes, queueTurn, releaseTurn, TURN_MS, yieldToLegacySnapshot, yieldTurn } from "./turns";
import type { Env } from "../env";
import { reclaimObjects } from "./objects";
import { SYNC_STATUSES } from "../billing/provider";
import { ApiError, now, randomId } from "../util";
import { canonical, hasBlob, isControl, MAX_BUDGETS, MAX_COUNTER, MAX_INSTALLATIONS, MAX_STAGING_BYTES, MAX_TOTAL_BYTES, RETENTION_MS, STAGING_MS, validId, type Manifest, type Receipt } from "./protocol";

type Params = Record<string, string | number | null>;
export function statement(db: D1Database, sql: string, values: Params = {}) {
  const names: string[] = [];
  const prepared = sql.replace(/\$(\w+)/g, (_, name: string) => {
    if (!(name in values)) throw new Error(`Missing SQL parameter ${name}`);
    if (!names.includes(name)) names.push(name);
    return `?${names.indexOf(name) + 1}`;
  });
  return db.prepare(prepared).bind(...names.map(name => values[name]));
}
export const headJson = (h = "h") => `json_object('budgetId',${h}.budget_id,
 'budgetUid',(SELECT i.budget_uid FROM sync_budget_identities i WHERE i.user_id=${h}.user_id AND i.budget_id=${h}.budget_id),
 'incarnation',${h}.incarnation,'version',${h}.version,
 'keyGeneration',${h}.key_generation,'state',${h}.state,'payload',json(${h}.payload),'updatedSequence',${h}.updated_sequence,
 'updatedAt',${h}.updated_at,'deletedAt',${h}.deleted_at,'retainedUntil',${h}.retained_until,'device',${h}.device,
 'legacy',json(${h}.legacy))`;
export type Account = { user_id: string; protocol: number; key_generation: string | null; salt: string | null; key_check: string | null; key_secret: string | null; recovery_salt: string | null; recovery_wrapped: string | null; catalog_epoch: string; catalog_sequence: string; min_cursor: string };
export type Installation = { last_sequence: string; last_digest: string | null; receipt: string | null; status: string };
export type Staging = { sequence: string; digest: string; manifest: string; object_key: string | null; expires_at: string; claim: string | null; decision: string | null };
export type MutationResult = { state: "terminal"; receipt: Receipt } | { state: "prepared"; sequence: string; digest: string; expiresAt: string; blobReady: boolean };
export function requirePublication(env: Env, kind: Manifest["kind"]) {
  if (env.SYNC_V2_PUBLICATION_PAUSED === "1" && (hasBlob(kind) || isControl(kind)))
    throw new ApiError(503, "publication_paused", "Cloud publication is temporarily paused. Saved local work and pending sync will resume when service returns.");
}
// Include the prepare window in bootstrap only. One indexed lookup lets
// a new rate window or a server-side reset take effect across installations.
export async function bootstrapAccount(db: D1Database, user: string) {
  return statement(db, `SELECT a.*, r.window_start AS blocked_window FROM sync_accounts_v2 a
    LEFT JOIN rate_limits r ON r.key=$key AND r.count>1200 AND r.window_start=$window
    WHERE a.user_id=$user`, { user, key: "sync-v2:prepare:"+user,
      window: new Date(Math.floor(Date.now()/3600000)*3600000).toISOString() }).first<Account & {blocked_window:string|null}>();
}
export async function account(db: D1Database, user: string) {
  return statement(db, "SELECT * FROM sync_accounts_v2 WHERE user_id=$user", { user }).first<Account>();
}
export async function installation(db: D1Database, user: string, id: string) {
  return statement(db, "SELECT * FROM sync_installations_v2 WHERE user_id=$user AND installation_id=$id", { user, id }).first<Installation>();
}
export async function staged(db: D1Database, user: string, id: string) {
  return statement(db, "SELECT * FROM sync_staging_v2 WHERE user_id=$user AND installation_id=$id", { user, id }).first<Staging>();
}
export async function requireProtocolAccess(env: Env, user: string) {
  if (env.SYNC_V2_ENABLED !== "1" && (await account(env.DB, user))?.protocol !== 2)
    throw new ApiError(409, "activation_disabled", "Sync v2 is not enabled for this account.");
}
export async function register(env: Env, user: string, id: string) {
  await requireProtocolAccess(env, user);
  const p = { user, id, at: now(), epoch: randomId("epoch"), limit: MAX_INSTALLATIONS };
  await env.DB.batch([
    statement(env.DB, `INSERT INTO sync_accounts_v2(user_id,key_generation,salt,key_check,catalog_epoch,updated_at)
      SELECT $user,(SELECT CAST(generation AS TEXT) FROM sync_keys WHERE user_id=$user),
       (SELECT salt FROM sync_keys WHERE user_id=$user),(SELECT key_check FROM sync_keys WHERE user_id=$user),$epoch,$at
      WHERE EXISTS(SELECT 1 FROM users WHERE id=$user) ON CONFLICT(user_id) DO NOTHING`, p),
    statement(env.DB, `INSERT INTO sync_installations_v2(user_id,installation_id,created_at)
      SELECT $user,$id,$at WHERE (SELECT COUNT(*) FROM sync_installations_v2 WHERE user_id=$user AND status='active')<$limit
        AND NOT EXISTS(SELECT 1 FROM account_deletions WHERE user_id=$user)
      ON CONFLICT(user_id,installation_id) DO NOTHING`, p),
  ]);
  const row = await installation(env.DB, user, id);
  if (!row) throw new ApiError(409, "installation_limit", "The installation could not be registered. Check the account's device limit or deletion status.");
  if (row.status !== "active") throw new ApiError(409, "installation_retired", "This installation identity is retired. Reconcile local data before registering a new identity.");
  return row;
}
// The normal path reads only the installation slot. A delayed retry can
// arrive after later operations, including after a checkpoint.
export async function receiptFor(db: D1Database, user: string, id: string, seq: string, digest: string) {
  const row = await installation(db, user, id);
  if (row?.status === "active" && BigInt(seq) < BigInt(row.last_sequence)) {
    const prior = await statement(db, `SELECT digest,receipt FROM sync_action_receipts
      WHERE actor=$user AND installation_id=$id AND sequence=$seq`, { user, id, seq })
      .first<{digest: string; receipt: string}>();
    if (prior) {
      if (prior.digest !== digest) throw new ApiError(409, "sequence_reused", "This sequence was used for different content.");
      return JSON.parse(prior.receipt) as Receipt;
    }
  }
  return checkSequence(row, seq, digest);
}
export function checkSequence(row: Installation | null, sequence: string, digest: string): Receipt | null {
  if (!row) throw new ApiError(404, "installation_required", "Register this installation first.");
  if (sequence === row.last_sequence && row.receipt) {
    if (digest !== row.last_digest) throw new ApiError(409, "sequence_reused", "This sequence was used for different content.");
    return JSON.parse(row.receipt) as Receipt;
  }
  if (row.status !== "active") throw new ApiError(409, "installation_retired", "The installation is retired.");
  if (BigInt(sequence) <= BigInt(row.last_sequence)) throw new ApiError(409, "stale_sequence", "This local state is older than the installation's receipt. Preserve it and reconcile.", { lastSequence: row.last_sequence });
  if (BigInt(sequence) !== BigInt(row.last_sequence) + 1n) throw new ApiError(409, "sequence_gap", "Resolve the earlier installation mutation first.", { lastSequence: row.last_sequence });
  return null;
}

// A reservation survives a lost response and competing private snapshot saves.
// Restore, reset and deletion invalidate it by construction. A reservation
// cannot authorize a lifecycle command, a different file or a shared write.
const reserved = `h.upgrade_scope=json_array(h.key_generation,$epoch,h.incarnation)`;
export async function upgradeReservations(db: D1Database, user: string, epoch: string) {
  return (await statement(db, `SELECT h.budget_id AS budgetId,h.incarnation
    FROM sync_heads_v2 h WHERE h.user_id=$user AND h.state='active' AND ${reserved}
      AND json_extract(h.payload,'$.context.writer') IS NULL`, {user,epoch}).all()).results;
}
export async function reserveUpgrade(env: Env, user: string, id: string, budget: string, incarnation: string, generation: string, epoch: string) {
  requirePublication(env, "update");
  const result = await statement(env.DB, `UPDATE sync_heads_v2 AS h
    SET upgrade_scope=json_array($generation,$epoch,$incarnation)
    WHERE h.user_id=$user AND h.budget_id=$budget AND h.state='active'
      AND h.incarnation=$incarnation AND h.key_generation=$generation
      AND json_extract(h.payload,'$.context.writer') IS NULL
      AND EXISTS(SELECT 1 FROM sync_accounts_v2 a WHERE a.user_id=$user AND a.protocol=2
        AND a.key_generation=$generation AND a.catalog_epoch=$epoch)
      AND EXISTS(SELECT 1 FROM sync_installations_v2 WHERE user_id=$user AND installation_id=$id
        AND updated=1 AND status='active' AND cut_off=0)
      AND NOT EXISTS(SELECT 1 FROM account_deletions WHERE user_id=$user)
      AND NOT EXISTS(SELECT 1 FROM sync_readers r JOIN sync_budget_identities i USING(budget_uid)
        WHERE r.user_id=$user AND r.alias=$budget AND i.key_epoch>0)
      AND ${entitlement}
      AND ($policy='1' OR ($policy IN ('budget','updated') AND ${privateReady}))`,
    {user,id,budget,incarnation,generation,epoch,policy:privatePolicy(env,user),at:now()}).run();
  if (result.meta.changes !== 1) throw new ApiError(409, "upgrade_unavailable", "Sync this budget before using this feature.");
}
const newFormat = `json_extract(h.payload,'$.context.writer') IN ('effects-1','effects-base-1')`;
// Promotion is irreversible per budget. Only a positive capability, retirement
// or key reset releases a registration. Neither elapsed time nor a different
// budget already using effects proves that this installation can read the next
// checkpoint. The same predicate runs at bootstrap, prepare and commit.
export async function readiness(env: Env, user: string, id: string) {
  const row = await statement(env.DB, `SELECT ${privateReady} AS ready, ${oldReader("$user")} AS older,
    ${sharingReady("$user",false,"$id")} AS sharing`, { user, id }).first<{ready:number; older:number; sharing:number}>();
  const policy = privatePolicy(env,user);
  const eligible = !!row?.ready && env.SYNC_V2_PUBLICATION_PAUSED !== "1";
  return {
    enabled: policy === "1" || policy === "updated" && eligible,
    onDemand: policy === "budget" && eligible,
    waits: policy !== "0" && policy !== "1" && !!row?.older,
    olderReaders: !!row?.older,
    ready: !!row?.ready,
    sharing: !!row?.sharing,
  };
}
export const entitlement = `EXISTS(SELECT 1 FROM subscriptions WHERE user_id=$user AND status IN (${SYNC_STATUSES.map(s => `'${s}'`).join(",")})
 AND ((id NOT LIKE 'google:%' AND id NOT LIKE 'apple:%') OR current_period_end > $at))`;
const claimed = `EXISTS(SELECT 1 FROM sync_staging_v2 s WHERE s.user_id=$user AND s.installation_id=$id AND s.sequence=$seq AND s.digest=$digest AND s.claim=$claim)`;
const readyClaim = `${claimed} AND EXISTS(SELECT 1 FROM sync_staging_v2 s WHERE s.user_id=$user AND s.installation_id=$id AND s.decision='ok')`;
const appliedHead = `EXISTS(SELECT 1 FROM sync_heads_v2 WHERE user_id=$user AND budget_id=$budget AND applied_by=$marker)`;
const appliedAccount = `EXISTS(SELECT 1 FROM sync_accounts_v2 WHERE user_id=$user AND applied_by=$marker)`;

function parameters(env: Env, user: string, id: string, seq: string, digest: string, m: Manifest, claim: string): Params {
  return { monitor: monitoring(env) ? 1 : 0, user, id, seq, previous: (BigInt(seq) - 1n).toString(), digest, claim, marker: claim, at: now(),
    turnUntil: new Date(Date.now() + TURN_MS).toISOString(),
    turnAfter: new Date(Date.now() - TURN_MS).toISOString(),
    operationId: m.operationId, generation: m.keyGeneration, epoch: m.catalogEpoch, budget: m.budgetId ?? "", incarnation: m.incarnation ?? "",
    version: m.expectedVersion ?? "0", nextIncarnation: m.newIncarnation ?? m.incarnation ?? "", kind: m.kind,
    bytes: m.payload?.length ?? 0, payload: m.payload ? canonical(m.payload) : null, sha: m.payload?.sha256 ?? null,
    expectedProtocol: m.expectedProtocol ?? 2, salt: m.key?.salt ?? null, check: m.key?.check ?? null, secret: m.key?.secret ?? null,
    convert: env.SYNC_LEGACY_CONVERSION_ENABLED === "1" ? 1 : 0,
    sourceSha: m.source?.sha256 ?? null, effects: privatePolicy(env,user), allowImport: importing(env,user) ? 1 : 0, enabled: env.SYNC_V2_ENABLED === "1" ? 1 : 0,
    maxBudgets: MAX_BUDGETS, maxBytes: MAX_TOTAL_BYTES, maxStaging: MAX_STAGING_BYTES, maxCounter: MAX_COUNTER.toString(),
    retained: new Date(Date.now() + RETENTION_MS).toISOString(), nextEpoch: randomId("epoch"),
  };
}
// Deltas retain prior objects for reads and quota accounting. Every
// mutation, including a delta, must still name the exact current parent.
function append(m: Manifest) {
  return m.kind === "update" && m.payload?.context.writer === "effects-1";
}
/** Evaluated inside the batch, against the same serialized state as the mutation. */
function decision(m: Manifest, commit: boolean, monitor: boolean) {
  const scope = `CASE WHEN a.protocol=1 THEN (SELECT CAST(generation AS TEXT) FROM sync_keys WHERE user_id=$user) ELSE a.key_generation END`;
  let checks = `WHEN EXISTS(SELECT 1 FROM account_deletions WHERE user_id=$user) THEN 'account_deleting'
    WHEN s.expires_at <= $at THEN 'expired'
    WHEN ${scope} IS NOT $generation THEN 'invalidated_generation'`;
  if (isControl(m.kind)) {
    checks += ` WHEN a.protocol <> $expectedProtocol THEN 'protocol_changed'`;
    if (m.kind === "keySetup") checks += ` WHEN $enabled=0 THEN 'activation_disabled' WHEN a.protocol<>1 OR ${scope} IS NOT NULL THEN 'key_exists'`;
    if (m.kind === "migrateProtocol") checks += ` WHEN $allowImport=0 THEN 'activation_disabled' WHEN a.protocol<>1 THEN 'protocol_changed' WHEN ${scope} IS NULL THEN 'no_key'`;
    // The exact generation and protocol above also fence the one-time reset
    // of an unmigrated account. No intermediate v1 key update can be lost.
    if (m.kind === "keyReset") checks += `
      WHEN COALESCE(json_extract(s.manifest,'$.closeOwned'),'[]') <> ${ownedShares} THEN 'shared_resources'
      WHEN a.protocol=1 AND $allowImport=0 THEN 'activation_disabled'
      WHEN a.protocol=1 AND NOT ${entitlement} THEN 'subscription_required'
      WHEN ${scope} IS NULL THEN 'no_key'
      WHEN a.catalog_epoch IS NOT $epoch THEN 'epoch_changed'
      WHEN CAST($generation AS INTEGER)>=CAST($maxCounter AS INTEGER) THEN 'counter_exhausted'`;
  } else {
    checks += ` WHEN a.protocol<>2 THEN 'upgrade_required' WHEN a.catalog_epoch IS NOT $epoch THEN 'epoch_changed'
      WHEN CAST(a.catalog_sequence AS INTEGER)>=CAST($maxCounter AS INTEGER) THEN 'counter_exhausted'
    `;
    const stream = m.payload?.context.writer ?? m.writer;
    // A preview request can survive a Worker upgrade between prepare and
    // commit. Terminalize the slot without moving the head or edit receipts.
    if (!supportedWriter(m)) checks += " WHEN 1 THEN 'upgrade_required'";
    if (m.resource) checks += authorize(m);
    else {
      checks += `WHEN EXISTS(SELECT 1 FROM sync_readers r JOIN sync_budget_identities i USING(budget_uid)
        WHERE r.user_id=$user AND r.alias=$budget AND i.key_epoch>0) THEN 'upgrade_required'
        WHEN EXISTS(SELECT 1 FROM sync_heads_v2 WHERE user_id=$user AND budget_id=$budget AND CAST(version AS INTEGER)>=CAST($maxCounter AS INTEGER)) THEN 'counter_exhausted'`;
      if (m.kind === "create") checks += ` WHEN EXISTS(SELECT 1 FROM sync_heads_v2 WHERE user_id=$user AND budget_id=$budget) THEN 'identity_exists'`;
      else if (m.kind === "convertLegacy") {
        checks += " WHEN $convert=0 THEN 'activation_disabled'";
        // Deleting, restoring, replacing or expiring the source invalidates even a staged conversion.
        checks += ` WHEN NOT EXISTS(SELECT 1 FROM sync_heads_v2 h WHERE h.user_id=$user AND h.budget_id=$budget
          AND h.key_generation=$generation AND h.incarnation=$incarnation AND h.version=$version
          AND h.object_key IS NOT NULL AND json_extract(h.payload,'$.format')='legacy-v1'
          AND (h.state='active' OR (h.state='trashed' AND h.retained_until>$at))) THEN 'conflict'`;
      }
      else checks += ` WHEN NOT EXISTS(SELECT 1 FROM sync_heads_v2 h WHERE h.user_id=$user AND h.budget_id=$budget
        AND h.key_generation=$generation AND h.incarnation=$incarnation AND h.version=$version
        AND h.state='${m.kind === "restore" || m.kind === "purge" ? "trashed" : "active"}') THEN 'conflict'`;
      // Evaluated both at prepare and commit, in the same transaction as
      // the head CAS. A converted budget cannot be rewritten or deleted by
      // a client that cannot open its ordered checkpoint.
      const writer = m.payload?.context.writer ?? m.writer;
      // Each budget moves on its own: a released app keeps uploading a budget until an
      // updated device converts it, and `promoted` refuses that app's writes from then on.
      // Check at prepare AND in the committing transaction. A conversion is
      // always a full checkpoint. Disabling enrollment never downgrades a head.
      const promoted = `EXISTS(SELECT 1 FROM sync_heads_v2 h WHERE h.user_id=$user AND h.budget_id=$budget AND ${newFormat})`;
      if (isEffects(writer)) {
        if (writer === "effects-1" || !m.payload)
          checks += ` WHEN NOT ${promoted} THEN 'upgrade_required'`;
        else {
          // During on-demand rollout only a real private save may start a
          // stream. Neither maintenance nor a lifecycle operation may move it.
          // Keep registration and parent checks in both atomic decisions.
          const reservation = m.kind === "update"
            ? ` OR EXISTS(SELECT 1 FROM sync_heads_v2 h WHERE h.user_id=$user AND h.budget_id=$budget
                 AND h.incarnation=$incarnation AND ${reserved})` : "";
          const mode = m.kind === "create" || m.kind === "update"
            ? "$effects IN ('budget','updated')" : "$effects='updated'";
          checks += ` WHEN NOT ($effects='1' OR (${mode} AND ${privateReady})${reservation}) AND NOT ${promoted} THEN 'activation_disabled'`;
        }
      } else {
        checks += ` WHEN ${promoted} THEN 'upgrade_required'`;
      }
      // Never replace an unrecognized stream, even with a new checkpoint.
      if (m.kind !== "create") checks += ` WHEN EXISTS(SELECT 1 FROM sync_heads_v2 h WHERE h.user_id=$user AND h.budget_id=$budget
        AND json_extract(h.payload,'$.context.writer') IS NOT NULL AND NOT (${newFormat})) THEN 'upgrade_required'`;
      if (m.kind === "restore") checks += ` WHEN NOT EXISTS(SELECT 1 FROM sync_heads_v2 h WHERE h.user_id=$user AND h.budget_id=$budget AND h.object_key IS NOT NULL AND h.retained_until>$at AND json_extract(h.payload,'$.sha256') IS $sourceSha) THEN 'source_missing'`;
      if (hasBlob(m.kind)) {
        checks += ` WHEN NOT ${entitlement} THEN 'subscription_required'
          WHEN (SELECT COALESCE(SUM(size),0) FROM sync_heads_v2 WHERE user_id=$user)
            - ${append(m) ? "0" : "COALESCE((SELECT size FROM sync_heads_v2 WHERE user_id=$user AND budget_id=$budget),0)"}+$bytes>$maxBytes THEN 'quota'`;
        if (m.kind === "create" || m.kind === "restore") checks += ` WHEN (SELECT COUNT(*) FROM sync_heads_v2 WHERE user_id=$user AND state='active') >= $maxBudgets THEN 'too_many_budgets'`;
      }
    }
    if (m.editIds || (m.payload && isEffects(stream))) {
      checks += ` WHEN EXISTS(SELECT 1 FROM sync_action_receipts
        WHERE budget_uid IN (SELECT budget_uid FROM sync_readers WHERE user_id=$user AND alias=$budget) AND incarnation=$nextIncarnation AND operation_id=$operationId)
        THEN 'operation_reused'`;
      if (m.editIds) checks += ` WHEN EXISTS(
        SELECT 1 FROM json_each(s.manifest,'$.editIds') e JOIN sync_edit_receipts r
        ON r.budget_uid IN (SELECT budget_uid FROM sync_readers WHERE user_id=$user AND alias=$budget) AND r.incarnation=$nextIncarnation AND r.edit_id=e.value)
        THEN 'edit_reused'`;
    }
    if (hasBlob(m.kind)) {
      checks += ` WHEN (SELECT COALESCE(SUM(size),0) FROM sync_objects_v2 WHERE user_id=$user AND state IN ('uploading','ready'))${commit ? '' : '+$bytes'}>$maxStaging THEN 'staging_quota'`;
      if (commit) checks += ` WHEN NOT EXISTS(SELECT 1 FROM sync_objects_v2 o WHERE o.object_key=s.object_key AND o.state='ready' AND o.expires_at>$at AND o.size=$bytes AND o.sha256=$sha AND o.digest=$digest) THEN 'blob_required'`;
    }
  }
  if (!commit && competes(m)) checks += yieldTurn(m);
  checks += yieldToLegacySnapshot(m);
  // Capture first-use status before the head changes. No logging tables are
  // referenced in the financial transaction. Retries without a claim emit nothing.
  let first = "";
  if (monitor) {
    if (m.kind === "migrateProtocol") first = "'import'";
    else if (m.resource?.wraps && m.resource.epoch === 0) first = "'sharing'";
    else if (!m.resource && m.payload?.context.writer === "effects-base-1")
      first = `CASE WHEN NOT EXISTS(SELECT 1 FROM sync_heads_v2 h WHERE h.user_id=$user AND h.budget_id=$budget AND ${newFormat}) THEN 'private' END`;
  }
  return `UPDATE sync_staging_v2 AS s SET decision=(SELECT CASE ${checks} ELSE 'ok' END FROM sync_accounts_v2 a WHERE a.user_id=$user)
    WHERE s.user_id=$user AND s.installation_id=$id AND s.claim=$claim${first ? " RETURNING "+first+" AS first_feature" : ""}`;
}

function receiptSql(applied: string) {
  return `UPDATE sync_installations_v2 AS i SET last_sequence=$seq,last_digest=$digest,
    receipt=(SELECT json_object('sequence',$seq,'digest',$digest,'operationId',json_extract(s.manifest,'$.operationId'),
      'kind',json_extract(s.manifest,'$.kind'),'outcome',CASE WHEN s.decision='ok' AND ${applied} THEN 'accepted'
        WHEN s.decision='cancelled' THEN 'cancelled' WHEN s.decision='expired' THEN 'expired' ELSE 'rejected' END,
      'code',CASE WHEN s.decision='ok' AND ${applied} THEN 'accepted' WHEN s.decision='ok' THEN 'conflict' ELSE s.decision END,
      'accountId',$user,'keyGeneration',a.key_generation,'catalogEpoch',a.catalog_epoch,'protocol',a.protocol,
      'editProofs',json(CASE WHEN s.decision='ok' AND ${applied} THEN json_extract(s.manifest,'$.editProofs') END),
      'edits',json(CASE WHEN s.decision='ok' AND ${applied} THEN
        (SELECT json_group_array(json_object('id',e.value,'ordinal',e.key)) FROM json_each(s.manifest,'$.editIds') e)
        ELSE '[]' END),
      'acceptedVersion',CASE WHEN s.decision='ok' AND ${applied}
        THEN CAST(CAST(json_extract(s.manifest,'$.expectedVersion') AS INTEGER)+1 AS TEXT) END,
      'budget',json((SELECT ${headJson()} FROM sync_heads_v2 h JOIN sync_budget_identities i USING(user_id,budget_id)
        WHERE h.user_id=$user AND h.budget_id=$budget AND i.key_epoch=0 AND json_type(s.manifest,'$.resource') IS NULL)))
      FROM sync_staging_v2 s JOIN sync_accounts_v2 a ON a.user_id=s.user_id WHERE s.user_id=$user AND s.installation_id=$id)
    WHERE i.user_id=$user AND i.installation_id=$id AND i.last_sequence=$previous AND ${claimed}`;
}
function finalize(db: D1Database, p: Params, applied: string, prepare = false) {
  const terminal = prepare ? " AND (SELECT decision FROM sync_staging_v2 WHERE user_id=$user AND installation_id=$id)<>'ok'" : " AND (SELECT decision FROM sync_staging_v2 WHERE user_id=$user AND installation_id=$id)<>'blob_required'";
  return [statement(db, receiptSql(applied) + terminal +
      (p.monitor ? " RETURNING json_extract(receipt,'$.code') AS publication_code" : ""), p),
    statement(db, `DELETE FROM sync_staging_v2 WHERE user_id=$user AND installation_id=$id AND claim=$claim
      AND EXISTS(SELECT 1 FROM sync_installations_v2 WHERE user_id=$user AND installation_id=$id AND last_sequence=$seq AND last_digest=$digest)`, p),
    statement(db, `UPDATE sync_staging_v2 SET claim=NULL,decision=NULL WHERE user_id=$user AND installation_id=$id AND claim=$claim`, p)];
}
/** An unprepared slot can be cancelled even if its payload is too large or no
 * longer valid. No object, key, budget or catalog mutation is evaluated here. */
export async function cancelUnprepared(env: Env, user: string, id: string, seq: string, digest: string, manifest: Record<string, unknown>) {
  const old = await receiptFor(env.DB, user, id, seq, digest);
  if (old) return { state: "terminal" as const, receipt: old };
  const p = { user, id, seq, previous: (BigInt(seq) - 1n).toString(), digest, manifest: canonical(manifest),
    claim: randomId("cancel"), expiry: now(), budget: validId(manifest.budgetId) ? manifest.budgetId : "" };
  await env.DB.batch([
    statement(env.DB, `INSERT INTO sync_staging_v2(user_id,installation_id,sequence,digest,manifest,expires_at,claim,decision)
      SELECT $user,$id,$seq,$digest,$manifest,$expiry,$claim,'cancelled' FROM sync_installations_v2
      WHERE user_id=$user AND installation_id=$id AND last_sequence=$previous AND status='active'
      ON CONFLICT(user_id,installation_id) DO NOTHING`, p),
    ...finalize(env.DB, p, "0"),
  ]);
  return mutationState(env, user, id, seq, digest);
}

export async function prepare(env: Env, user: string, id: string, seq: string, digest: string, m: Manifest, session?: string, defer?: Defer) {
  const old = await receiptFor(env.DB, user, id, seq, digest);
  if (old) return { state: "terminal" as const, receipt: old };
  const existing = await staged(env.DB, user, id);
  if (existing && (existing.digest !== digest || existing.sequence !== seq)) throw new ApiError(409, "pending_mutation", "Resolve the installation's existing pending manifest first.");
  if (existing) return mutationState(env, user, id, seq, digest);
  const p: Params = { ...parameters(env, user, id, seq, digest, m, randomId("claim")), ...await address(env,m,session), manifest: canonical(m),
    object: hasBlob(m.kind) ? `sync-v2/${user}/${id}/${seq}/${randomId("object")}` : null,
    expiry: new Date(Date.now() + STAGING_MS).toISOString() };
  const results = await env.DB.batch([
    statement(env.DB, `INSERT INTO sync_staging_v2(user_id,installation_id,sequence,digest,manifest,object_key,expires_at,claim)
      SELECT $user,$id,$seq,$digest,$manifest,NULL,$expiry,$claim FROM sync_installations_v2
      WHERE user_id=$user AND installation_id=$id AND last_sequence=$previous AND status='active'
      ON CONFLICT(user_id,installation_id) DO NOTHING`, p),
    statement(env.DB, decision(m, false, !!p.monitor), p),
    ...(competes(m) ? [statement(env.DB, queueTurn(m, newFormat), p)] : []),
    ...(hasBlob(m.kind) ? [statement(env.DB, `INSERT INTO sync_objects_v2(object_key,user_id,installation_id,sequence,digest,sha256,size,state,created_at,expires_at)
      SELECT $object,$user,$id,$seq,$digest,$sha,$bytes,'uploading',$at,$expiry WHERE ${readyClaim}`, p),
      statement(env.DB, `UPDATE sync_staging_v2 SET object_key=$object WHERE user_id=$user AND installation_id=$id AND claim=$claim AND decision='ok'`, p)] : []),
    ...finalize(env.DB, p, "0", true),
  ]);
  publication(env,user,results,defer);
  return mutationState(env, user, id, seq, digest);
}

function changedColumns(m: Manifest, object: string): string {
  switch (m.kind) {
    // Preserve incarnation, legacy origin, state, deleting device and retention.
    case "convertLegacy": return `object_key=${object},payload=$payload,size=$bytes`;
    case "update":
    case "restore": return `${m.kind === "restore" || m.payload?.context.writer ? "upgrade_scope=NULL," : ""}
      device=$id,incarnation=$nextIncarnation,state='active',object_key=${object},payload=$payload,
      size=${append(m) ? "size+" : ""}$bytes,deleted_at=NULL,retained_until=NULL`;
    case "trash": return "upgrade_scope=NULL,device=$id,state='trashed',deleted_at=$at,retained_until=$retained";
    case "purge": return "upgrade_scope=NULL,device=$id,state='purged',object_key=NULL,payload=NULL,size=0,retained_until=NULL";
    default: throw new Error("Expected an existing budget mutation");
  }
}

function budgetWrites(db: D1Database, m: Manifest, p: Params) {
  const object = `(SELECT object_key FROM sync_staging_v2 WHERE user_id=$user AND installation_id=$id)`;
  const statements: D1PreparedStatement[] = [];
  if (m.resource) return [
    statement(db,`UPDATE sync_budget_identities SET claim=$claim WHERE budget_uid=$uid AND ${readyClaim}`,p),
    capture(db,p),
    statement(db,`UPDATE sync_heads_v2 SET version=CAST(CAST(version AS INTEGER)+1 AS TEXT),applied_by=$claim,updated_at=$at,
      ${changedColumns(m,object)} WHERE ${addressed} AND version=$version AND incarnation=$incarnation AND ${readyClaim}`,p),
    statement(db,`UPDATE sync_objects_v2 SET state='adopted',user_id=$owner,expires_at=NULL WHERE object_key=${object} AND ${published}`,p),
    ...(m.resource.wraps ? rekey(db,p) : m.kind==="purge" ? endSharing(db,p) : []),
    // A budget in the Trash isn't handed to anyone.
    ...(m.kind==="trash" ? [statement(db,"UPDATE sync_budget_identities SET successor=NULL,consent=0 WHERE budget_uid=$uid AND claim=$claim",p)] : []),
    ...fanout(db,p),
  ];
  if (m.kind === "create") statements.push(statement(db, `INSERT INTO sync_heads_v2(user_id,budget_id,incarnation,version,key_generation,state,object_key,payload,size,updated_sequence,updated_at,device,applied_by)
    SELECT $user,$budget,$nextIncarnation,'1',$generation,'active',${object},$payload,$bytes,'0',$at,$id,$marker
    WHERE ${readyClaim} ON CONFLICT(user_id,budget_id) DO NOTHING`, p));
  else statements.push(statement(db, `UPDATE sync_heads_v2 SET version=CAST(CAST(version AS INTEGER)+1 AS TEXT),applied_by=$marker,updated_at=$at,
    ${changedColumns(m, object)}
    WHERE user_id=$user AND budget_id=$budget AND version=$version AND incarnation=$incarnation AND key_generation=$generation AND ${readyClaim}`, p));
  statements.push(
    statement(db, `UPDATE sync_accounts_v2 SET catalog_sequence=CAST(CAST(catalog_sequence AS INTEGER)+1 AS TEXT),updated_at=$at WHERE user_id=$user AND ${readyClaim} AND ${appliedHead}`, p),
    statement(db, `UPDATE sync_heads_v2 SET updated_sequence=(SELECT catalog_sequence FROM sync_accounts_v2 WHERE user_id=$user)
      WHERE user_id=$user AND budget_id=$budget AND applied_by=$marker AND ${readyClaim}`, p),
    statement(db, `INSERT INTO sync_events_v2(user_id,sequence,epoch,event,created_at)
      SELECT $user,a.catalog_sequence,a.catalog_epoch,json_object('type','budget','head',json(${headJson()})),$at
      FROM sync_accounts_v2 a JOIN sync_heads_v2 h ON h.user_id=a.user_id AND h.budget_id=$budget
      WHERE a.user_id=$user AND h.applied_by=$marker AND ${readyClaim} RETURNING epoch AS live_epoch, sequence AS live_sequence`, p),
    statement(db, `UPDATE sync_objects_v2 SET state='adopted',expires_at=NULL WHERE object_key=${object} AND ${readyClaim} AND ${appliedHead}`, p),
  );
  return statements;
}

function controlWrites(db: D1Database, m: Manifest, p: Params) {
  const statements: D1PreparedStatement[] = [];
  if (m.kind === "migrateProtocol") {
    statements.push(statement(db, `UPDATE sync_accounts_v2 SET protocol=2,key_generation=(SELECT CAST(generation AS TEXT) FROM sync_keys WHERE user_id=$user),
      salt=(SELECT salt FROM sync_keys WHERE user_id=$user),key_check=(SELECT key_check FROM sync_keys WHERE user_id=$user),
      catalog_epoch=$nextEpoch,catalog_sequence='1',min_cursor='0',updated_at=$at,applied_by=$marker,legacy_cleanup=1
      WHERE user_id=$user AND protocol=1 AND ${readyClaim}`, p),
      statement(db, `INSERT OR IGNORE INTO sync_objects_v2(object_key,user_id,size,state,created_at)
        SELECT object_key,$user,size,'adopted',$at FROM sync_budgets WHERE user_id=$user AND ${readyClaim} AND ${appliedAccount}`, p),
      statement(db, `INSERT INTO sync_heads_v2(user_id,budget_id,incarnation,version,key_generation,state,object_key,payload,size,updated_sequence,updated_at,device,applied_by)
        SELECT b.user_id,b.budget_id,lower(hex(randomblob(16))),CAST(b.revision AS TEXT),a.key_generation,'active',b.object_key,
          json_object('format','legacy-v1','sha256',NULL,'length',b.size,'meta',b.meta,'context',json_object('budgetId',b.budget_id)),
          b.size,'1',b.updated_at,b.device,$marker FROM sync_budgets b JOIN sync_accounts_v2 a ON a.user_id=b.user_id
        WHERE b.user_id=$user AND ${readyClaim} AND ${appliedAccount}`, p),
      // The incarnation is random per row, so the origin is read back from the row it went to.
      // Nothing writes this column again: updates keep it, and a restore's new incarnation stops
      // matching it (migrations/0016_sync_v2_legacy_origin.sql).
      statement(db, `UPDATE sync_heads_v2 SET legacy=json_object('incarnation',incarnation,'revision',version)
        WHERE user_id=$user AND applied_by=$marker AND ${readyClaim} AND ${appliedAccount}`, p));
  } else {
    statements.push(statement(db, `UPDATE sync_accounts_v2 SET protocol=2,key_generation=${m.kind === "keySetup" ? "'0'" : "CAST(CAST($generation AS INTEGER)+1 AS TEXT)"},
      salt=$salt,key_check=$check,key_secret=$secret,recovery_salt=NULL,recovery_wrapped=NULL,
      catalog_epoch=$nextEpoch,catalog_sequence='1',min_cursor='0',updated_at=$at,applied_by=$marker,legacy_cleanup=1
      WHERE user_id=$user AND ${readyClaim}`, p));
    if (m.kind === "keyReset") {
      statements.push(...depart(db,p,`${readyClaim} AND ${appliedAccount}`),
        statement(db,`DELETE FROM sync_sharing_keys WHERE user_id=$user AND ${readyClaim} AND ${appliedAccount}`,p));
      statements.push(statement(db, `DELETE FROM sync_heads_v2 WHERE user_id=$user AND ${readyClaim} AND ${appliedAccount}`, p));
      // Other reserved slots get a terminal receipt rather than being stranded by
      // the new generation. Their last completed receipts otherwise remain intact.
      statements.push(statement(db, `UPDATE sync_installations_v2 AS i SET
        last_sequence=(SELECT sequence FROM sync_staging_v2 s WHERE s.user_id=i.user_id AND s.installation_id=i.installation_id),
        last_digest=(SELECT digest FROM sync_staging_v2 s WHERE s.user_id=i.user_id AND s.installation_id=i.installation_id),
        receipt=(SELECT json_object('sequence',s.sequence,'digest',s.digest,'operationId',json_extract(s.manifest,'$.operationId'),'kind',json_extract(s.manifest,'$.kind'),
          'outcome','rejected','code','invalidated_generation','accountId',$user,'keyGeneration',a.key_generation,'catalogEpoch',a.catalog_epoch,'protocol',2,'budget',NULL)
          FROM sync_staging_v2 s JOIN sync_accounts_v2 a ON a.user_id=s.user_id WHERE s.user_id=i.user_id AND s.installation_id=i.installation_id)
        WHERE i.user_id=$user AND i.installation_id<>$id AND EXISTS(SELECT 1 FROM sync_staging_v2 s WHERE s.user_id=i.user_id AND s.installation_id=i.installation_id)
          AND ${readyClaim} AND ${appliedAccount}`, p),
      statement(db, `DELETE FROM sync_staging_v2 WHERE user_id=$user AND installation_id<>$id AND ${readyClaim} AND ${appliedAccount}`, p),
      // The other devices hold the key this reset retires: they leave the account's list of
      // devices until they sync again, with the new one.
      statement(db, `UPDATE sync_installations_v2 SET last_synced_at=NULL,
        cut_off=CASE WHEN installation_id=$id THEN 0 ELSE 1 END WHERE user_id=$user AND ${readyClaim} AND ${appliedAccount}`, p),
      // A device approval in flight carries the key this reset retires.
      statement(db, `DELETE FROM sync_pairings_v2 WHERE user_id=$user AND ${readyClaim} AND ${appliedAccount}`, p));
    }
  }
  statements.push(statement(db, `DELETE FROM sync_events_v2 WHERE user_id=$user AND ${readyClaim} AND ${appliedAccount}`, p),
    statement(db, `INSERT INTO sync_events_v2(user_id,sequence,epoch,event,created_at)
      SELECT $user,catalog_sequence,catalog_epoch,json_object('type','bootstrap','keyGeneration',key_generation,'protocol',protocol),$at
      FROM sync_accounts_v2 WHERE user_id=$user AND ${readyClaim} AND ${appliedAccount} RETURNING epoch AS live_epoch, sequence AS live_sequence`, p),
    // Frozen v1 heads must not indefinitely pin every superseded v2 object. The
    // new references already exist in this transaction before these are removed.
    statement(db, `DELETE FROM sync_budgets WHERE user_id=$user AND ${readyClaim} AND ${appliedAccount}`, p),
    statement(db, `UPDATE sync_accounts_v2 SET legacy_cleanup=0 WHERE user_id=$user AND applied_by=$marker AND ${readyClaim}`, p));
  return statements;
}

export async function finish(env: Env, user: string, id: string, seq: string, digest: string, mode: "commit" | "cancel" | "expire" = "commit", defer?: (job: Promise<void>) => void, session?:string): Promise<MutationResult> {
  const old = await receiptFor(env.DB, user, id, seq, digest);
  if (old) return { state: "terminal" as const, receipt: old };
  const s = await staged(env.DB, user, id);
  if (!s) throw new ApiError(409, "prepare_required", "Prepare this immutable mutation first.");
  if (s.sequence !== seq || s.digest !== digest) throw new ApiError(409, "pending_mutation", "The pending manifest is different.");
  const m = JSON.parse(s.manifest) as Manifest;
  if (mode === "commit") requirePublication(env, m.kind);
  const p:Params = { ...parameters(env, user, id, seq, digest, m, randomId("claim")), ...await address(env,m,session) };
  const applied = isControl(m.kind) ? appliedAccount : m.resource ? published : appliedHead;
  const commands = [statement(env.DB, `UPDATE sync_staging_v2 SET claim=$claim WHERE user_id=$user AND installation_id=$id AND sequence=$seq AND digest=$digest AND claim IS NULL
    AND EXISTS(SELECT 1 FROM sync_installations_v2 WHERE user_id=$user AND installation_id=$id AND last_sequence=$previous AND status='active')`, p)];
  if (mode === "commit") commands.push(statement(env.DB, decision(m, true, !!p.monitor), p), ...(isControl(m.kind) ? controlWrites(env.DB, m, p) : budgetWrites(env.DB, m, p)));
  else commands.push(statement(env.DB, `UPDATE sync_staging_v2 SET decision='${mode === "cancel" ? "cancelled" : "expired"}' WHERE user_id=$user AND installation_id=$id AND claim=$claim${mode === "expire" ? " AND expires_at<=$at" : ""}`, p));
  if (mode === "commit" && competes(m)) {
    commands.push(statement(env.DB, queueTurn(m, newFormat), p), statement(env.DB, releaseTurn(m, applied), p));
  }
  commands.push(...finalize(env.DB, p, applied));
  // Capture keys at the same serialized boundary as the mutation. Reclamation
  // checks fresh references again and cannot turn a committed receipt into failure.
  commands.unshift(statement(env.DB, `SELECT object_key FROM sync_heads_v2 WHERE user_id=$user AND object_key IS NOT NULL
    AND ($kind='keyReset' OR budget_id=$budget)
    UNION SELECT object_key FROM sync_staging_v2 WHERE user_id=$user AND object_key IS NOT NULL
    AND ($kind='keyReset' OR installation_id=$id)`, p));
  const results = await env.DB.batch(commands);
  if (mode === "commit") publication(env,user,results,defer);
  await dispatch(env, results, user, defer);
  await reclaimObjects(env, results[0].results.map(row => (row as { object_key: string }).object_key));
  return mutationState(env, user, id, seq, digest);
}

export async function mutationState(env: Env, user: string, id: string, seq: string, digest: string): Promise<MutationResult> {
  const receipt = await receiptFor(env.DB, user, id, seq, digest);
  if (receipt) return { state: "terminal" as const, receipt };
  const s = await staged(env.DB, user, id);
  if (!s || s.sequence !== seq || s.digest !== digest) throw new ApiError(409, "pending_mutation", "The pending mutation changed. Read the installation receipt.");
  if (s.expires_at <= now() && !s.claim) return finish(env, user, id, seq, digest, "expire");
  const blobReady = !s.object_key || !!await statement(env.DB, "SELECT 1 FROM sync_objects_v2 WHERE object_key=$key AND state='ready'", { key: s.object_key }).first();
  return { state: "prepared" as const, sequence: seq, digest, expiresAt: s.expires_at, blobReady };
}
