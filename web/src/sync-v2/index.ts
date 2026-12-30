import { observe, offer } from "./monitor";
import { importing, sharingReady, qualifiedReader } from "./rollout";
import { canDeliver, guestAccess, sponsoring, decline, claim, readable, visibleHead, unlocked, signedIn, validSession, membership, needsMaintenance, needsUpdate, shareable } from "./resources";
import { MAX_CELLS_BODY, readCells, writeCells } from "./personal";
import { enabled, fastSaves, notify, subscribe } from "./live";
import { Hono, type Context } from "hono";
import { requireUser } from "../auth";
import type { AppEnv } from "../env";
import { refreshGooglePurchases } from "../billing/google";
import { syncActive } from "../sync";
import { ApiError, now, rateLimit, writeQuotaExceeded } from "../util";
import { counter, hasBlob, manifestDigest, parseCancellationManifest, parseManifest, sealedKey, validId, validRecovery, type Head, type Manifest } from "./protocol";
import { reserveUpgrade, upgradeReservations, account, bootstrapAccount, cancelUnprepared, readiness, receiptFor, finish, headJson, installation, mutationState, prepare, register, requireProtocolAccess, requirePublication, staged, statement } from "./repository";
import { uploadCiphertext } from "./upload";

export const syncV2 = new Hono<AppEnv>();
syncV2.use("*", requireUser);
const capable = (c: Context<AppEnv>) => c.req.header("X-Sync-Resources")==="1" ? 1 : 0;
const user = (c: Context<AppEnv>) => c.get("user").id;
const deferDelivery = (c: Context<AppEnv>) => (job: Promise<void>) => c.executionCtx.waitUntil(job);
const reader = (c:Context<AppEnv>) => ({user:user(c),session:c.get("session").id,id:c.req.header("X-Sync-Installation")??"",at:now(),capable:capable(c)});
// Manifests and catalog ID lists are small. Apply the bound to bytes actually
// read, including chunked bodies, before JSON parsing or canonical recursion.
async function jsonBody(request: Request, maximum = 64 * 1024): Promise<Record<string, unknown>> {
  if (Number(request.headers.get("Content-Length")) > maximum) throw new ApiError(413, "too_large", "The sync request is too large.");
  if (!request.body) throw new ApiError(400, "invalid_body", "Provide a JSON object.");
  const reader = request.body.getReader(), decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: false });
  let size = 0, text = "";
  try {
    for (;;) {
      const part = await reader.read(); if (part.done) break;
      size += part.value.byteLength;
      if (size > maximum) throw new ApiError(413, "too_large", "The sync request is too large.");
      text += decoder.decode(part.value, { stream: true });
    }
    text += decoder.decode(); const value: unknown = JSON.parse(text);
    if (value && typeof value === "object" && !Array.isArray(value)) return value as Record<string, unknown>;
  } catch (error) { if (error instanceof ApiError) throw error; }
  finally { await reader.cancel().catch(() => {}); reader.releaseLock(); }
  throw new ApiError(400, "invalid_body", "Provide a JSON object.");
}
function installationId(c: Context<AppEnv>) {
  const id = c.req.header("X-Sync-Installation");
  if (!validId(id)) throw new ApiError(400, "installation_required", "Provide X-Sync-Installation.");
  return id;
}
function digest(value: unknown): string {
  if (typeof value !== "string" || !/^[a-f0-9]{64}$/.test(value)) throw new ApiError(400, "invalid_digest", "Provide the prepared manifest's SHA-256 digest.");
  return value;
}
async function scope(c: Context<AppEnv>) {
  const a = await account(c.env.DB, user(c));
  if (!a || a.protocol !== 2) throw new ApiError(409, "upgrade_required", "Activate sync v2 for this account first.");
  const generation = c.req.query("keyGeneration") ?? c.req.header("X-Sync-Generation");
  const epoch = c.req.query("catalogEpoch") ?? c.req.header("X-Sync-Epoch");
  if (generation !== a.key_generation || epoch !== a.catalog_epoch) throw new ApiError(409, "scope_changed", "The account key or catalog changed. Bootstrap again.", { keyGeneration: a.key_generation, catalogEpoch: a.catalog_epoch });
  return a;
}
syncV2.get("/live", async c => {
  if (!enabled(c.env, user(c))) return c.body(null, 404);
  if (c.get("viaCookie") || c.req.header("Origin") || new URL(c.req.url).search) return c.body(null, 403);
  if (c.req.header("Upgrade")?.toLowerCase() !== "websocket") return c.body(null, 400);
  const id = installationId(c), a = await scope(c);
  await rateLimit(c.env.DB, `sync-live:${user(c)}`, 360, 3600);
  if (!a.key_generation || (await installation(c.env.DB, user(c), id))?.status !== "active") return c.body(null, 403);
  const connection = await subscribe(c.env, { recipient: user(c), installation: id, epoch: a.catalog_epoch,
    generation: a.key_generation, session: c.get("session").id });
  observe(c.env,user(c),[{feature:"live",attempted:true,completed:connection.status===101,
    refused:connection.status!==101}],deferDelivery(c));
  return connection;
});

// Explicit user consent precedes this call. No encrypted object, cursor,
// installation sequence or readable format changes until the normal commit.
syncV2.post("/upgrade/reserve", async c => {
  const id = installationId(c), a = await scope(c);
  const { budgetId, incarnation } = await jsonBody(c.req.raw, 1024);
  if (!capable(c) || !a.key_generation || !validId(budgetId) || !validId(incarnation))
    throw new ApiError(400, "invalid_scope", "A current private budget is required.");
  await rateLimit(c.env.DB, `sync-upgrade:${user(c)}`, 120, 3600);
  await reserveUpgrade(c.env, user(c), id, budgetId, incarnation, a.key_generation, a.catalog_epoch);
  return c.json({accountId:user(c),budgetId,incarnation,keyGeneration:a.key_generation,catalogEpoch:a.catalog_epoch});
});

syncV2.get("/bootstrap", async c => {
  // Clients gate new publication on bootstrap, so renewal verification must run
  // here too. The shared refresh is leased, cached and bounded to three seconds.
  await refreshGooglePurchases(c.env, user(c));
  const a = await bootstrapAccount(c.env.DB, user(c));
  // Recheck either direction. A downgraded installation can bootstrap and
  // crash before it reports its profile. Do not keep its former capability.
  const installation = c.req.header("X-Sync-Installation");
  if (installation) {
    // Through 1.2.0, bootstrap carries capability alone. Only a declared profile
    // can replace the last catalog profile. An explicit malformed one fails closed.
    const described = c.req.header("X-Sync-Platform") !== undefined || c.req.header("X-Sync-Version") !== undefined;
    const profile = described ? ",platform=$platform,app_version=$version" : "";
    const changed = described ? " OR platform IS NOT $platform OR app_version IS NOT $version" : "";
    await statement(c.env.DB, `UPDATE sync_installations_v2 SET updated=$capability${profile}
      WHERE user_id=$user AND installation_id=$id AND status='active' AND cut_off=0
        AND (updated<>$capability${changed})`,
      { user: user(c), id: installation, capability: capable(c), ...(described ? deviceProfile(c) : {}) }).run();
  }
  const moving = await readiness(c.env, user(c), c.req.header("X-Sync-Installation") ?? "");
  const legacy = !a || a.protocol === 1 ? await statement(c.env.DB, "SELECT CAST(generation AS TEXT) AS generation,salt,key_check FROM sync_keys WHERE user_id=$user", { user: user(c) }).first<{ generation: string; salt: string; key_check: string }>() : null;
  const keyGeneration = a?.protocol === 2 ? a.key_generation : legacy?.generation ?? null;
  const active = await syncActive(c.env.DB, user(c));
  const cohort = sponsoring(c.env, user(c));
  const sponsor = cohort && moving.sharing && !!capable(c) && c.env.SYNC_ADMISSIONS_ENABLED === "1";
  // Check guest eligibility in the existing maintenance query. A paid invitee may need
  // to provision a key even if they are outside the cohort for sponsoring a household.
  const sharing = capable(c) ? await statement(c.env.DB,`SELECT
      EXISTS(SELECT 1 FROM sync_readers r JOIN sync_budget_identities i USING(budget_uid)
        WHERE r.user_id=$user AND ${needsMaintenance}) AS maintenance,
      ${active && sponsor ? "0" : guestAccess} AS guest`,
      {user:user(c),promoting:sponsor?1:0,at:now()}).first<{maintenance:number;guest:number}>() : null;
  const guest = sharing ? sharing.guest === 1 : !active && await shareable(c.env.DB, user(c));
  const live = enabled(c.env,user(c)), fast = fastSaves(c.env,user(c));
  const canActivate = legacy ? importing(c.env,user(c)) : c.env.SYNC_V2_ENABLED === "1";
  const paused = c.env.SYNC_V2_PUBLICATION_PAUSED === "1";
  const held = !active ? "plan" : moving.olderReaders ? "older" : !moving.ready ? "unverified" : undefined;
  const eligible = capable(c) && active && !paused;
  const canUpgrade = !!eligible && (moving.onDemand || moving.enabled);
  const canSponsor = !!eligible && sponsor;
  const observations = [
    offer("live",live,c.env.SYNC_LIVE_ENABLED==="1" && !!c.env.SYNC_LIVE),
    offer("fast",fast,c.env.SYNC_FAST_SAVES==="1" && live && c.env.SYNC_LIVE_SHADOW!=="1"),
    offer("private",canUpgrade,!paused && ["budget","updated"].includes(c.env.SYNC_EFFECTS_ENABLED ?? ""),held),
    offer("sharing",canSponsor,!paused && c.env.SYNC_ADMISSIONS_ENABLED==="1" && c.env.SYNC_SHARING_ENABLED==="1",
      held ?? (moving.sharing ? undefined : "unverified")),
  ];
  if (legacy) observations.push(offer("import",canActivate,c.env.SYNC_V2_ENABLED==="1"));
  observe(c.env,user(c),observations,deferDelivery(c));
  return c.json({ prepareRetryAt: a?.blocked_window ? new Date(Date.parse(a.blocked_window)+3600000).toISOString() : null,
    sharingMaintenance: sharing?.maintenance === 1,
    sharingKey: capable(c) ? await statement(c.env.DB,`SELECT key_id AS keyId,public_key AS publicKey,bundle FROM sync_sharing_keys WHERE user_id=$user AND generation=$generation`,{user:user(c),generation:keyGeneration}).first() : null,
    // What this account wrote down about each budget it shares, sealed with its own key.
    trust: capable(c) ? (await statement(c.env.DB,`SELECT budget_uid AS uid,version,sealed FROM sync_personal
      WHERE user_id=$user AND cell='trust' ORDER BY budget_uid`,{user:user(c)}).all()).results : [],
    admissions: c.env.SYNC_ADMISSIONS_ENABLED==="1", sharing: cohort || guest, canSponsor,
    sharedWritesPaused: c.env.SYNC_SHARED_WRITES_PAUSED === "1", budgetIdentities: 1, editReceipts: 1, editProofs: 1,
    // This Worker records the same edit proofs on private v2 snapshots as on
    // effects. Older Workers without that guarantee must never receive them.
    // Old builds must continue sending compatible snapshots. Only a client
    // which understands budgetUpgrades can select a checkpoint on demand.
    budgetUpgrades: canUpgrade && moving.onDemand ? 1 : 0,
    upgradeReservations: capable(c) && a?.protocol === 2
      ? await upgradeReservations(c.env.DB, user(c), a.catalog_epoch) : [],
    olderReaders: moving.olderReaders,
    deviceReports: 1, snapshotEdits: 1, effects: moving.enabled, waitsForUpdates: moving.waits, convertLegacy: moving.enabled && !paused && c.env.SYNC_LEGACY_CONVERSION_ENABLED === "1", live, fastSaves: fast, accountId: user(c), protocol: a?.protocol ?? 1, keyGeneration,
    salt: a?.protocol === 2 ? a.salt : legacy?.salt ?? null, check: a?.protocol === 2 ? a.key_check : legacy?.key_check ?? null,
    // What the key is made from, so a device knows what to ask for: a recovery code the app made
    // ("code") or a passphrase someone chose. `recovery` is a replacement recovery code's copy of the key.
    secret: keyGeneration === null ? null : a?.protocol === 2 && a.key_secret === "code" ? "code" : "passphrase",
    recovery: a?.protocol === 2 && a.recovery_salt && a.recovery_wrapped ? { salt: a.recovery_salt, wrapped: a.recovery_wrapped } : null,
    catalogEpoch: a?.catalog_epoch ?? null, highwater: a?.catalog_sequence ?? "0", minCursor: a?.min_cursor ?? "0",
    entitlement: { active, available: active || guest }, activationEnabled: canActivate, publicationPaused: c.env.SYNC_V2_PUBLICATION_PAUSED === "1" });
});

// A replacement recovery code. A device that holds the key makes a new code and leaves here a
// copy of the key sealed with a key stretched from it, replacing any earlier copy. The key, its
// generation and every budget stay as they are. The server can't tell a right copy from a wrong
// one: a device that later opens it checks the result against `check` before keeping it.
syncV2.put("/recovery", async c => {
  const body = await jsonBody(c.req.raw);
  if (!validRecovery({ salt: body.salt, wrapped: body.wrapped })) throw new ApiError(400, "invalid_recovery", "The recovery details are malformed.");
  await rateLimit(c.env.DB, `sync-v2:recovery:${user(c)}`, 20, 3600);
  const p = { user: user(c), generation: typeof body.keyGeneration === "string" ? body.keyGeneration : "", salt: body.salt as string, wrapped: body.wrapped as string, at: now() };
  const changed = await statement(c.env.DB, `UPDATE sync_accounts_v2 SET recovery_salt=$salt,recovery_wrapped=$wrapped,updated_at=$at
    WHERE user_id=$user AND protocol=2 AND key_generation=$generation`, p).run();
  if (!changed.meta.changes) {
    const a = await account(c.env.DB, user(c));
    if (a?.protocol !== 2 || a.key_generation === null) throw new ApiError(409, "upgrade_required", "Activate sync v2 for this account first.");
    throw new ApiError(409, "sync_key_changed", "Sync was reset on another device. Unlock sync on this device again.");
  }
  return c.json({ ok: true });
});

// Device approval. A device that holds the sync key leaves it here sealed with a one-time code
// from a screen; the new device, given that code by camera or keyboard, collects it once. The
// server sees neither the code nor the key. Both protocols use the same key material, so this
// needs no activation and reads the generation as bootstrap does.
const PAIRING_MS = 5 * 60_000, MAX_PAIRINGS = 3;
function pairingId(c: Context<AppEnv>) {
  const id = c.req.param("id") ?? "";
  if (!/^[a-f0-9]{32}$/.test(id)) throw new ApiError(400, "invalid_pairing", "The pairing ID is invalid.");
  return id;
}
async function keyGeneration(c: Context<AppEnv>) {
  const a = await account(c.env.DB, user(c));
  if (a?.protocol === 2) return a.key_generation;
  return await statement(c.env.DB, "SELECT CAST(generation AS TEXT) AS generation FROM sync_keys WHERE user_id=$user", { user: user(c) }).first<string>("generation");
}
syncV2.put("/pairings/:id", async c => {
  const id = pairingId(c), body = await jsonBody(c.req.raw);
  if (!sealedKey(body.wrapped)) throw new ApiError(400, "invalid_pairing", "The sealed key is malformed.");
  const generation = await keyGeneration(c);
  if (generation === null) throw new ApiError(404, "no_key", "Set up sync on this account first.");
  if (body.keyGeneration !== generation) throw new ApiError(409, "sync_key_changed", "Sync was reset on another device. Unlock sync on this device again.");
  await rateLimit(c.env.DB, `sync-v2:pairing:${user(c)}`, 30, 3600);
  const p = { user: user(c), id, wrapped: body.wrapped, generation, at: now(), expires: new Date(Date.now() + PAIRING_MS).toISOString(), limit: MAX_PAIRINGS };
  await c.env.DB.batch([
    statement(c.env.DB, "DELETE FROM sync_pairings_v2 WHERE user_id=$user AND expires_at<=$at", p),
    statement(c.env.DB, `INSERT INTO sync_pairings_v2(user_id,id,wrapped,key_generation,expires_at)
      SELECT $user,$id,$wrapped,$generation,$expires WHERE (SELECT COUNT(*) FROM sync_pairings_v2 WHERE user_id=$user AND id<>$id AND collected=0)<$limit
      ON CONFLICT(user_id,id) DO UPDATE SET wrapped=excluded.wrapped,key_generation=excluded.key_generation,expires_at=excluded.expires_at,collected=0`, p),
  ]);
  const stored = await statement(c.env.DB, "SELECT expires_at FROM sync_pairings_v2 WHERE user_id=$user AND id=$id AND wrapped=$wrapped", p).first<string>("expires_at");
  if (!stored) throw new ApiError(429, "too_many_pairings", "Too many devices are waiting to be added. Finish or cancel one first.");
  return c.json({ id, expiresAt: stored });
});
// Asked every few seconds by a new device showing its own code, until a device that syncs has
// approved it, and by a device showing an offer, until the new one has collected it: about a
// hundred times each in the five minutes a code lasts.
const pairingAsked = (c: Context<AppEnv>) => rateLimit(c.env.DB, `sync-v2:pairing-fetch:${user(c)}`, 900, 3600);
syncV2.get("/pairings/:id", async c => {
  const id = pairingId(c);
  await pairingAsked(c);
  // Marked taken in one statement: a second device, or a second try, finds nothing. The sealed
  // key is blanked in the same transaction, and the marker stays until the code would have run
  // out, for `/state`.
  const p = { user: user(c), id, at: now() };
  const [taken] = await c.env.DB.batch<{ wrapped: string; key_generation: string }>([
    statement(c.env.DB, "UPDATE sync_pairings_v2 SET collected=1 WHERE user_id=$user AND id=$id AND collected=0 AND expires_at>$at RETURNING wrapped,key_generation", p),
    statement(c.env.DB, "UPDATE sync_pairings_v2 SET wrapped='' WHERE user_id=$user AND id=$id AND collected=1", p),
  ]);
  const row = taken.results[0];
  if (!row) throw new ApiError(404, "pairing_not_found", "That code has expired or was already used. Make a new one on the other device.");
  return c.json({ wrapped: row.wrapped, keyGeneration: row.key_generation });
});
// Whether a sealed key is still waiting, or was collected. Reads only, so the device showing an
// offer can close its screen once the new device has the key, and say so.
syncV2.get("/pairings/:id/state", async c => {
  const id = pairingId(c);
  await pairingAsked(c);
  const row = await statement(c.env.DB, "SELECT collected FROM sync_pairings_v2 WHERE user_id=$user AND id=$id AND expires_at>$at", { user: user(c), id, at: now() }).first<{ collected: number }>();
  return c.json({ waiting: !!row && !row.collected, collected: !!row?.collected });
});
syncV2.delete("/pairings/:id", async c => {
  await statement(c.env.DB, "DELETE FROM sync_pairings_v2 WHERE user_id=$user AND id=$id", { user: user(c), id: pairingId(c) }).run();
  return c.json({ ok: true });
});

// Compatibility evidence for first sharing only. Profile metadata never
// authenticates a session or authorizes a read or write.
function deviceProfile(c: Context<AppEnv>) {
  const platform = c.req.header("X-Sync-Platform") ?? "";
  const version = c.req.header("X-Sync-Version") ?? "";
  if (["android", "ios", "macos", "windows", "linux"].includes(platform)
      && /^\d{1,6}\.\d{1,6}\.\d{1,6}$/.test(version)) return {platform, version};
  return {platform:null, version:null};
}

syncV2.post("/installations", async c => {
  const body = await jsonBody(c.req.raw);
  if (!validId(body.installationId)) throw new ApiError(400, "invalid_installation", "Provide a random installation ID.");
  await rateLimit(c.env.DB, `sync-v2:register:${user(c)}`, 120, 3600);
  const row = await register(c.env, user(c), body.installationId);
  // What the device calls itself, for the account's list of devices. Registering again renames it.
  const device = typeof body.device === "string" ? body.device.trim().slice(0, 64) : "";
  await statement(c.env.DB, `UPDATE sync_installations_v2 SET device=CASE WHEN $device='' THEN device ELSE $device END,last_seen_at=$at,updated=$capable,platform=$platform,app_version=$version
    WHERE user_id=$user AND installation_id=$id AND status='active'`, { user: user(c), id: body.installationId, device, at: now(), capable: capable(c), ...deviceProfile(c) }).run();
  return c.json({ installationId: body.installationId, lastSequence: row.last_sequence, receipt: row.receipt ? JSON.parse(row.receipt) : null });
});
syncV2.get("/installations", async c => {
  const rows = await statement(c.env.DB, `SELECT installation_id AS installationId,status,created_at AS createdAt,last_sequence AS lastSequence,device,last_seen_at AS lastSeenAt,updated,
    platform,app_version AS appVersion,last_synced_at AS lastSyncedAt,
    EXISTS(SELECT 1 FROM sync_staging_v2 s WHERE s.user_id=i.user_id AND s.installation_id=i.installation_id) AS pending
    FROM sync_installations_v2 i WHERE user_id=$user AND status='active' AND cut_off=0 ORDER BY created_at,installation_id`, { user: user(c) }).all();
  return c.json({ installations: rows.results });
});
// Optional completion signal. No mutation sequence, device registration or
// catalog event. A delayed report cannot undo retirement or a key reset.
syncV2.post("/installations/synced", async c => {
  const id = installationId(c), a = await scope(c);
  const profile = deviceProfile(c);
  if (!capable(c) || !profile.platform || !a.key_generation)
    throw new ApiError(400, "invalid_device_report", "Missing sync device information.");
  await statement(c.env.DB, `UPDATE sync_installations_v2 SET last_synced_at=$at,
      confirmed_scope=json_array($platform,$version,$generation,$epoch)
    WHERE user_id=$user AND installation_id=$id AND status='active' AND cut_off=0 AND updated=1
      AND platform=$platform AND app_version=$version
      AND (last_synced_at IS NULL OR last_synced_at<$at OR (last_synced_at=$at AND confirmed_scope IS NULL))
      AND EXISTS (SELECT 1 FROM sync_accounts_v2 WHERE user_id=$user AND protocol=2
        AND key_generation=$generation AND catalog_epoch=$epoch)
      AND NOT EXISTS (SELECT 1 FROM sync_staging_v2 WHERE user_id=$user AND installation_id=$id)`,
    {user:user(c), id, ...profile, generation:a.key_generation, epoch:a.catalog_epoch, at:now()}).run();
  return c.body(null, 204);
});
syncV2.delete("/installations/:id", async c => {
  const id = c.req.param("id");
  if (!validId(id)) throw new ApiError(400, "invalid_installation", "The installation ID is invalid.");
  if (id === c.req.header("X-Sync-Installation"))
    throw new ApiError(409, "current_installation", "Remove this device from another device.");
  await statement(c.env.DB, `UPDATE sync_installations_v2 SET status='retired' WHERE user_id=$user AND installation_id=$id
    AND NOT EXISTS(SELECT 1 FROM sync_staging_v2 WHERE user_id=$user AND installation_id=$id)`, { user: user(c), id }).run();
  const row = await installation(c.env.DB, user(c), id);
  if (!row) throw new ApiError(404, "installation_required", "The installation is not registered.");
  if (row.status !== "retired") throw new ApiError(409, "pending_mutation", "Resolve or cancel the pending mutation before retiring this installation.");
  if (enabled(c.env, user(c))) c.executionCtx.waitUntil(notify(c.env, user(c)));
  return c.json({ installationId: id, status: "retired" });
});
syncV2.get("/installations/:id/receipt", async c => {
  const row = await installation(c.env.DB, user(c), c.req.param("id"));
  if (!row) throw new ApiError(404, "installation_required", "The installation is not registered.");
  const pending = await staged(c.env.DB, user(c), c.req.param("id"));
  if (pending && pending.expires_at <= now()) await finish(c.env, user(c), c.req.param("id"), pending.sequence, pending.digest, "expire");
  const latest = await installation(c.env.DB, user(c), c.req.param("id"));
  const next = await staged(c.env.DB, user(c), c.req.param("id"));
  return c.json({ installationId: c.req.param("id"), lastSequence: latest!.last_sequence, receipt: latest!.receipt ? JSON.parse(latest!.receipt) : null,
    pending: next ? { sequence: next.sequence, digest: next.digest, expiresAt: next.expires_at } : null });
});

// A sync pass asks for the catalog, so that is where a device is seen: noted at most every two
// minutes. A device says whether it holds the account's key (X-Sync-Unlocked): one that asks
// while locked isn't syncing, and one a reset cut off is back in the list only once it has the
// new key. Apps from before that header say neither, and are noted until a reset cuts them off.
async function seen(c: Context<AppEnv>) {
  const id = c.req.header("X-Sync-Installation"), held = c.req.header("X-Sync-Unlocked");
  if (!validId(id) || held === "0") return;
  const identity = { user: user(c), id, capable: capable(c), ...deviceProfile(c),
    generation: c.req.query("keyGeneration") ?? c.req.header("X-Sync-Generation") ?? "",
    epoch: c.req.query("catalogEpoch") ?? c.req.header("X-Sync-Epoch") ?? "" };
  try {
    await statement(c.env.DB, `UPDATE sync_installations_v2 SET last_seen_at=$at,cut_off=0,updated=$capable,
      platform=$platform,app_version=$version,
      confirmed_scope=CASE WHEN $held=1 AND $capable=1 AND ${qualifiedReader("$version")}
        AND confirmed_scope IS NULL AND EXISTS(SELECT 1 FROM sync_accounts_v2
          WHERE user_id=$user AND protocol=2 AND key_generation=$generation AND catalog_epoch=$epoch)
        AND NOT EXISTS(SELECT 1 FROM sync_heads_v2 WHERE user_id=$user AND state='active')
        AND NOT EXISTS(SELECT 1 FROM sync_staging_v2 WHERE user_id=$user AND installation_id=$id)
        THEN json_array($platform,$version,$generation,$epoch,'empty') ELSE confirmed_scope END
      WHERE user_id=$user AND installation_id=$id AND status='active'
      AND CASE WHEN cut_off=1 THEN $held=1 ELSE last_seen_at IS NULL OR last_seen_at<$before OR updated<>$capable
        OR platform IS NOT $platform OR app_version IS NOT $version
        OR (confirmed_scope IS NULL AND $held=1 AND ${qualifiedReader("$version")} AND $capable=1
          AND NOT EXISTS(SELECT 1 FROM sync_heads_v2 WHERE user_id=$user AND state='active')) END`,
      { ...identity, at: now(), held: held === "1" ? 1 : 0, before: new Date(Date.now() - 120_000).toISOString() }).run();
  } catch (error) {
    // Presence is optional. A change in capability or return after a key
    // reset is not. Read the durable registration before skipping a touch.
    if (!writeQuotaExceeded(error)) throw error;
    const unchanged = await statement(c.env.DB, `SELECT 1 FROM sync_installations_v2
      WHERE user_id=$user AND installation_id=$id AND status='active' AND cut_off=0 AND updated=$capable
      AND (confirmed_scope IS NULL OR (platform IS $platform AND app_version IS $version))`, identity).first();
    if (!unchanged) throw error;
  }
}
syncV2.get("/catalog/snapshot", async c => {
  await scope(c);
  await seen(c);
  const result = await statement(c.env.DB, `SELECT catalog_epoch AS epoch,key_generation AS generation,catalog_sequence AS highwater,min_cursor AS minimum,
    (SELECT COALESCE(json_group_array(json(head)),'[]') FROM (SELECT ${visibleHead()} AS head FROM ${readable} WHERE r.user_id=a.user_id AND h.state='active' ORDER BY h.budget_id)) AS heads
    FROM sync_accounts_v2 a WHERE user_id=$user`, { ...reader(c) }).first<{ epoch: string; generation: string; highwater: string; minimum: string; heads: string }>();
  // A reset can occur after scope's preliminary read; report the actual snapshot
  // scope and reject instead of applying rows under an obsolete client key.
  if (result!.epoch !== (c.req.query("catalogEpoch") ?? c.req.header("X-Sync-Epoch"))) throw new ApiError(409, "scope_changed", "Bootstrap after the catalog changed.");
  return c.json({ accountId: user(c), catalogEpoch: result!.epoch, keyGeneration: result!.generation, highwater: result!.highwater, minCursor: result!.minimum, budgets: JSON.parse(result!.heads) as Head[] });
});
syncV2.get("/catalog/changes", async c => {
  const a = await scope(c);
  await seen(c);
  const after = counter(c.req.query("after") ?? "0", "after");
  const through = counter(c.req.query("through") ?? a.catalog_sequence, "through");
  if (BigInt(after) < BigInt(a.min_cursor)) throw new ApiError(410, "cursor_expired", "Fetch a new active snapshot and reconcile known IDs.");
  if (BigInt(through) > BigInt(a.catalog_sequence) || BigInt(through) < BigInt(after)) throw new ApiError(400, "invalid_cursor", "The requested catalog bounds are invalid.");
  const limit = Math.min(100, Math.max(1, Math.floor(Number(c.req.query("limit")) || 100)));
  const rows = await statement(c.env.DB, `SELECT sequence,event,
      CASE WHEN $capable=0 AND json_extract(event,'$.type')='access' THEN (SELECT ${headJson()} FROM sync_heads_v2 h
        WHERE h.user_id=$user AND h.budget_id=json_extract(event,'$.budgetId')) END AS head
    FROM sync_events_v2 WHERE user_id=$user AND epoch=$epoch
    AND CAST(sequence AS INTEGER)>CAST($after AS INTEGER) AND CAST(sequence AS INTEGER)<=CAST($through AS INTEGER)
    ORDER BY CAST(sequence AS INTEGER) LIMIT $limit`, { user: user(c), epoch: a.catalog_epoch, after, through, limit, capable: capable(c) })
    .all<{ sequence: string; event: string; head: string | null }>();
  const latest = await scope(c);
  if (BigInt(after) < BigInt(latest.min_cursor)) throw new ApiError(410, "cursor_expired", "The event journal was compacted while reading. Fetch a new snapshot and reconcile known IDs.");
  if (rows.results.some((row,i)=>BigInt(row.sequence)!==BigInt(after)+BigInt(i+1)) ||
      (rows.results.length<limit && BigInt(after)+BigInt(rows.results.length)!==BigInt(through)))
    throw new ApiError(410,"cursor_expired","Refresh the catalog snapshot.");
  const next = rows.results.length === limit ? rows.results.at(-1)!.sequence : through;
  return c.json({ catalogEpoch: a.catalog_epoch, keyGeneration: a.key_generation, through, cursor: next, hasMore: BigInt(next) < BigInt(through), events: rows.results.flatMap(r => {
    const event = JSON.parse(r.event) as { type: string };
    // An app from before shared budgets stops at an event it doesn't know. A change to one it
    // owns is an ordinary change to it, and the rest it has no use for.
    if (!capable(c) && (event.type === "access" || event.type === "refresh"))
      return r.head ? [{ sequence: r.sequence, type: "budget", head: JSON.parse(r.head) }] : [];
    return [{ sequence: r.sequence, ...event }];
  }) });
});
syncV2.post("/budgets/status", async c => {
  const a = await scope(c), body = await jsonBody(c.req.raw);
  if (!Array.isArray(body.ids) || body.ids.length > 100 || body.ids.some(id => !validId(id))) throw new ApiError(400, "invalid_ids", "Provide at most 100 budget IDs.");
  const ids = [...new Set(body.ids as string[])];
  // Distinguish an actual withdrawal from an invalid credential or missing
  // envelope. A transient key failure must never retire a local download.
  const rows = await statement(c.env.DB, `SELECT q.value AS budget_id,
      CASE WHEN h.budget_id IS NOT NULL AND (r.key_epoch=0 OR CASE WHEN $capable=1 THEN r.sealed IS NOT NULL ELSE r.role='owner' END) THEN ${visibleHead()} END AS head,
      CASE WHEN $capable=1 AND NOT (${signedIn}) THEN 'session'
       WHEN $capable=1 AND r.key_epoch>0 AND r.status='active' AND (r.role='owner' OR h.state='active')
         AND (r.sealed IS NULL OR NOT (${validSession})) THEN 'key' END AS hold
    FROM json_each($ids) q LEFT JOIN sync_access r ON r.user_id=$user AND r.alias=q.value
    LEFT JOIN sync_heads_v2 h ON h.user_id=r.owner_id AND h.budget_id=r.storage_id AND r.status='active'
      AND (r.role='owner' OR h.state='active')
      AND r.epoch=$epoch AND r.generation=$generation`,
    { ...reader(c), ids: JSON.stringify(ids),epoch:a.catalog_epoch,generation:a.key_generation }).all<{ budget_id: string; head: string|null;hold:string|null }>();
  if(rows.results.some(r=>r.hold==="session"))throw new ApiError(409,"access_changed","Refresh the current installation.");

  await scope(c);
  return c.json({ catalogEpoch: a.catalog_epoch, keyGeneration: a.key_generation, budgets: ids.map(id => {
    const row = rows.results.find(r => r.budget_id === id);
    return row?.hold === "key" ? { budgetId: id, hold: "key" } : { budgetId: id, head: JSON.parse(row?.head ?? "null") };
  }) });
});
syncV2.get("/trash", async c => {
  const a = await scope(c);
  const after = c.req.query("after") ?? "";
  const rows = await statement(c.env.DB, `SELECT h.budget_id,${visibleHead()} AS head FROM ${readable} WHERE r.user_id=$user AND h.state='trashed' AND retained_until>$at
    AND budget_id>$after ORDER BY budget_id LIMIT 101`, { ...reader(c), after, at: now() }).all<{ budget_id: string; head: string }>();
  await scope(c);
  const page = rows.results.slice(0, 100);
  return c.json({ catalogEpoch: a.catalog_epoch, budgets: page.map(r => JSON.parse(r.head)), next: rows.results.length > 100 ? page.at(-1)!.budget_id : null });
});
// Resolve a restored journal against one authenticated prefix, even after
// checkpoint rotation. The server stores opaque, account-keyed tags only.
syncV2.post("/budgets/:id/receipts", async c => {
  const a = await scope(c);
  const { ids, incarnation, through } = await jsonBody(c.req.raw);
  if (!validId(incarnation) || !Array.isArray(ids) || !ids.length || ids.length > 512 || !ids.every(validId))
    throw new ApiError(400, "invalid_body", "Invalid receipt lookup.");
  const rows = await statement(c.env.DB, `SELECT e.edit_id AS id, e.version, e.ordinal,
      e.proof
    FROM sync_edit_receipts e JOIN sync_action_receipts p USING(budget_uid,incarnation,operation_id)
    JOIN sync_access r USING(budget_uid)
    JOIN sync_heads_v2 h ON h.user_id=r.owner_id AND h.budget_id=r.storage_id AND h.incarnation=e.incarnation
    WHERE p.actor=$user AND r.user_id=$user AND r.alias=$budget AND r.status='active'  AND e.incarnation=$incarnation
      AND r.generation=$generation AND h.state='active' AND (r.key_epoch=0 OR ($capable=1 AND ${validSession}))
      AND CAST(e.version AS INTEGER)<=CAST($through AS INTEGER)
      AND e.edit_id IN (SELECT value FROM json_each($ids))`,
    { ...reader(c), budget: c.req.param("id"), incarnation, generation: a.key_generation,
      through: counter(through), ids: JSON.stringify(ids) }).all();
  return c.json({ receipts: rows.results });
});

syncV2.get("/budgets/:id/edits/:edit", async c => {
  const a = await scope(c);
  const receipt = await statement(c.env.DB, `SELECT e.edit_id AS id,e.version,e.ordinal,e.operation_id AS operationId,p.digest
    FROM sync_edit_receipts e JOIN sync_action_receipts p USING(budget_uid,incarnation,operation_id)
    JOIN sync_access r USING(budget_uid)
    JOIN sync_heads_v2 h ON h.user_id=r.owner_id AND h.budget_id=r.storage_id AND h.incarnation=e.incarnation
    WHERE p.actor=$user AND r.user_id=$user AND r.alias=$budget AND r.status='active'  AND e.incarnation=$incarnation AND e.edit_id=$edit
      AND r.generation=$generation AND h.state='active' AND (r.key_epoch=0 OR ($capable=1 AND ${validSession}))`,
    { ...reader(c), budget: c.req.param("id"), incarnation: c.req.query("incarnation") ?? "",
      edit: c.req.param("edit"), generation: a.key_generation }).first();
  if (!receipt) throw new ApiError(404, "unknown_edit", "No receipt for this edit.");
  return c.json(receipt);
});

function contentIdentity(raw: string) {
  const value = JSON.parse(raw);
  if (value.access) delete value.access.personal;
  return JSON.stringify(value);
}

syncV2.get("/budgets/:id/content", async c => {
  const a = await scope(c);
  const expected = counter(c.req.query("version"), "version"), incarnation = c.req.query("incarnation");
  const at = c.req.query("at");
  const recovery = c.req.query("recovery") === "1";
  // Resolve the requested version and the caller's *current* access in one
  // snapshot. A private save may have advanced since the catalog response.
  // History, recovery, shared data and streams still require a current head.
  const read = () => statement(c.env.DB, `SELECT h.object_key,${needsUpdate} AS newer,${visibleHead()} AS head,
      s.object_key AS pinned_key,s.payload AS pinned_payload
    FROM ${readable} LEFT JOIN sync_snapshot_reads s ON s.budget_uid=r.budget_uid
      AND s.version=CAST($expected AS INTEGER) AND s.expires_at>unixepoch()
      AND s.incarnation=h.incarnation AND s.generation=r.generation AND h.key_generation=r.generation
      AND r.role='owner' AND r.key_epoch=0 AND h.state='active' AND $snapshot=1
      AND CAST(h.version AS INTEGER)>s.version AND json_extract(h.payload,'$.context.writer') IS NULL
    WHERE r.user_id=$user AND r.alias=$budget AND r.generation=$generation AND r.epoch=$epoch
    AND EXISTS(SELECT 1 FROM sessions WHERE id=$session AND user_id=$user AND expires_at>$at)`,
    { ...reader(c),generation:a.key_generation,epoch:a.catalog_epoch,budget:c.req.param("id"),expected,
      snapshot:at === undefined && !recovery ? 1 : 0 })
    .first<{ object_key: string | null; newer: number; head: string; pinned_key: string | null; pinned_payload: string | null }>();
  const row = await read();
  const head: (Head & {access?: {role: string}}) | null = row ? JSON.parse(row.head) : null;
  if (!head) throw new ApiError(404, "unknown_budget", "The account has no such budget identity.");
  if ((head.version !== expected && !row!.pinned_key) || head.incarnation !== incarnation) throw new ApiError(409, "version_changed", "The budget head changed.", { head });
  if (!row!.object_key || head.state === "purged" || (head.state === "trashed" && (!head.retainedUntil || head.retainedUntil <= now()))) throw new ApiError(410, "gone", "The retained payload is no longer available.", { head });
  if (row!.newer) throw new ApiError(409, "UPDATE_REQUIRED", "Update UrBudget to open this budget.");
  // The current head check above fences concurrent restore and compaction.
  // A reader may walk back only within this authenticated incarnation.
  if (recovery && (at === undefined || head.state !== "active" || head.access?.role !== "owner"))
    throw new ApiError(403, "owner_required", "Only the owner can restore an earlier checkpoint.");
  let key = row!.pinned_key ?? row!.object_key;
  let payload = row!.pinned_payload ? JSON.parse(row!.pinned_payload) : head.payload;
  if (at !== undefined) {
    const page = await statement(c.env.DB, recovery
      ? `SELECT h.object_key,h.payload FROM sync_shared_recovery h JOIN sync_access r USING(budget_uid)
        WHERE r.user_id=$user AND r.owner_id=h.user_id AND r.storage_id=h.budget_id AND r.alias=$budget
          AND r.role='owner' AND r.status='active' AND r.key_epoch=h.key_epoch
          AND h.incarnation=$incarnation AND h.version=$at AND h.expires_at>$now`
      : `SELECT object_key,payload FROM sync_action_history h JOIN sync_access r ON r.owner_id=h.user_id AND r.storage_id=h.budget_id
      WHERE r.user_id=$user AND r.alias=$budget AND r.status='active' AND incarnation=$incarnation AND version=$at`,
      { user: user(c), budget: head.budgetId, incarnation: head.incarnation, at: counter(at, "at"), ...(recovery ? { now: now() } : {}) })
      .first<{object_key: string; payload: string}>();
    if (!page) throw new ApiError(409, "version_changed", "Reload the stream from its latest checkpoint.");
    key = page.object_key;
    payload = JSON.parse(page.payload);
  }
  const object = await c.env.SYNC.get(key);
  await scope(c);
  const latest = await read();
  // Personal cells have an independent cursor. A note advancing it cannot
  // invalidate these bytes. Re-check every other content and access field.
  // A concurrent private save can move the exact file just fetched from
  // current to pinned. Re-resolve the same version after R2, including TTL.
  const pinned = latest?.pinned_key === key && latest.pinned_payload !== null &&
    JSON.parse(latest.head).budgetUid === head.budgetUid &&
    JSON.stringify(JSON.parse(latest.pinned_payload)) === JSON.stringify(payload);
  if (!pinned && (!latest || row!.pinned_key || latest.object_key !== row!.object_key || latest.newer !== row!.newer ||
      (latest.head !== row!.head && contentIdentity(latest.head) !== contentIdentity(row!.head)))) {
    await object?.body?.cancel();
    throw new ApiError(409, "version_changed", "The head changed while reading its payload.");
  }
  if (!object) {
    throw new ApiError(503, "storage_unavailable", "A referenced encrypted payload is temporarily unavailable; the budget has not been deleted.");
  }
  return new Response(object.body, { headers: { "Content-Type": "application/octet-stream", "Content-Length": String(object.size), "Cache-Control": "no-store",
    "X-Sync-Generation": a.key_generation!, "X-Sync-Epoch": a.catalog_epoch, "X-Sync-Incarnation": head.incarnation, "X-Sync-Version": expected,
    "X-Sync-Payload": JSON.stringify(payload) } });
});

syncV2.post("/mutations/:sequence/prepare", async c => {
  const id = installationId(c), seq = counter(c.req.param("sequence"), "sequence");
  const m = parseManifest(await jsonBody(c.req.raw), user(c), id), hash = await manifestDigest(m);
  const old = await receiptFor(c.env.DB, user(c), id, seq, hash);
  if (old) return c.json({ state: "terminal", receipt: old });
  await requireProtocolAccess(c.env, user(c));
  requirePublication(c.env, m.kind);
  await rateLimit(c.env.DB, `sync-v2:prepare:${user(c)}`, 1200, 3600);
  await refreshGooglePurchases(c.env, user(c));
  return c.json(await prepare(c.env, user(c), id, seq, hash, m, c.get("session").id, deferDelivery(c)));
});
syncV2.put("/mutations/:sequence/blob", async c => {
  const id = installationId(c), seq = counter(c.req.param("sequence"), "sequence"), hash = digest(c.req.header("X-Sync-Digest"));
  const old = await receiptFor(c.env.DB, user(c), id, seq, hash);
  if (old) return c.json({ state: "terminal", receipt: old });
  const s = await staged(c.env.DB, user(c), id);
  if (!s || s.sequence !== seq || s.digest !== hash || !s.object_key) throw new ApiError(409, "prepare_required", "Prepare the payload manifest first.");
  if (s.expires_at <= now()) return c.json(await finish(c.env, user(c), id, seq, hash, "expire"));
  const m = JSON.parse(s.manifest) as Manifest;
  if (!hasBlob(m.kind) || !m.payload) throw new ApiError(400, "unexpected_blob", "This mutation has no payload.");
  requirePublication(c.env, m.kind);
  const a = await account(c.env.DB, user(c));
  if (a?.key_generation !== m.keyGeneration || a.catalog_epoch !== m.catalogEpoch) return c.json(await finish(c.env, user(c), id, seq, hash));
  if(m.resource && !await statement(c.env.DB,`SELECT 1 FROM sync_access r WHERE r.user_id=$user AND r.grant_id=$grant
      AND r.budget_uid=$uid AND r.status='active' AND r.write_revision=$write AND r.roster=$roster AND r.key_epoch=$keyEpoch AND ${validSession}`,
      {...reader(c),grant:m.resource.grant,uid:m.resource.uid,write:m.resource.writeRevision,roster:m.resource.roster,keyEpoch:m.resource.epoch}).first())
    return c.json(await finish(c.env,user(c),id,seq,hash,"commit",undefined,c.get("session").id));
  const existing = await statement(c.env.DB, "SELECT state FROM sync_objects_v2 WHERE object_key=$object", { object: s.object_key }).first<{ state: string }>();
  if (existing?.state === "ready") return c.json(await mutationState(c.env, user(c), id, seq, hash));
  if (existing?.state !== "uploading") throw new ApiError(409, "staging_retired", "This staging object is no longer eligible for publication.");
  const length = c.req.header("Content-Length");
  if (length !== undefined && Number(length) !== m.payload.length) throw new ApiError(400, "size_mismatch", "The upload length does not match its immutable manifest.");
  if (!c.req.raw.body) throw new ApiError(400, "empty", "The encrypted payload is missing.");
  await uploadCiphertext(c.env.SYNC, s.object_key, c.req.raw.body, m.payload.length, m.payload.sha256!);
  // Cancellation/reset/expiry while the upload ran prevents adoption. The durable
  // ledger and inventory retain cleanup even if R2 completes after that fence.
  await statement(c.env.DB, `UPDATE sync_objects_v2 SET state='ready' WHERE object_key=$object AND state='uploading' AND expires_at>$at
    AND EXISTS(SELECT 1 FROM sync_staging_v2 WHERE user_id=$user AND installation_id=$id AND sequence=$seq AND digest=$digest AND object_key=$object)`,
    { object: s.object_key, at: now(), user: user(c), id, seq, digest: hash }).run();
  return c.json(await mutationState(c.env, user(c), id, seq, hash));
});
syncV2.post("/mutations/:sequence/commit", async c => {
  const id = installationId(c), seq = counter(c.req.param("sequence"), "sequence"), body = await jsonBody(c.req.raw);
  const hash = digest(body.digest), old = await receiptFor(c.env.DB, user(c), id, seq, hash);
  if (old) return c.json({ state: "terminal", receipt: old });
  const pending = await staged(c.env.DB, user(c), id);
  if (pending?.sequence === seq && pending.digest === hash && hasBlob((JSON.parse(pending.manifest) as Manifest).kind))
    await refreshGooglePurchases(c.env, user(c));
  return c.json(await finish(c.env, user(c), id, seq, hash, "commit", deferDelivery(c), c.get("session").id));
});
syncV2.post("/mutations/:sequence/cancel", async c => {
  const id = installationId(c), seq = counter(c.req.param("sequence"), "sequence"), body = await jsonBody(c.req.raw), hash = digest(body.digest);
  const old = await receiptFor(c.env.DB, user(c), id, seq, hash);
  if (old) return c.json({ state: "terminal", receipt: old });
  if (!await staged(c.env.DB, user(c), id)) {
    if (!body.manifest || typeof body.manifest !== "object" || Array.isArray(body.manifest)) throw new ApiError(400, "manifest_required", "Cancelling an unprepared sequence requires its manifest.");
    const m = parseCancellationManifest(body.manifest as Record<string, unknown>, user(c), id);
    if (await manifestDigest(m) !== hash) throw new ApiError(400, "digest_mismatch", "The cancellation manifest differs.");
    const reserved = await cancelUnprepared(c.env, user(c), id, seq, hash, m);
    if (reserved.state === "terminal") return c.json(reserved);
  }
  return c.json(await finish(c.env, user(c), id, seq, hash, "cancel"));
});

async function caller(c:Context<AppEnv>) {
  const a=await scope(c);
  if (!capable(c)) throw new ApiError(409,"upgrade_required","Resource support required.");
  return {user:user(c),session:c.get("session").id,id:installationId(c),generation:a.key_generation!,epoch:a.catalog_epoch,at:now()};
}

syncV2.post("/sharing/keys",async c=>{
  await rateLimit(c.env.DB,`sync-v2:sharing-keys:${user(c)}`,120,3600);
  const p=await caller(c), b=await jsonBody(c.req.raw);
  const {keyId,publicKey,bundle}=b;
  if (keyId!==undefined) {
    if(!validId(keyId) || typeof publicKey!=="string" || !/^[A-Za-z0-9_-]{43}$/.test(publicKey) ||
      typeof bundle!=="string" || !/^[A-Za-z0-9_-]{120,1024}$/.test(bundle))
      throw new ApiError(400,"invalid_key","Invalid sealed account keys.");
    await statement(c.env.DB,`INSERT INTO sync_sharing_keys(user_id,generation,key_id,public_key,bundle)
      SELECT $user,$generation,$keyId,$publicKey,$bundle WHERE ${unlocked} AND $enabled=1
      ON CONFLICT(user_id) DO NOTHING`,{...p,keyId,publicKey,bundle,enabled:(sponsoring(c.env,p.user) || await shareable(c.env.DB,p.user))?1:0}).run();
  }
  // First-time guests can accept immediately after key setup without a
  // catalog pass. Bind their current registration to the provisioned key.
  // This never grants owner readiness or substitutes for a sync of real data.
  if (keyId !== undefined) await statement(c.env.DB,`UPDATE sync_installations_v2
    SET confirmed_scope=json_array(platform,app_version,$generation,$epoch,'empty')
    WHERE user_id=$user AND installation_id=$id AND updated=1 AND ${qualifiedReader("app_version")}
      AND confirmed_scope IS NULL AND ${unlocked}
      AND EXISTS(SELECT 1 FROM sync_sharing_keys WHERE user_id=$user AND generation=$generation)
      AND NOT EXISTS(SELECT 1 FROM sync_heads_v2 WHERE user_id=$user AND state='active')
      AND NOT EXISTS(SELECT 1 FROM sync_staging_v2 WHERE user_id=$user AND installation_id=$id)`,p).run();
  const key=await statement(c.env.DB,`SELECT key_id AS keyId,public_key AS publicKey,bundle FROM sync_sharing_keys
    WHERE user_id=$user AND generation=$generation AND ${unlocked}`,p).first();
  return c.json({key});
});

syncV2.post("/sharing/membership",async c=>{
  await rateLimit(c.env.DB,`sync-v2:membership:${user(c)}`,240,3600);
  return c.json(await membership(c.env,await caller(c),await jsonBody(c.req.raw),deferDelivery(c)));
});
syncV2.get("/sharing/resources",async c=>{
  const p={...await caller(c),promoting:sponsoring(c.env,user(c)) && c.env.SYNC_ADMISSIONS_ENABLED==="1" ? 1 : 0};
  // Only the management screen needs addresses. Keep them out of sync, feeds and guest responses.
  const people = c.req.query("manage") === "1" ? `,
    CASE WHEN r.role='owner' AND i.key_epoch>0 THEN (
      SELECT json_group_array(json_object('grant',grant_id,'email',email,'role',role,'status',status,
        'expires',expires_at,'offered',i.successor=grant_id))
      FROM (
        SELECT m.grant_id,u.email,m.role,m.status,NULL AS expires_at FROM sync_members m
          JOIN users u ON u.id=m.user_id WHERE m.budget_uid=i.budget_uid
        UNION ALL SELECT grant_id,recipient,role,'invited',expires_at FROM sync_invitations
          WHERE budget_uid=i.budget_uid AND expires_at>$at ORDER BY email
      )
    ) END AS people, i.rotating,i.consent,
    CASE WHEN r.role='owner' AND i.key_epoch>0 THEN (
      SELECT s.grant_id FROM sync_heads_v2 h JOIN sync_action_receipts a ON a.budget_uid=i.budget_uid
        AND a.incarnation=h.incarnation AND a.operation_id=json_extract(h.payload,'$.context.operationId')
        JOIN sync_readers s ON s.budget_uid=i.budget_uid AND s.user_id=a.actor
        WHERE h.user_id=i.user_id AND h.budget_id=i.budget_id
    ) END AS savedBy,
    CASE WHEN r.role='owner' AND i.key_epoch>0 THEN (
      SELECT json_object('version',h.version,'incarnation',h.incarnation,
        'first',CAST(COALESCE((SELECT MIN(CAST(version AS INTEGER)) FROM sync_action_history x
          WHERE x.user_id=i.user_id AND x.budget_id=i.budget_id AND x.incarnation=h.incarnation),CAST(h.version AS INTEGER)) AS TEXT),
        'archive',(SELECT CAST(MIN(CAST(version AS INTEGER)) AS TEXT) FROM sync_shared_recovery x
          WHERE x.budget_uid=i.budget_uid AND x.key_epoch=i.key_epoch AND x.incarnation=h.incarnation AND x.expires_at>$at))
      FROM sync_heads_v2 h WHERE h.user_id=i.user_id AND h.budget_id=i.budget_id AND h.state='active'
    ) END AS recovery,
    (SELECT state FROM sync_heads_v2 WHERE user_id=i.user_id AND budget_id=i.budget_id) AS state` : "";
  const rows=await statement(c.env.DB,`SELECT r.budget_uid AS uid,r.alias AS budgetId,r.grant_id AS grantId,
      r.role,r.status,r.roster,r.write_revision AS writeRevision,r.key_epoch AS epoch,
      (i.key_epoch>0 OR ${sharingReady("$user",false,"$id")}) AND ${needsMaintenance} AS maintenance,
      i.successor=r.grant_id AS offered${people}
    FROM sync_access r JOIN sync_budget_identities i USING(budget_uid)
    WHERE r.user_id=$user AND ${unlocked}`,p).all();
  return c.json({resources:rows.results.map(({people,recovery,...row}) => ({
    ...row, ...(typeof people === "string" && {people:JSON.parse(people)}),
    ...(typeof recovery === "string" && {recovery:JSON.parse(recovery)}),
  })),
    admissions:c.env.SYNC_ADMISSIONS_ENABLED==="1"});
});
// For the owner's devices alone. `proof` shows that a new member's key came with the invitation.
// `keyed` is whether they have the present key. New members are `waiting` while admissions are
// paused: listed, so nobody takes them for someone who left, and not to be given a key yet.
syncV2.get("/sharing/:uid/roster",async c=>{
  const p={...await caller(c),uid:c.req.param("uid"),admissions:c.env.SYNC_ADMISSIONS_ENABLED==="1"?1:0};
  const rows=await statement(c.env.DB,`SELECT r.user_id AS accountId,r.grant_id AS grantId,r.role,
      CASE WHEN r.status='accepted' AND NOT ${canDeliver("$user","r.user_id")} THEN 'waiting' ELSE r.status END AS status,
      r.rotating,r.sealed IS NOT NULL AS keyed,r.key_id AS keyId,r.public_key AS publicKey,r.roster,(SELECT proof FROM sync_members m WHERE m.grant_id=r.grant_id) AS proof,
      (SELECT answered_at FROM sync_members m WHERE m.grant_id=r.grant_id) AS answeredAt,
      (SELECT dated_proof FROM sync_members m WHERE m.grant_id=r.grant_id) AS datedProof,
      CASE WHEN i.consent=1 THEN i.successor END AS successor
      FROM sync_access r JOIN sync_budget_identities i USING(budget_uid)
      WHERE r.budget_uid=$uid AND r.owner_id=$user AND ${unlocked} ORDER BY r.grant_id`,p).all();
  return c.json({readers:rows.results});
});
// The person an invitation was given to says so. Asked for before there is a plan, a key or even
// an account ready to sync, so it needs only the sign-in.
// Show the verified account and intended role before a claim. No address lookup by email.
syncV2.post("/sharing/preview",async c=>{
  await rateLimit(c.env.DB,`sync-v2:preview:${user(c)}`,60,3600);
  const {grant}=await jsonBody(c.req.raw);
  if (!validId(grant)) throw new ApiError(400,"invalid_scope","Invalid invitation.");
  const row=await statement(c.env.DB,`SELECT v.budget_uid AS uid, v.role, u.email,
    k.key_id AS keyId, k.public_key AS publicKey
    FROM sync_invitations v JOIN sync_budget_identities i USING(budget_uid)
    JOIN users u ON u.id=i.user_id JOIN sync_sharing_keys k ON k.user_id=i.user_id
    WHERE v.grant_id=$grant AND v.expires_at>$at AND v.recipient=$email
      AND (v.claimed_by IS NULL OR v.claimed_by=$user)`,
    {grant,at:now(),email:c.get("user").email,user:user(c)}).first();
  if (!row) throw new ApiError(404,"invitation_unavailable","Invitation unavailable.");
  return c.json(row);
});
syncV2.post("/sharing/decline",async c=>{
  await rateLimit(c.env.DB,`sync-v2:decline:${user(c)}`,60,3600);
  return c.json(await decline(c.env,user(c),(await jsonBody(c.req.raw)).grant));
});
syncV2.post("/sharing/claim",async c=>{
  await rateLimit(c.env.DB,`sync-v2:claim:${user(c)}`,60,3600);
  return c.json(await claim(c.env,user(c),(await jsonBody(c.req.raw)).grant));
});
syncV2.post("/sharing/personal",async c=>{
  await rateLimit(c.env.DB,`sync-v2:personal:${user(c)}`,1200,3600);
  return c.json(await writeCells(c.env,await caller(c),await jsonBody(c.req.raw,MAX_CELLS_BODY+64*1024),deferDelivery(c)));
});
syncV2.get("/sharing/personal/:uid",async c=>c.json(await readCells(c.env,await caller(c),c.req.param("uid"),
  Number(counter(c.req.query("after")??"0","after")),c.req.query("from")??"",c.req.query("cell")??"")));
