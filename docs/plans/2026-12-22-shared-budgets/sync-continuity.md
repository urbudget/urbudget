# Sync continuity after Stage 6.8

Local review on 23 December 2026. This change keeps the deployment controls and file conversion disabled as before. No new server or budget schema is required.

## Reconnection and transport

* A rejected live channel stops using its captured credentials. A 401, 403, 404, 409 or close code 4001 schedules HTTP reconciliation. Only a successful catalog pass begun after the challenge, for the same account and login, can clear it. A real HTTP 401 still invalidates that session. Rejections back off up to a minute. A 429 observes a numeric Retry-After for up to one day, defaulting to a minute. Socket state is advisory and resets on process restart.
* Stop invalidates both the waiter and the connect attempt. Internal continuation work wakes immediately. File saves keep their own deadlines. A synchronization pass cannot consume a later save.
* Every authenticated response stays inside the transport until the session is rechecked. A partial body queues work, while malformed JSON, request construction errors and invalid TLS data require attention. A dropped reply leaves the same operation and ciphertext available after restart.

## Recovery boundaries

* The catalog and service validate edit evidence before storing an acceptance. An older malformed local receipt can recover only its proof fields from the same verified outcome and version. A missing reply is resolved before a withdrawn file can be deleted. Removal fences the file immediately. After acknowledgement, only genuinely unsent work creates a recovery copy.
* A configured device vault remains authoritative. With no vault, a locked device closes the file and retains the original plus a durable retry obligation. After unlock, a versioned encrypted recovery record uses the verified account key bound to the account and file. Keep the original key until recovery. Older clients cannot decode this envelope. Vault failures never downgrade to a plaintext copy.
* Draft, recovery, receive and publication reads check the saved SQLite revision and external data version. A stale receive clears its cached base. Viewing a draft leaves the saved import originals intact.

## Local checks

The eleven synthetic continuity cases exercise actual socket rejections, partial delivery, older proof records, interruption, withdrawal and a second unsent edit. Run them with the ordinary local sync QA executable and a pre-change peer built from a7d7c2f1.

```sh
SYNC_QA_CONTINUITY=1 SYNC_QA_ONLY='continuity ' \
SYNC_QA_PREVIOUS="$PREVIOUS_QA" SYNC_QA_LOCAL_BINARY="$CURRENT_QA" \
node web/scripts/sync-v2-instances.mjs --live --sharing --discard-fixture
```

Process termination exercises journal recovery. It cannot qualify sudden power loss, a full disk or an actual device eviction.
