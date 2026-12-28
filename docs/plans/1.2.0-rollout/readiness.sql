-- Schema 0038. Bind $asOf to the snapshot time in UTC, including milliseconds.
-- Run periodically only after checking the cost of full scans. No identifiers leave the query.
-- Neither readiness nor a version string grants permission to share.
WITH active AS (
 SELECT user_id, updated, app_version,
        COALESCE(last_seen_at, created_at) >= strftime('%Y-%m-%dT%H:%M:%fZ',$asOf,'-30 days') AS recent
 FROM sync_installations_v2 WHERE status='active' AND cut_off=0
), legacy AS (
 SELECT user_id FROM sync_keys UNION SELECT user_id FROM sync_budgets
), households AS (
 SELECT user_id, count(*) AS n, sum(updated=1) AS ready,
        sum(recent) AS seen, sum(recent AND updated=1) AS seen_ready
 FROM active GROUP BY user_id
), heads AS (
 SELECT h.state, h.upgrade_scope, h.key_generation, h.incarnation, a.catalog_epoch,
        i.budget_uid, i.key_epoch, json_extract(h.payload,'$.context.writer') AS writer,
        h.object_key, o.state AS object_state
 FROM sync_heads_v2 h LEFT JOIN sync_accounts_v2 a ON h.user_id=a.user_id
 LEFT JOIN sync_budget_identities i ON i.user_id=h.user_id AND i.budget_id=h.budget_id
 LEFT JOIN sync_objects_v2 o ON h.object_key=o.object_key
)
SELECT
 (SELECT count(*) FROM sync_accounts_v2 WHERE protocol=2) AS v2_accounts,
 (SELECT count(*) FROM sync_accounts_v2 a LEFT JOIN households h USING(user_id)
  WHERE a.protocol=2 AND h.n IS NULL) AS v2_without_registrations,
 (SELECT count(*) FROM sync_accounts_v2 a JOIN households h USING(user_id)
  WHERE a.protocol=2 AND h.n=h.ready) AS v2_all_readers,
 (SELECT count(*) FROM legacy l LEFT JOIN sync_accounts_v2 a USING(user_id)
  WHERE coalesce(a.protocol,1)=1) AS legacy_accounts_with_key_or_snapshots,
 (SELECT count(DISTINCT b.user_id) FROM sync_budgets b LEFT JOIN sync_accounts_v2 a USING(user_id)
  WHERE coalesce(a.protocol,1)=1) AS legacy_accounts_with_snapshots,
 (SELECT count(*) FROM active) AS active_registrations,
 (SELECT count(*) FROM active WHERE updated=0) AS unconfirmed,
 (SELECT count(*) FROM active WHERE updated=0 AND NOT recent) AS dormant_unconfirmed,
 (SELECT count(*) FROM active WHERE app_version IS NULL) AS unknown_versions,
 (SELECT count(*) FROM active WHERE recent) AS recent_installations,
 (SELECT count(*) FROM active WHERE recent AND updated=1) AS recent_capable,
 (SELECT count(*) FROM households WHERE seen>1) AS recent_multi,
 (SELECT count(*) FROM households WHERE seen>1 AND seen_ready=seen) AS recent_multi_capable,
 (SELECT count(*) FROM households WHERE n>1) AS all_multi,
 (SELECT count(*) FROM households WHERE n>1 AND ready=n) AS all_multi_capable,
 (SELECT count(*) FROM households WHERE ready<n) AS accounts_waiting,
 (SELECT count(*) FROM households WHERE seen>0 AND seen_ready=seen AND ready<n) AS hidden_by_recent_window,
 (SELECT count(*) FROM active WHERE app_version='1.2.0') AS reports_120,
 (SELECT count(*) FROM heads WHERE budget_uid IS NULL) AS heads_without_identity,
 (SELECT count(*) FROM heads WHERE state='active' AND (object_key IS NULL OR object_state IS NULL)) AS active_missing_ledger_reference,
 (SELECT count(*) FROM heads WHERE state='active' AND writer IN ('effects-1','effects-base-1')) AS promoted_active,
 (SELECT count(*) FROM heads WHERE state='active' AND key_epoch>0) AS shared_active,
 (SELECT count(*) FROM heads WHERE state='active' AND writer IS NULL AND
  upgrade_scope=json_array(key_generation,catalog_epoch,incarnation)) AS pending_grants,
 (SELECT count(*) FROM sync_staging_v2) AS staged,
 (SELECT count(*) FROM sync_staging_v2 WHERE expires_at <= $asOf) AS expired_staging,
 (SELECT count(*) FROM sync_members WHERE status='accepted') AS accepted_members_awaiting_keys,
 (SELECT count(*) FROM sync_members WHERE status='active') AS active_memberships,
 (SELECT count(*) FROM sync_invitations WHERE expires_at > $asOf) AS unexpired_invitations,
 (SELECT count(*) FROM sync_recovery_files) AS recovery_holds;
