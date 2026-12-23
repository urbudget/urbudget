import { ApiError, sha256 } from "../util";

export const MAX_BYTES = 50 * 1024 * 1024;
/** The most a page of saves to a shared budget takes. The apps send a whole copy instead of a longer one. */
export const MAX_PAGE = 256 * 1024;
export const MAX_TOTAL_BYTES = 1024 * 1024 * 1024;
export const MAX_STAGING_BYTES = 200 * 1024 * 1024;
export const MAX_BUDGETS = 50;
export const MAX_INSTALLATIONS = 100;
export const STAGING_MS = 60 * 60_000;
export const RETENTION_MS = 30 * 86_400_000;
export const MAX_COUNTER = 9223372036854775806n;
export type Kind = "convertLegacy" | "create" | "update" | "trash" | "restore" | "purge" | "keySetup" | "keyReset" | "migrateProtocol";
export type Payload = { format: string; sha256: string | null; length: number; meta: string; context: Record<string, unknown> };
export type Resource = {
  uid: string; grant: string; writeRevision: number; roster: number; epoch: number;
  /** A key change: one envelope for each person the owner's device gives the new key to. */
  wraps?: { grant: string; keyId: string; sealed: string }[];
  /** With `wraps`, the member who owns the budget once this lands. */
  successor?: string;
};
export type Manifest = {
  resource?: Resource;
  accountId: string; installationId: string; operationId: string; kind: Kind;
  keyGeneration: string | null; catalogEpoch: string | null;
  writer?: "ordered-1" | "actions-1" | "effects-1"; budgetId?: string; incarnation?: string; expectedVersion?: string; newIncarnation?: string;
  editIds?: string[]; editProofs?: string[]; payload?: Payload; source?: { incarnation: string; version: string; sha256: string | null };
  expectedProtocol?: number; key?: KeyDetails; closeOwned?: string;
};
/**
 * What the server keeps about an account key, none of which opens anything. The key is made from
 * a secret and `salt`. `secret` says that secret is a recovery code the app made ("code");
 * without it, a passphrase someone chose.
 */
export type KeyDetails = { salt: string; check: string; secret?: "code" };
/** A replacement recovery code's copy of the account key: sealed with a key stretched from the code and `salt`. */
export type Recovery = { salt: string; wrapped: string };
export type Head = {
  /** Stable resource ID. Absent on historical events and receipts. Never an access grant. */
  budgetUid?: string;
  budgetId: string; incarnation: string; version: string; keyGeneration: string;
  state: "active" | "trashed" | "purged"; payload: Payload | null;
  updatedSequence: string; updatedAt: string; deletedAt: string | null; retainedUntil: string | null; device: string;
  /** Set on a head moved over from protocol 1: the incarnation and v1 revision it started with. */
  legacy: { incarnation: string; revision: string } | null;
};
export type Receipt = {
  sequence: string; digest: string; operationId: string; kind: Kind;
  outcome: "accepted" | "rejected" | "cancelled" | "expired"; code: string;
  accountId: string; keyGeneration: string | null; catalogEpoch: string; protocol: number;
  /** The version an accepted budget change made. On every such receipt since migration 0027,
   * shared or not, so a client never has to know which kind the budget is by now. */
  acceptedVersion?: string | null;
  /** The head as it was then. Not on a shared budget's receipt: it may outlive the access. */
  budget: Head | null;
};
export const hasBlob = (kind: Kind) => kind === "convertLegacy" || kind === "create" || kind === "update" || kind === "restore";
export const isControl = (kind: Kind) => kind === "keySetup" || kind === "keyReset" || kind === "migrateProtocol";
export const validId = (value: unknown): value is string => typeof value === "string" && /^[A-Za-z0-9_-]{1,128}$/.test(value);
export function counter(value: unknown, name = "counter"): string {
  if (typeof value !== "string" || !/^(0|[1-9][0-9]*)$/.test(value) || BigInt(value) > MAX_COUNTER)
    throw new ApiError(400, "invalid_counter", `${name} must be a non-negative decimal integer string.`);
  return value;
}
export function canonical(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  if (value && typeof value === "object") return `{${Object.keys(value).filter(k => (value as Record<string, unknown>)[k] !== undefined).sort().map(k => `${JSON.stringify(k)}:${canonical((value as Record<string, unknown>)[k])}`).join(",")}}`;
  return JSON.stringify(value);
}
export const manifestDigest = (manifest: unknown) => sha256(canonical(manifest));
const invalid = (message: string): never => { throw new ApiError(400, "invalid_manifest", message); };
function fields(value: unknown, allowed: string[]) {
  return !!value && typeof value === "object" && !Array.isArray(value) && Object.keys(value).every(k => allowed.includes(k));
}
const salt = (value: unknown): value is string => typeof value === "string" && /^[A-Za-z0-9_-]{16,128}$/.test(value);
/** A sealed 32-byte key is 76 bytes; the bound leaves room without admitting anything else. */
export const sealedKey = (value: unknown): value is string => typeof value === "string" && /^[A-Za-z0-9_-]{1,344}$/.test(value);
/** A resource key and, on a hand-over, the new owner and the members they take on. */
const envelope = (value: unknown) => typeof value === "string" && /^[A-Za-z0-9_-]{100,4096}$/.test(value);
export function validRecovery(value: unknown): value is Recovery {
  return fields(value, ["salt", "wrapped"]) && salt((value as Recovery).salt) && sealedKey((value as Recovery).wrapped);
}
function validKey(value: unknown): value is KeyDetails {
  if (!fields(value, ["salt", "check", "secret"])) return false;
  const key = value as KeyDetails;
  return salt(key.salt) && typeof key.check === "string" && !!key.check && key.check.length <= 1024
    && (key.secret === undefined || key.secret === "code");
}
/** Cancellation never interprets or publishes payload/control fields. It only
 * authenticates whose exact immutable manifest is being terminally abandoned. */
export function parseCancellationManifest(value: Record<string, unknown>, account: string, installation: string) {
  if (value.accountId !== account || value.installationId !== installation || !validId(value.operationId) ||
      !["convertLegacy", "create", "update", "trash", "restore", "purge", "keySetup", "keyReset", "migrateProtocol"].includes(value.kind as string))
    invalid("The cancellation identity is invalid.");
  return value;
}
export function parseManifest(value: Record<string, unknown>, account: string, installation: string): Manifest {
  const allowed = new Set(["accountId", "installationId", "operationId", "kind", "keyGeneration", "catalogEpoch", "budgetId", "incarnation", "expectedVersion", "newIncarnation", "payload", "source", "expectedProtocol", "key", "closeOwned", "writer", "editIds", "editProofs", "resource"]);
  if (Object.keys(value).some(k => !allowed.has(k))) invalid("The manifest contains an unsupported field.");
  if (value.accountId !== account || value.installationId !== installation) invalid("The manifest belongs to another account or installation.");
  if (!validId(value.operationId)) invalid("The operation ID is invalid.");
  const kinds: Kind[] = ["convertLegacy", "create", "update", "trash", "restore", "purge", "keySetup", "keyReset", "migrateProtocol"];
  if (!kinds.includes(value.kind as Kind)) invalid("The mutation kind is invalid.");
  if (value.closeOwned !== undefined && (value.kind !== "keyReset" || typeof value.closeOwned !== "string" || value.closeOwned.length > 65536))
    invalid("Invalid shared budget closure.");
  if (value.keyGeneration !== null) counter(value.keyGeneration, "keyGeneration");
  if (value.catalogEpoch !== null && !validId(value.catalogEpoch)) invalid("The catalog epoch is invalid.");
  const m = value as Manifest;
  if (m.writer !== undefined && ((m.writer !== "ordered-1" && m.writer !== "actions-1" && m.writer !== "effects-1") || (m.kind !== "trash" && m.kind !== "purge"))) invalid("Invalid lifecycle writer.");
  const effects = isEffects(m.payload?.context?.writer);
  const r = m.resource;
  if (r !== undefined) {
    if (!fields(r, ["uid","grant","writeRevision","roster","epoch","wraps","successor"]) || !r ||
        !validId(r.uid) || !validId(r.grant) || ![r.roster,r.writeRevision,r.epoch].every(n => Number.isSafeInteger(n) && n >= 0) ||
        !["update","trash","purge","restore"].includes(m.kind) || !(effects || (!hasBlob(m.kind) && m.writer==="effects-1")))
      invalid("Invalid resource scope.");
    if (r.wraps !== undefined) {
      if (m.payload?.context?.writer !== "effects-base-1" || !Array.isArray(r.wraps) || !r.wraps.length || r.wraps.length>8 ||
          new Set(r.wraps.map(w=>w?.grant)).size!==r.wraps.length ||
          !r.wraps.every(w=>fields(w,["grant","keyId","sealed"]) && validId(w.grant) && validId(w.keyId) && envelope(w.sealed)) ||
          (r.successor !== undefined && (!validId(r.successor) || m.kind !== "update" || !r.epoch)) ||
          m.editIds !== undefined || m.editProofs !== undefined) invalid("A key change requires a clean checkpoint and one envelope per reader.");
    } else if (m.kind==="restore" || !r.epoch || r.successor !== undefined) invalid("Missing key transition.");
    // What one member sends, the others' devices have to open: short pages, and never a long run
    // of them. Every app sends a whole copy after version 32, 64 and so on.
    if (m.payload?.context?.writer === "effects-1" && (m.payload.length > MAX_PAGE || BigInt(counter(m.expectedVersion, "expectedVersion")) % 32n === 0n))
      invalid("A shared budget takes short pages, and a whole copy every 32 versions.");
  }
  if (!r?.wraps && effects && m.kind === "update" && !Array.isArray(m.editProofs)) invalid("Resolved writes require individual edit proofs.");
  const update = m.kind === "update" && ["actions-1", "actions-base-1", "effects-1", "effects-base-1"].includes(String(m.payload?.context?.writer));
  if (m.editProofs !== undefined && (!Array.isArray(m.editProofs) || m.editProofs.length !== m.editIds?.length ||
      !m.editProofs.every(p => typeof p === "string" && /^[A-Za-z0-9_-]{43}$/.test(p))))
    invalid("Each edit must have one content proof in delivery order.");
  if ((!r?.wraps && update) || (m.kind === "update" && m.editIds !== undefined)) {
    if (!Array.isArray(m.editIds) || !m.editIds.length || m.editIds.length > 512 ||
        !m.editIds.every(validId) || new Set(m.editIds).size !== m.editIds.length)
      invalid("Each action update requires unique edit IDs in delivery order.");
  } else if (m.editIds !== undefined) invalid("Only budget updates carry edit IDs.");
  if (isControl(m.kind)) {
    if ([m.budgetId, m.payload, m.source, m.incarnation, m.newIncarnation, m.expectedVersion].some(v => v !== undefined)) invalid("Account controls cannot contain budget data.");
    if (m.expectedProtocol !== 1 && m.expectedProtocol !== 2) invalid("Account controls require the expected protocol.");
    if (m.kind === "migrateProtocol" && m.key !== undefined) invalid("Migration preserves the current key details.");
    if (m.kind !== "migrateProtocol" && !validKey(m.key)) invalid("The proposed key details are invalid.");
  } else {
    if (!validId(m.budgetId)) invalid("The budget ID is invalid.");
    if (m.key !== undefined || m.expectedProtocol !== undefined || (m.kind !== "restore" && m.source !== undefined)) invalid("The mutation contains unrelated control data.");
    if (m.keyGeneration === null || m.catalogEpoch === null) invalid("Budget mutations require an unlocked generation and catalog epoch.");
    counter(m.expectedVersion, "expectedVersion");
    if (m.kind !== "create" && m.kind !== "restore" && m.newIncarnation !== undefined) invalid("Only create or restore may establish a new incarnation.");
    if (m.kind === "create") {
      if (m.incarnation !== undefined || m.expectedVersion !== "0" || !validId(m.newIncarnation)) invalid("Create requires version zero and a new incarnation.");
    } else if (!validId(m.incarnation)) invalid("The expected incarnation is required.");
    if (m.kind === "restore" && (!validId(m.newIncarnation) || m.newIncarnation === m.incarnation || !fields(m.source, ["incarnation", "version", "sha256"]) || !m.source || m.source.incarnation !== m.incarnation || m.source.version !== m.expectedVersion || (m.source.sha256 !== null && (typeof m.source.sha256 !== "string" || !/^[a-f0-9]{64}$/.test(m.source.sha256))))) invalid("Restore requires the retained source and a fresh incarnation.");
    if (hasBlob(m.kind)) {
      const p = m.payload;
      if (!fields(p, ["format", "sha256", "length", "meta", "context"]) || !p || p.format !== "v2" || typeof p.sha256 !== "string" || !/^[a-f0-9]{64}$/.test(p.sha256) || !Number.isSafeInteger(p.length) || p.length < 1 || p.length > MAX_BYTES || typeof p.meta !== "string" || p.meta.length > 2048 || !/^[A-Za-z0-9_-]+$/.test(p.meta) || p.meta.length % 4 === 1 || !fields(p.context, ["format", "accountId", "keyGeneration", "budgetId", "incarnation", "operationId", "parentVersion", "writer"]) || Object.values(p.context).some(v => typeof v !== "string")) invalid("The encrypted payload descriptor is invalid.");
      const writer = p?.context.writer;
      if (m.kind === "convertLegacy" && writer !== "effects-base-1")
        invalid("A legacy conversion requires a complete checkpoint.");
      if (writer !== undefined && writer !== "ordered-1" && writer !== "actions-base-1" &&
          writer !== "effects-base-1" && !((writer === "actions-1" || writer === "effects-1") && m.kind === "update")) invalid("Unsupported stream writer.");
      const expected = { ...(writer === undefined ? {} : { writer }), format: "v2", accountId: r ? "resource" : account, keyGeneration: r ? String(r.epoch + (r.wraps ? 1 : 0)) : m.keyGeneration, budgetId: r?.uid ?? m.budgetId, incarnation: m.newIncarnation ?? m.incarnation, operationId: m.operationId, parentVersion: m.expectedVersion };
      if (canonical(p!.context) !== canonical(expected)) invalid("The payload's authenticated context does not match the mutation.");
    } else if (m.payload !== undefined) invalid("This mutation cannot replace content.");
  }
  return m;
}

export function isEffects(writer: unknown) {
  return writer === "effects-1" || writer === "effects-base-1";
}
