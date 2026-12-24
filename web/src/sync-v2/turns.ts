import { isEffects, type Manifest } from "./protocol";

// Coordinate retries of ordinary edits only. The server learns no edit data.
// No lease can delay a removal, a key change, a reset or a lifecycle action.
// A legacy upload staged before promotion can still get a stale-parent
// conflict at commit. It cannot write the new stream, so never reserve it.
export const competes = (m: Manifest) =>
  m.kind === "update" && !m.resource?.wraps && isEffects(m.payload?.context.writer);
// The native scheduler can space sustained batches four seconds apart
// when fast saves are disabled. Allow one slow cadence plus its two-second
// quiet period for the next read and prepare, even on mixed client builds.
export const TURN_MS = 4_000 + 2_000;

// Released apps surface every rejected write. The updated publisher can
// queue a rebase. Give an already-reserved legacy save of the same parent
// one short turn, checked inside both prepare and commit. The reservation's
// creation time is immutable: retries and crashes cannot renew this turn.
// No sleeping, new lock or exception to the exact-parent compare-and-swap.
export function yieldToLegacySnapshot(m: Manifest) {
  if (m.kind !== "update" || m.resource || m.payload?.context.writer) return "";
  return ` WHEN EXISTS(SELECT 1 FROM sync_installations_v2
      WHERE user_id=$user AND installation_id=$id AND updated=1)
    AND EXISTS(SELECT 1 FROM sync_staging_v2 peer
      JOIN sync_installations_v2 i USING(user_id,installation_id)
      JOIN sync_objects_v2 o ON o.object_key=peer.object_key
      WHERE peer.user_id=$user AND peer.installation_id<>$id
        AND i.updated=0 AND i.status='active' AND i.cut_off=0
        AND o.state IN ('uploading','ready') AND o.created_at>$turnAfter AND peer.expires_at>$at
        AND json_extract(peer.manifest,'$.kind')='update'
        AND json_extract(peer.manifest,'$.resource') IS NULL
        AND json_extract(peer.manifest,'$.payload.context.writer') IS NULL
        AND json_extract(peer.manifest,'$.budgetId')=$budget
        AND json_extract(peer.manifest,'$.keyGeneration')=$generation
        AND json_extract(peer.manifest,'$.catalogEpoch')=$epoch
        AND json_extract(peer.manifest,'$.incarnation')=$incarnation
        AND json_extract(peer.manifest,'$.expectedVersion')=$version) THEN 'conflict'`;
}

const identity = (m: Manifest) => m.resource
  ? "i.budget_uid=$uid AND i.user_id=$owner AND i.budget_id=$address"
  : "i.user_id=$user AND i.budget_id=$budget AND i.key_epoch=0";

// Bound both branches of the owner/member UNION before joining it. With
// only a correlated join SQLite can materialize readers of every budget.
const readers = (m: Manifest) => `(SELECT * FROM sync_readers WHERE budget_uid=${
  m.resource ? "$uid" : "(SELECT budget_uid FROM sync_budget_identities i WHERE " + identity(m) + ")"
})`;

// After a collision, let the oldest still-authorized writer prepare first.
// This predicate can only defer an otherwise valid prepare. Already prepared
// uploads keep the normal commit checks even if the queue changes in flight.
export function yieldTurn(m: Manifest) {
  return ` WHEN (SELECT t.user_id<>$user OR t.installation_id<>$id
    FROM sync_budget_identities i JOIN sync_update_turns t ON t.budget_uid=i.budget_uid
    JOIN sync_installations_v2 d ON d.user_id=t.user_id AND d.installation_id=t.installation_id
    WHERE ${identity(m)} AND t.incarnation=$incarnation AND t.expires_at>$at
      AND t.key_epoch=i.key_epoch AND t.roster=i.roster AND d.status='active' AND d.cut_off=0
      AND EXISTS (SELECT 1 FROM ${readers(m)} r
        WHERE r.budget_uid=t.budget_uid AND r.user_id=t.user_id AND r.grant_id=t.grant_id
          AND r.status='active' AND r.role IN ('owner','editor') AND r.write_revision=t.write_revision)
    ORDER BY t.ticket LIMIT 1) THEN 'conflict'`;
}

// Both the ticket and the terminal conflict receipt belong to the same D1
// batch. A duplicate delivery cannot move the caller forward or renew a turn.
// Renew while a waiting writer catches up with newer parents. Timing the
// entire queue from its first collision penalizes the slowest participants.
// The renewal threshold starts at least one below the server head. Counting
// up through old parent versions cannot keep an unchanged head reserved.
export function queueTurn(m: Manifest, orderedHead: string) {
  const reset = `expires_at<=$at OR incarnation<>excluded.incarnation OR grant_id<>excluded.grant_id
    OR write_revision<>excluded.write_revision OR key_epoch<>excluded.key_epoch OR roster<>excluded.roster`;
  return `INSERT INTO sync_update_turns
    (budget_uid,incarnation,user_id,installation_id,grant_id,write_revision,key_epoch,roster,parent,expires_at)
    SELECT i.budget_uid,h.incarnation,$user,$id,r.grant_id,r.write_revision,i.key_epoch,i.roster,
      MAX(CAST($version AS INTEGER),CAST(h.version AS INTEGER)-1),$turnUntil
    FROM sync_staging_v2 s JOIN sync_budget_identities i ON ${identity(m)}
    JOIN sync_heads_v2 h ON h.user_id=i.user_id AND h.budget_id=i.budget_id
    JOIN ${readers(m)} r ON r.budget_uid=i.budget_uid AND r.user_id=$user AND r.alias=$budget
    WHERE s.user_id=$user AND s.installation_id=$id AND s.claim=$claim AND s.decision='conflict'
      AND h.incarnation=$incarnation AND h.state='active' AND i.rotating=0 AND (${orderedHead})
      AND CAST($version AS INTEGER)<=CAST(h.version AS INTEGER)
      AND r.status='active' AND r.role IN ('editor','owner')
    ON CONFLICT(budget_uid,user_id,installation_id) DO UPDATE SET
      ticket=CASE WHEN ${reset} THEN excluded.ticket ELSE ticket END,
      incarnation=excluded.incarnation, grant_id=excluded.grant_id,
      write_revision=excluded.write_revision, key_epoch=excluded.key_epoch,
      roster=excluded.roster, parent=excluded.parent, expires_at=excluded.expires_at
    WHERE ${reset} OR parent<CAST($version AS INTEGER)`;
}

export function releaseTurn(m: Manifest, applied: string) {
  return `DELETE FROM sync_update_turns
    WHERE budget_uid=(SELECT budget_uid FROM sync_budget_identities i WHERE ${identity(m)})
      AND (expires_at<=$at OR (user_id=$user AND installation_id=$id AND ${applied}))`;
}
