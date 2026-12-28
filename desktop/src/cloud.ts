// The optional urbudget.app account and end-to-end encrypted sync, as the window sees them.
// Rust does the network, the encryption and the database work.
import { engineCall as call } from "./engineCall";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, desktop, type LibrarySnapshot } from "./bridge";
import type { SyncState } from "./useBudget";

export type BudgetSync = {
  id: string;
  name: string;
  state: "synced" | "uploaded" | "downloaded" | "merged" | "cloud_only" | "local_only" | "waiting" | "update_app" | "error" | "recovery" | "trashed" | "purged" | "queued" | "signed_out" | "evicted" | "locked" | "paused" | "subscription_required";
  device: string | null;
  updatedAt: string | null;
  message: string | null;
  /** What a merge decided on its own, such as assignments made on both devices being added together. */
  notes?: string[];
  noticeToken?: string;
};
export type SyncReport = {
  at: string;
  state: "ok" | "signed_out" | "locked" | "subscription_required" | "offline" | "error" | "attention" | "waiting";
  message: string | null;
  budgets: BudgetSync[];
  openChanged: boolean;
  accessChanges?: { id:string; accessRevision:string; canRead:boolean; canWrite:boolean; canManage:boolean }[];
  activeRevision?: string;
  changedBudgets?: { id: string; revision: string }[];
  libraryVersion?: string;
};
export type CloudStatus = {
  /** The signed-in account. */
  email: string | null;
  /** What protects saved secrets (Keychain, Windows encrypted storage), or null when they last until the app closes. */
  credentialStore: string | null;
  sync: {
    unlocked: boolean; last: SyncReport | null; protocol?: number; enabled?: boolean;
    /** The account still syncs on protocol 1 and can move to the new sync (`syncUpgrade`). */
    upgradeAvailable?: boolean;
    /** Moving needs the passphrase: this computer has no saved key that opens the account. */
    upgradeNeedsPassphrase?: boolean;
    /** What the account's key is made from, as far as this computer last heard: a recovery code the app made, or a passphrase someone chose. Null with no key. */
    secret?: "code" | "passphrase" | null;
    /** A replacement recovery code was made for the account. */
    recovery?: boolean;
    /** This computer holds a recovery code nobody has said they saved (`syncRecoveryUnsaved`). */
    recoveryUnsaved?: boolean;
    /** Sync was reset on another device since this computer last synced, and it hasn't been added again. */
    resetElsewhere?: boolean;
  };
  site: string;
  library?: LibrarySnapshot;
};
export type Overview = {
  user: { id: string; email: string; createdAt: string };
  subscription: { status: string; renewsAt: string | null; endsAt: string | null } | null;
  sync: { active: boolean; available?: boolean; household?: boolean; sharing?: number; ownedShares?: string; budgets: number; bytes: number };
};

export const cloud = {
  status: () => call<CloudStatus>("cloud_status"),
  overview: () => call<Overview>("account_overview"),
  /** Emails a sign-in code; configured reviewers use the separately supplied access code. */
  start: (email: string) => call<{ ok: true; devCode?: string; reviewAccess?: boolean }>("account_start", { email }),
  verify: (email: string, code: string) => call<CloudStatus>("account_verify", { email, code }),
  signOut: () => call<CloudStatus>("account_sign_out"),
  deleteAccount: (confirm: string, closeOwned?: string) => call<CloudStatus>("account_delete", { confirm, ...(closeOwned && { closeOwned }) }),
  /** Opens a page of urbudget.app in the browser, signed in when this computer is. */
  open: (next: string) => call<void>("account_open", { next }),
  syncNow: (openClean: boolean, automatic = false) => call<SyncReport>("sync_now", { openClean, automatic }),
  /** Waits for urbudget.app to say there's something new (`wake`), or until it's time to ask again. */
  syncWait: () => call<{ wake: boolean }>("sync_wait"),
  /** Whether the account has a sync key and what it's made from, asked fresh. */
  syncKeyInfo: () => call<SyncKeyInfo>("sync_key_info"),
  /** Turns sync on for an account with no key. The key is made from a recovery code made here, which comes back to be shown. */
  syncSetup: () => call<SyncUnlocked>("sync_setup", { passphrase: null }),
  /** Unlocks sync here with whatever was typed: a code another device shows, the recovery code, or the passphrase. */
  syncUnlock: (secret: string) => call<SyncUnlocked>("sync_unlock", { secret }),
  /** A new key and a new recovery code. The cloud copies made with the old key are deleted. An account still on protocol 1 moves to the new sync with it. */
  syncReset: (closeOwned?: string) => call<SyncUnlocked>("sync_reset", { passphrase: null, ...(closeOwned && { closeOwned }) }),
  /** Where sync is unlocked: another recovery code. What the key was first made from keeps working. */
  syncRecoveryCreate: () => call<{ recoveryCode: string }>("sync_recovery_create"),
  /** The recovery code this computer still holds because nobody has said they saved it. */
  syncRecoveryUnsaved: () => call<{ recoveryCode: string } | null>("sync_recovery_unsaved"),
  syncRecoverySaved: () => call<void>("sync_recovery_saved"),
  /** On a computer that syncs: a one-time code that hands the sync key to another device. */
  syncPairOffer: () => call<PairingCode>("sync_pair_offer"),
  /** What became of the code from `syncPairOffer`: still `waiting`, `collected` by the new device, or neither once it ran out or was taken back. */
  syncPairState: (id: string) => call<{ waiting: boolean; collected: boolean }>("sync_pair_state", { id }),
  /** Takes back a code when its screen closes. */
  syncPairCancel: (id: string) => call<void>("sync_pair_cancel", { id }),
  /** On a computer that doesn't sync yet: a code to show, for a phone that syncs to scan and approve. */
  syncPairRequest: () => call<PairingCode>("sync_pair_request"),
  /** Whether a device that syncs has approved the code from `syncPairRequest`. Sync is unlocked here once it has. */
  syncPairWait: (code: string) => call<{ ready: false } | ({ ready: true } & SyncUnlocked)>("sync_pair_wait", { code }),
  /** Moves the account to the new sync; the passphrase only when `upgradeNeedsPassphrase`. */
  syncUpgrade: (passphrase?: string) => call<{ created: boolean; protocol: 2 }>("sync_upgrade", { passphrase: passphrase || null }),
  /** Adds budgets kept only on this computer to the account, so they start syncing. */
  syncAdd: (ids: string[]) => call<CloudStatus>("sync_enable", { enabled: true, ids }),
  dismissNotes: (id: string, token: string) => call<void>("sync_dismiss_notes", { id, token }),
  syncLock: () => call<void>("sync_lock"),
  /** The devices that sync with the account, this computer first. */
  syncRemoveDevice: (id: string) => call<null>("sync_remove_device", { id }),
  syncDevices: () => call<{ devices: SyncDevice[] }>("sync_devices"),
};

export type SyncKeyInfo = { exists: boolean; secret: "code" | "passphrase" | null; recovery: boolean; protocol: number };
/** Sync was set up, unlocked or reset here. `recoveryCode` when that made a recovery code for the person to keep. */
export type SyncUnlocked = { created: boolean; protocol?: number; recoveryCode?: string };
/** Older installations may only have a contact time, which doesn't confirm sync. */
export type SyncDevice = {
  id: string; name: string | null; addedAt: string; current: boolean;
  lastSeenAt: string | null; lastSyncedAt?: string | null; deviceInfo?: string | null;
  contactNote?: string | null; updateNote?: string | null; pending?: boolean; pendingNote?: string | null;
};
/** A one-time code: its 24 characters, and the same as a QR code's squares row by row ("1" is dark). */
export type PairingCode = { id: string; code: string; qr: { size: number; modules: string }; expiresAt: string };

/**
 * Whether a pass can run. Locked accounts on the new sync still reconcile catalog, receipts and
 * deletion; uploads require the key. An account still on protocol 1 syncs nothing, but a pass
 * where its key is saved says so (the move prompt's message) and finds it moved by another device.
 */
export function syncCanReconcile(status: Pick<CloudStatus, "email" | "sync"> | null | undefined) {
  return !!status?.email && (status.sync.protocol === 2 || status.sync.unlocked);
}

/** Evaluate against the currently displayed identity, which may have switched during sync. */
export function syncInvalidatesActive(report: Pick<SyncReport, "openChanged" | "changedBudgets" | "accessChanges" | "activeRevision">, id: string, revision: string, activeId?: string | null) {
  if (activeId !== undefined && (activeId ?? "") !== id) return true;
  if (report.accessChanges?.some(change => change.id === id)) return true;
  if (report.activeRevision?.startsWith(id + ":") && revision.startsWith(id + ":") && report.activeRevision !== revision) return true;
  return report.changedBudgets !== undefined
    ? report.changedBudgets.some(change => change.id === id && (!change.revision || change.revision !== revision))
    : report.openChanged;
}

/** How often a pass runs while nothing wakes one: every `poll` ms, and on focus once `focus` ms have passed. Saves wake one natively. */
export const SYNC_CADENCE = { poll: 30_000, focus: 5_000 };

/** What sync needs to know about the open budget. */
export type OpenBudget = {
  dirty: () => boolean;
  sync: SyncState;
  operation: string;
  /** Changes with every save. */
  token: string;
  closeUnreadable?: (budgetId: string) => Promise<void>;
  fetchDatabase: (revision?: string) => Promise<void>;
  canAdoptIncoming?: () => boolean;
  budgetId?: string;
};

/**
 * Account and sync state for the whole window. Syncs on start, every few minutes, when
 * the window comes back into focus, and shortly after each save, while signed in with sync
 * unlocked. A downloaded version of the open budget is loaded only when it has no unsaved edits.
 */
export function useCloud(open: OpenBudget) {
  const [status, setStatus] = useState<CloudStatus | null>(null);
  const [syncing, setSyncing] = useState(false);
  const latest = useRef(open);
  latest.current = open;
  const statusRef = useRef(status);
  statusRef.current = status;
  const running = useRef<Promise<SyncReport | null> | null>(null);
  const lastRun = useRef(0);
  // A renderer can temporarily be unsafe even without a persisted editor checkpoint.
  const deferred = useRef<{email: string | null; budget?: string; reload: boolean} | null>(null);

  const refreshTicket = useRef(0);
  const refresh = useCallback(async () => {
    if (!desktop) return null;
    const ticket = ++refreshTicket.current;
    const budgetId = latest.current.budgetId;
    const [next, library] = await Promise.all([cloud.status(), api.library()]);
    if (ticket !== refreshTicket.current) return statusRef.current;
    // Access can end while a form is open. Only close the view if Rust has
    // closed this exact budget. A normal remote edit still waits for the form.
    if (budgetId && latest.current.budgetId === budgetId && library.activeId === null) {
      await latest.current.closeUnreadable?.(budgetId);
    }
    if (ticket !== refreshTicket.current) return statusRef.current;
    next.library = library;
    statusRef.current = next;
    setStatus(next);
    return next;
  }, []);

  const syncNow = useCallback(async (automatic = false): Promise<SyncReport | null> => {
    const current = statusRef.current;
    if (!desktop || !syncCanReconcile(current)) return null;
    if (running.current) return running.current;
    const work = async () => {
      setSyncing(true);
      lastRun.current = Date.now();
      try {
        const o = latest.current;
        const clean = o.canAdoptIncoming?.() ?? (!o.dirty() && o.sync === "saved" && !o.operation);
        const report = await cloud.syncNow(clean, automatic);
        const status = await refresh();
        const now = latest.current;
        if (status?.email !== current?.email) return null;
        const changed = syncInvalidatesActive(report, now.budgetId ?? "", now.token, status?.library?.activeId);
        const waiting = !clean && report.budgets.some(row => row.id === now.budgetId && row.state === "waiting");
        if (changed && (now.canAdoptIncoming?.() ?? !now.dirty())) {
          deferred.current = null;
          // Access and library switches always need a fresh read, even at the same financial revision.
          const sameBudget = status?.library?.activeId === now.budgetId && !!now.budgetId;
          const revision = sameBudget && !report.accessChanges?.some(change => change.id === now.budgetId)
            ? report.changedBudgets?.find(change => change.id === now.budgetId)?.revision
              ?? (report.activeRevision?.startsWith(now.budgetId + ":") ? report.activeRevision : undefined)
            : undefined;
          await now.fetchDatabase(revision);
        } else if (changed || waiting) {
          deferred.current = {email: status?.email ?? null, budget: now.budgetId, reload: changed};
        }
        return report;
      } catch {
        await refresh().catch(() => {});
        return null;
      } finally {
        setSyncing(false);
        running.current = null;
      }
    };
    running.current = work();
    return running.current;
  }, [refresh]);

  useEffect(() => {
    if (!desktop) return;
    void refresh().catch(() => {});
  }, [refresh]);

  // What may be done here goes by the library's open budget (budgetAccess): opening another reads
  // it again, signed in or not, or the budget just opened would stay read-only.
  const openHere = open.budgetId;
  const openThere = status?.library?.activeId;
  useEffect(() => {
    if (!desktop || !openHere || openThere === undefined || openThere === openHere) return;
    void refresh().catch(() => {});
  }, [openHere, openThere, refresh]);

  // Waits for the open budget to load, so the first sync can also bring in its newer version.
  const ready = syncCanReconcile(status);
  useEffect(() => {
    if (!ready) return;
    void syncNow(true);
    const timer = setInterval(() => void syncNow(true), SYNC_CADENCE.poll);
    const focus = () => {
      if (Date.now() - lastRun.current > SYNC_CADENCE.focus) void syncNow(true);
    };
    const libraryChanged = () => void syncNow(true);
    window.addEventListener("urbudget-library-changed", libraryChanged);
    window.addEventListener("focus", focus);
    window.addEventListener("online", focus);
    return () => {
      clearInterval(timer);
      window.removeEventListener("urbudget-library-changed", libraryChanged);
      window.removeEventListener("focus", focus);
      window.removeEventListener("online", focus);
    };
  }, [ready, syncNow]);

  // The native coordinator retains an offered wake until sync actually starts.
  // Renderer reloads and bookkeeping tokens must never schedule a second upload. An account
  // still on protocol 1 has nothing to wake.
  const v2 = status?.sync.protocol === 2;
  useEffect(() => {
    if (!ready || !v2) return;
    let active = true;
    const listen = async () => {
      while (active) {
        try {
          const result = await cloud.syncWait();
          if (!active) return;
          if (result.wake) await syncNow(true);
        } catch {
          await new Promise(resolve => setTimeout(resolve, 2000));
        }
      }
    };
    void listen();
    return () => { active = false; };
  }, [ready, v2, syncNow, status?.email]);

  useEffect(() => {
    const job = deferred.current;
    if (!job || syncing || running.current) return;
    if (job.email !== status?.email || job.budget !== open.budgetId) {
      deferred.current = null;
      return;
    }
    if (!(open.canAdoptIncoming?.() ?? (!open.dirty() && !open.operation && open.sync === "saved"))) return;
    deferred.current = null;
    if (job.reload) void open.fetchDatabase().catch(() => {});
    else void syncNow(true);
  });

  // A save is synced by the native loop; the status here follows it.
  useEffect(() => {
    if (!ready || !open.token) return;
    void refresh().catch(() => {});
  }, [ready, open.token, refresh]);

  return { status, setStatus, refresh, syncNow, syncing, activeBudgetId: open.budgetId, pending: !!status?.library?.entries.some(entry => entry.pending) || open.dirty() || !["saved", "loading"].includes(open.sync) };
}
export type Cloud = Omit<ReturnType<typeof useCloud>, "activeBudgetId" | "pending"> & { activeBudgetId?: string; pending?: boolean };

export const canSync = (overview: Overview | null | undefined) => overview ? overview.sync.available ?? overview.sync.active : null;
