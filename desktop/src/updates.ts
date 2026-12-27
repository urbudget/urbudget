// Automatic updates (tauri-plugin-updater). The app looks for a newer version a few seconds
// after it starts and once a day, downloads it in the background, and installs it at a moment
// that interrupts nothing: when UrBudget is closed, or once it has sat unused in the background
// with everything saved, reopening it afterwards. Installing by hand stays available.
// Rust checks the package's signature against the updater key in tauri.conf.json before
// installing it. Microsoft Store copies use Windows' package-update APIs, never the standalone
// installer. A failed channel lookup never enables another updater. Development builds don't
// update at all, so a published version never installs itself over the one being worked on.
import { useCallback, useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { Channel, invoke } from "@tauri-apps/api/core";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { desktop } from "./bridge";
import { errorText } from "./format";
import { msg, t } from "./i18n";
import { os } from "./platform";
import { getPref } from "./prefs";

const FIRST_CHECK = 8_000;
const DAY = 24 * 3600_000;
/** Bound the actual transfer, not only the preceding metadata check. */
// The plugin's timeout covers the whole transfer, including steadily progressing downloads.
export const UPDATE_DOWNLOAD_TIMEOUT = 30 * 60_000;
/** How long UrBudget must sit unused in the background before it updates itself. */
export const IDLE_BEFORE_UPDATE = 15 * 60_000;
export const STORE_IDLE_BEFORE_UPDATE = 2 * 60_000;
export const STORE_RETRY = 10 * 60_000;
type StoreTransfer = { bytes: number; total: number | null; progress: number | null };
/** How long an update that installed itself but left the same version running isn't tried by
 * itself again (installing by hand still can), so a failing install never loops. */
const RETRY_AFTER = 3 * DAY;
const ATTEMPT_KEY = "lb:update-attempt";
export type UpdateChannel = "direct" | "microsoftStore" | "development";
export type StoreInstallStatus = {
  stage: "preparing" | "installing" | "stopping";
  progress: number | null;
};

export type UpdateState = {
  /** A newer version than this one, when the last check found one. */
  // Windows reports package availability, not a reliable target version.
  available: { version: string | null; notes: string } | null;
  /**
   * The update is downloaded and installs without asking: on closing UrBudget (Store copies)
   * or once it sits unused. A Store copy whose owner turned off the Store's automatic updates,
   * or that's on a metered connection, needs their go-ahead instead.
   */
  ready: boolean;
  phase: "idle" | "checking" | "downloading" | "installing";
  /** While downloading: the share received, when the size is known. */
  progress: number | null;
  storeTransfer?: StoreTransfer | null;
  /** A Store operation may be stopping while Windows still holds the saved-budget lock. */
  installStatus: StoreInstallStatus | null;
  /** The last check found nothing newer. */
  current: boolean;
  /** `ready`, and it may install by itself: it isn't one already tried that way from this
   * version without changing it, lately. */
  automatic: boolean;
  /** Installing asks for an administrator's password (a Linux copy installed from the .deb), so
   * this copy's updates always wait for the person and never install by themselves. */
  asksPassword: boolean;
  channel: UpdateChannel | null;
  error: string | null;
};

// Shown as an update's notes, translated where they are shown (UpdateNotice).
const storeNotes = {
  ready: msg("Downloaded from Microsoft Store."),
  consent: msg("An update is available from Microsoft Store. Your budget is saved before Windows downloads and installs it."),
};

/** The update an automatic install last tried, from which version and when (ATTEMPT_KEY). */
type Attempt = { from: string; to: string; at: number };
const lastAttempt = (): Attempt | null => {
  try {
    const attempt = JSON.parse(localStorage.getItem(ATTEMPT_KEY) ?? "null") as Attempt | null;
    return attempt && typeof attempt.from === "string" && typeof attempt.to === "string" ? attempt : null;
  } catch {
    return null;
  }
};
const remember = (attempt: Attempt) => {
  try {
    localStorage.setItem(ATTEMPT_KEY, JSON.stringify(attempt));
  } catch {
    // Not remembered: a failing install could be tried again after the next quiet spell.
  }
};

const STORE_HINT = "lb:store-published";
function newerStoreVersion(installed: string, published: unknown): published is string {
  const stable = /^(?:0|[1-9]\d{0,5})(?:\.(?:0|[1-9]\d{0,5})){2}$/;
  if (!stable.test(installed) || typeof published !== "string" || !stable.test(published)) return false;
  const current = installed.split(".").map(Number);
  for (const [i, part] of published.split(".").map(Number).entries()) {
    if (part !== current[i]) return part > current[i];
  }
  return false;
}

function cachedStoreHint(installed: string) {
  try {
    const value = localStorage.getItem(STORE_HINT);
    if (newerStoreVersion(installed, value)) return value;
    localStorage.removeItem(STORE_HINT);
  } catch { /* Storage is optional. */ }
  return null;
}

export function useUpdates() {
  // The advisory is deliberately outside the installer state machine. Even
  // a stalled Store call cannot hide it or turn it into permission to install.
  const [published, setPublished] = useState<string | null>(null);
  const generation = useRef(0);
  const [state, setState] = useState<UpdateState>({
    available: null,
    ready: false,
    phase: "idle",
    progress: null,
    installStatus: null,
    current: false,
    automatic: false,
    asksPassword: false,
    channel: null,
    error: null,
  });
  const found = useRef<Update | null>(null);
  const downloaded = useRef<Update | null>(null);
  const busy = useRef(false);
  const disposed = useRef(false);
  const lastCheck = useRef(0);
  const retry = useRef<ReturnType<typeof setTimeout> | null>(null);
  const cancelRetry = () => {
    if (retry.current !== null) clearTimeout(retry.current);
    retry.current = null;
  };
  const channel = useRef<UpdateChannel | null>(null);
  const channelRequest = useRef<Promise<UpdateChannel> | null>(null);
  /** Installing asks for a password (`UpdateState.asksPassword`). */
  const asksPassword = useRef(false);
  const storeUpdate = useRef(false);
  /** Windows has the Store update downloaded and installs it without asking. */
  const silentStore = useRef(false);
  /** The version running, once known. */
  const running = useRef<string | null>(null);
  const releaseFound = () => {
    const previous = found.current;
    found.current = null;
    downloaded.current = null;
    if (previous) void previous.close().catch(() => {});
  };
  useEffect(() => {
    disposed.current = false;
    return () => {
      disposed.current = true;
      cancelRetry();
      // Closing a Tauri resource doesn't cancel its cloned native download or installer.
      // A live operation owns it until its finally block runs.
      if (!busy.current) releaseFound();
    };
  }, []);
  useEffect(() => {
    if (desktop)
      void getVersion()
        .then((version) => {
          running.current = version;
          if (!disposed.current && channel.current === "microsoftStore" && !generation.current)
            setPublished(cachedStoreHint(version));
          if (!disposed.current) setState((s) => ({ ...s, automatic: s.ready && allowed() }));
        })
        .catch(() => {});
  }, []);
  /** What the waiting update is called, for remembering an automatic attempt at it. */
  const target = () => found.current?.version ?? (storeUpdate.current ? "store" : null);
  /** Whether the waiting update may install by itself: not when it already did from this version
   * lately, and this version is still running. Never when installing asks for a password. */
  const allowed = () => {
    if (!running.current || asksPassword.current) return false;
    const attempt = lastAttempt();
    return !(attempt && attempt.from === running.current && attempt.to === target() && Date.now() - attempt.at < RETRY_AFTER);
  };
  /** A downloaded Store update that Windows now won't install without asking: it waits for the
   * person, who's asked when they install it. */
  const needsConsent = () => {
    silentStore.current = false;
    setState((s) => ({
      ...s,
      ready: false,
      automatic: false,
      available: s.available && { ...s.available, notes: storeNotes.consent },
    }));
  };
  const identify = useCallback(async () => {
    if (channel.current) return channel.current;
    if (!channelRequest.current) {
      channelRequest.current = invoke<UpdateChannel>("update_channel")
        .then(async (value) => {
          if (!["direct", "microsoftStore", "development"].includes(value))
            throw new Error(
              t("Couldn't identify this app's update channel. Try checking again."),
            );
          // Only a Linux package installs through the system. Not knowing counts as asking.
          if (value === "direct" && os === "linux")
            asksPassword.current = await invoke<boolean>("update_asks_password").catch(() => true);
          channel.current = value;
          if (!disposed.current && value === "microsoftStore" && running.current)
            setPublished(cachedStoreHint(running.current));
          setState((s) => ({ ...s, channel: value, asksPassword: asksPassword.current }));
          return value;
        })
        .finally(() => {
          channelRequest.current = null;
        });
    }
    return channelRequest.current;
  }, []);

  /** Downloads a standalone update, showing its progress; a finished download is kept. */
  const fetchUpdate = useCallback(async (update: Update) => {
    if (downloaded.current === update) return;
    setState((s) => ({ ...s, phase: "downloading", progress: null }));
    let total = 0;
    let received = 0;
    let shown = 0;
    let receiving = true;
    try {
      await update.download((event) => {
        if (!receiving || disposed.current) return;
        if (event.event === "Started") total = event.data.contentLength ?? 0;
        if (event.event !== "Progress" || !total) return;
        received += event.data.chunkLength;
        const share = Math.min(1, received / total);
        if (share - shown >= 0.01 || share === 1) {
          shown = share;
          setState((s) => ({ ...s, progress: share }));
        }
      }, { timeout: UPDATE_DOWNLOAD_TIMEOUT });
      if (!disposed.current) downloaded.current = update;
    } finally {
      receiving = false;
    }
  }, []);

  /**
   * Checks this copy's update provider and downloads what it finds. Offline, a background
   * check changes nothing; a failed background download leaves the update to install by hand.
   */
  const lookup = useCallback(
    async (manual = false, retrying = false): Promise<void> => {
      if (!desktop || disposed.current || busy.current) return;
      busy.current = true;
      cancelRetry();
      lastCheck.current = Date.now();
      if (manual) setState((s) => ({ ...s, phase: "checking", error: null }));
      try {
        const source = await identify();
        if (disposed.current) return;
        if (source === "development") {
          if (manual) setState((s) => ({ ...s, error: t("This is a development build, which doesn't update itself.") }));
          return;
        }
        if (source === "microsoftStore") {
          const request = ++generation.current;
          void Promise.all([running.current ?? getVersion(), invoke<string | null>("microsoft_store_version")])
            .then(([installed, version]) => {
              if (disposed.current || request !== generation.current) return;
              if (version !== null && !newerStoreVersion("0.0.0", version)) return;
              const hint = newerStoreVersion(installed, version) ? version : null;
              setPublished(hint);
              try {
                if (hint) localStorage.setItem(STORE_HINT, hint);
                else localStorage.removeItem(STORE_HINT);
              } catch { /* The current session still shows the hint. */ }
            }).catch(() => { /* Offline or old server. Keep the last confirmed version. */ });
          let eligible = false;
          let receiving = true;
          const onProgress = new Channel<StoreTransfer>();
          onProgress.onmessage = (sample) => {
            if (!receiving || disposed.current || !sample) return;
            eligible = true;
            storeUpdate.current = true;
            silentStore.current = false;
            const progress = sample.progress;
            const fraction = progress !== null && Number.isFinite(progress) ? Math.max(0, Math.min(1, progress)) : null;
            setState(s => ({
              ...s, phase: "downloading", available: { version: null, notes: "" }, ready: false,
              current: false, automatic: false, error: null, storeTransfer: sample, progress: fraction,
            }));
          };
          try {
            // The Store now discovers packages and starts the download in one native call.
            const result = await invoke<string>("download_store_update", {onProgress});
            if (disposed.current) return;
            const available = result === "ready" || result === "consent";
            const ready = result === "ready";
            storeUpdate.current = available;
            silentStore.current = ready;
            setState(s => ({
              ...s, ready, current: !available, automatic: ready && allowed(), error: null,
              available: available ? { version: null, notes: ready ? storeNotes.ready : storeNotes.consent } : null,
            }));
          } catch (e) {
            if (disposed.current) return;
            if (manual || eligible) setState(s => ({
              ...s, error: errorText(e),
              available: eligible ? {version: null, notes: storeNotes.consent} : s.available,
            }));
            // Retry a transport failure once. Never turn a consent result into a silent install.
            if (!retrying && getPref("autoUpdate")) {
              retry.current = setTimeout(() => {
                retry.current = null;
                if (!disposed.current && getPref("autoUpdate") && !silentStore.current) void lookup(false, true);
              }, STORE_RETRY);
            }
          } finally {
            receiving = false;
          }
          return;
        }
        const next = await check({ timeout: 30_000 });
        if (disposed.current) {
          if (next) void next.close().catch(() => {});
          return;
        }
        const previous = found.current;
        found.current = next;
        if (previous && previous !== next)
          void previous.close().catch(() => {});
        setState((s) => ({
          ...s,
          available: next
            ? { version: next.version, notes: next.body?.trim() ?? "" }
            : null,
          ready: !!next && downloaded.current === next,
          automatic: !!next && downloaded.current === next && allowed(),
          current: !next,
          error: null,
        }));
        if (!next) return;
        try {
          await fetchUpdate(next);
          if (found.current === next) setState((s) => ({ ...s, ready: true, automatic: allowed() }));
        } catch (e) {
          // Installing by hand downloads it again.
          if (manual) setState((s) => ({ ...s, error: errorText(e) }));
        }
      } catch (e) {
        if (manual) setState((s) => ({ ...s, error: errorText(e) }));
      } finally {
        busy.current = false;
        if (disposed.current) releaseFound();
        else setState((s) => ({ ...s, phase: "idle", progress: null, storeTransfer: null }));
      }
    },
    [identify, fetchUpdate],
  );

  useEffect(() => {
    if (!desktop) return;
    // Keep retries scheduled even if initial channel identification fails.
    void identify().catch(() => {});
    const first = setTimeout(() => void lookup(), FIRST_CHECK);
    // Hourly, so a computer that slept through the day still checks once it wakes.
    const hourly = setInterval(() => {
      if (Date.now() - lastCheck.current >= DAY) void lookup();
    }, 3600_000);
    const focus = () => {
      if (Date.now() - lastCheck.current >= DAY) void lookup();
    };
    window.addEventListener("focus", focus);
    return () => {
      clearTimeout(first);
      clearInterval(hourly);
      window.removeEventListener("focus", focus);
    };
  }, [identify, lookup]);

  /**
   * Installs the update and reopens UrBudget on the new version. `withSavedBudget` must save
   * and hold the edit lock through installation/restart. Store requests can close the app
   * while downloading, so the entire Windows request runs under that lock. `automatic` when
   * UrBudget does it by itself: it's remembered, and Windows is never asked for permission then,
   * since nobody is there to answer; the update waits for the person instead.
   */
  const install = useCallback(
    async (
      withSavedBudget: (install: () => Promise<void>) => Promise<void>,
      automatic = false,
    ) => {
      const update = found.current;
      const fromStore = channel.current === "microsoftStore";
      const mayAutomaticallyInstall = () =>
        getPref("autoUpdate") && allowed() &&
        (fromStore ? silentStore.current : !!update && downloaded.current === update);
      if (
        disposed.current || busy.current ||
        (automatic && !mayAutomaticallyInstall()) ||
        (fromStore
          ? !storeUpdate.current
          : !update || channel.current !== "direct")
      )
        return;
      busy.current = true;
      cancelRetry();
      let receivingStatus = true;
      let stopping = false;
      const onStatus = new Channel<StoreInstallStatus>();
      onStatus.onmessage = (status) => {
        if (!receivingStatus || disposed.current || !["preparing", "installing", "stopping"].includes(status.stage)) return;
        if (stopping && status.stage !== "stopping") return;
        stopping = status.stage === "stopping";
        const progress = status.progress !== null && Number.isFinite(status.progress)
          ? Math.max(0, Math.min(1, status.progress)) : null;
        setState((s) => ({ ...s, installStatus: { stage: status.stage, progress } }));
      };
      try {
        if (!fromStore && update) await fetchUpdate(update);
        if (disposed.current) return;
        setState((s) => ({
          ...s,
          phase: "installing",
          progress: null,
          installStatus: null,
          error: null,
        }));
        await withSavedBudget(async () => {
          // Saving may take time: a disabled preference or a stale automatic callback must
          // never turn into an install, especially the Store's permission-requesting path.
          if (disposed.current || (automatic && (!mayAutomaticallyInstall() || (fromStore && document.hasFocus())))) return;
          // Saved: from here it's an attempt, whatever comes of it.
          if (automatic && running.current) {
            remember({ from: running.current, to: target() ?? "", at: Date.now() });
            setState((s) => ({ ...s, automatic: false }));
          }
          if (fromStore) {
            // A downloaded update installs without a prompt; otherwise Windows asks first.
            // Either way Windows closes UrBudget to replace it and opens it again.
            let outcome = silentStore.current
              ? await invoke<"installed" | "none" | "consent">("apply_store_update", { relaunch: true, onStatus })
              : null;
            if (outcome === "consent") {
              needsConsent();
              // Nobody to ask: it waits for the person to install it.
              if (automatic) return;
            }
            if (outcome === null || outcome === "consent")
              outcome = (await invoke<boolean>("install_store_update", { onStatus })) ? "installed" : "none";
            if (outcome === "none") {
              storeUpdate.current = false;
              silentStore.current = false;
              setState((s) => ({ ...s, available: null, ready: false, automatic: false, current: true }));
              return;
            }
          } else {
            // Installing uses up the download, even when it fails.
            downloaded.current = null;
            setState((s) => ({ ...s, ready: false, automatic: false }));
            await update!.install();
          }
          await invoke("restart_app");
        });
      } catch (e) {
        // A Store update that didn't install quietly isn't tried quietly again: installing it
        // asks Windows, which says what's wrong.
        if (fromStore && silentStore.current) needsConsent();
        setState((s) => ({ ...s, error: errorText(e) }));
        throw e;
      } finally {
        receivingStatus = false;
        busy.current = false;
        if (disposed.current) releaseFound();
        else setState((s) => ({ ...s, phase: "idle", progress: null, installStatus: null }));
      }
    },
    [fetchUpdate],
  );

  /**
   * For closing the window, after the budget is saved: a Store update Windows has downloaded
   * installs now, without reopening UrBudget. Resolves false when there's nothing to install
   * or Windows wouldn't; the window closes either way.
   */
  const installOnExit = useCallback(async () => {
    if (disposed.current || !getPref("autoUpdate") || !allowed() || channel.current !== "microsoftStore" || !silentStore.current || !storeUpdate.current || busy.current)
      return false;
    busy.current = true;
    try {
      if (running.current) remember({ from: running.current, to: "store", at: Date.now() });
      return (await invoke<string>("apply_store_update", { relaunch: false })) === "installed";
    } catch {
      return false;
    } finally {
      busy.current = false;
    }
  }, []);

  const openStore = useCallback(async () => {
    // Opening the Store starts no installation and remains a way out of a stalled request.
    if (disposed.current) return;
    try {
      await invoke("open_update_store");
    } catch (e) {
      setState((s) => ({ ...s, error: errorText(e) }));
    }
  }, []);

  const storeHint = state.channel === "microsoftStore" && !state.available ? published : null;
  return { ...state, storeHint, current: state.current && !storeHint, check: lookup, install, installOnExit, openStore };
}
export type Updates = ReturnType<typeof useUpdates>;

/** Calls `notify` once with the new version when this launch is the first after an update. */
export function useUpdatedNotice(notify: (version: string) => void) {
  const latest = useRef(notify);
  latest.current = notify;
  useEffect(() => {
    if (!desktop) return;
    void getVersion()
      .then((version) => {
        let previous: string | null = null;
        try {
          previous = localStorage.getItem("lb:version");
          localStorage.setItem("lb:version", version);
        } catch {
          return;
        }
        if (previous && previous !== version) latest.current(version);
      })
      .catch(() => {});
  }, []);
}

/**
 * Installs a downloaded update by itself once UrBudget has sat unused in the background for
 * IDLE_BEFORE_UPDATE and `safe()` says nothing would be lost, so nobody has to remember to
 * update. `install` saves first and reopens the app on the new version.
 */
export function useAutomaticUpdate(ready: boolean, safe: () => boolean, install: () => void, store = false) {
  const lastActive = useRef(Date.now());
  const latest = useRef({ safe, install });
  latest.current = { safe, install };
  useEffect(() => {
    const active = () => {
      lastActive.current = Date.now();
    };
    const events = ["pointerdown", "keydown", "wheel", "focus", ...(store ? ["blur"] : [])];
    for (const name of events) window.addEventListener(name, active, true);
    return () => {
      for (const name of events) window.removeEventListener(name, active, true);
    };
  }, [store]);
  useEffect(() => {
    if (!desktop || !ready) return;
    const timer = setInterval(() => {
      if (document.hasFocus() || Date.now() - lastActive.current < (store ? STORE_IDLE_BEFORE_UPDATE : IDLE_BEFORE_UPDATE)) return;
      if (!latest.current.safe()) return;
      // A failed attempt waits for another quiet spell rather than retrying every minute.
      lastActive.current = Date.now();
      latest.current.install();
    }, store ? 10_000 : 60_000);
    return () => clearInterval(timer);
  }, [ready, store]);
}
