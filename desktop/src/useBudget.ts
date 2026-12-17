import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getPref } from "./prefs";
import { listen } from "@tauri-apps/api/event";
import { produce, setAutoFreeze } from "immer";
import { api, desktop } from "./bridge";
import { diff } from "./patch";
import { needsReview, protectsReconciled, ReviewDeclined, type Approval, type Review, type ReviewAnswer } from "./EditReview";
import { useCalculationDay } from "./useCalculationMonth";
import { shiftMonth } from "./format";
import { msg, t } from "./i18n";
import {
  type Budget,
  type DatabaseStatus,
  type Summary,
  type YnabImportRequest,
  scheduledAhead,
  today,
} from "./types";

// Budgets are plain objects shared with components that are free to read them.
setAutoFreeze(false);

export type SyncState =
  "loading" | "saved" | "pending" | "saving" | "conflict" | "error";
const LEGACY_RECOVERY = "local-budget-recovery-v1";
type Recovery = { budget: Budget; matches: boolean };
const RECOVERY_ERROR = msg(
  "The recovery draft could not be written. Keep this window open until the database save succeeds.",
);
const NOT_SAVED_ON_CLOSE = msg(
  "The window is staying open because changes are not saved. Resolve the database conflict or export your draft first.",
);
/** How long closing waits for Windows to install a Store update before the window goes anyway
 * (the update installs another time). */
const EXIT_UPDATE_WAIT = 2 * 60_000;
/** The operation is already in the draft. Retrying must save it, never apply it again. */
export class AppliedChangeError extends Error {
  constructor(readonly retrySave: () => Promise<void>) {
    super(t("The changes are already applied to your draft but could not be saved. Retry saving or use database status; do not repeat the operation."));
    this.name = "AppliedChangeError";
  }
}
export function useBudget(month: string, editorOpen = false) {
  const [budget, setBudget] = useState<Budget | null>(null);
  // The day as well as the month: a loan minimum can fall due overnight (funding.rs).
  const calculationDay = useCalculationDay();
  const calculationMonth = calculationDay.slice(0, 7);
  const [calculationAttempt, setCalculationAttempt] = useState(0);
  const [calculated, setCalculated] = useState<{ budget: Budget; month: string; asOfMonth: string; attempt: number; summary: Summary } | null>(null);
  const [calculationFailure, setCalculationFailure] = useState<{ budget: Budget; month: string; asOfMonth: string; attempt: number; message: string } | null>(null);
  const sameContext = calculated?.month === month && calculated.asOfMonth === calculationMonth;
  const calculationError = calculationFailure?.budget === budget && calculationFailure?.month === month && calculationFailure.asOfMonth === calculationMonth && calculationFailure.attempt === calculationAttempt
    ? calculationFailure.message : "";
  // Each month's figures for this budget as it stands, so stepping back to one shows it at once,
  // and the months either side are worked out ahead (below): most steps never wait.
  const months = useRef<{ budget: Budget; asOfMonth: string; day: string; attempt: number; figures: Map<string, Summary> } | null>(null);
  const known = (b: Budget | null, m: string) => {
    const kept = months.current;
    return b && kept?.budget === b && kept.asOfMonth === calculationMonth && kept.day === calculationDay && kept.attempt === calculationAttempt
      ? kept.figures.get(m) ?? null : null;
  };
  const summary = calculationError ? null
    : (sameContext && calculated?.budget === budget && calculated.attempt === calculationAttempt ? calculated.summary : null) ?? known(budget, month);
  // App can keep a same-month editor mounted while the replacement is pending, but must
  // make that display inert. A failure or a calendar change hides old figures; another month
  // not worked out yet keeps the last one on screen, as that month (displayMonth), until it is.
  const held = !calculationError && !sameContext && calculated?.asOfMonth === calculationMonth ? calculated : null;
  const displaySummary = !calculationError && sameContext ? calculated.summary : held?.summary ?? null;
  const displayMonth = summary || sameContext ? month : held?.month ?? month;
  const [sync, setSync] = useState<SyncState>("loading");
  const [recoveryReady, setRecoveryReady] = useState(false);
  const [operation, setOperation] = useState("");
  const operationRef = useRef(false);
  /** What `operation` says while it runs, so a review shown meanwhile can hide it and bring it back. */
  const operationLabel = useRef("");
  // Brief 01: an edit waiting on the person's review (EditReview.tsx), and what they answered last.
  const [reviewing, setReviewing] = useState<{ review: Review; answer: (answer: ReviewAnswer) => void } | null>(null);
  /** The last save the person chose not to approve, until the next save starts. */
  const declined = useRef<ReviewDeclined | null>(null);
  /** Review 5: the change declined at its review, kept for its message's Try again, as Android
   * keeps it: an edit waits in Redo, an Undo or Redo where it was. `next` is the history step that
   * makes it again from `here`. The newest only, once, and only while the history hasn't moved. */
  const notSavedChange = useRef<{ id: number; redo: boolean; here: Budget | null; next: Budget } | null>(null);
  const [notSaved, setNotSaved] = useState(0);
  const notSavedCount = useRef(0);
  /** A `travelNow` is running: its caller answers a decline itself. */
  const answered = useRef(false);
  /** The draft an Undo or Redo made, and which: it is saved as history (Store::commit_history). */
  const replaying = useRef<{ budget: Budget; redo: boolean } | null>(null);
  const updateReadyToClose = useRef(false);
  /** Runs after everything is saved when the window closes, such as installing an update. */
  const exitTask = useRef<(() => Promise<unknown>) | null>(null);
  const exitDrain = useRef<(() => Promise<unknown>) | null>(null);
  const drainBeforeExit = async () => {
    if (!exitDrain.current) return;
    let timeout: ReturnType<typeof setTimeout> | undefined;
    try { await Promise.race([exitDrain.current().catch(() => {}), new Promise<void>((resolve) => { timeout = setTimeout(resolve, 3000); })]); }
    finally { clearTimeout(timeout); }
  };
  const [error, setError] = useState("");
  const [metadata, setMetadata] = useState<DatabaseStatus | null>(null);
  const [recovery, setRecovery] = useState<Recovery | null>(null);
  // Edits use structural sharing, so the draft differs from the saved budget
  // exactly when it is a different object. Undo history shares records too.
  const current = useRef<Budget | null>(null);
  const saved = useRef<Budget | null>(null);
  const past = useRef<Budget[]>([]);
  const future = useRef<Budget[]>([]);
  const [history, setHistory] = useState({ undo: false, redo: false });
  const updateHistory = () =>
    setHistory({
      undo: past.current.length > 0,
      redo: future.current.length > 0,
    });
  const rememberHistory = () => {
    if (current.current)
      past.current = [...past.current.slice(-29), current.current];
    future.current = [];
    updateHistory();
  };
  const editing = useRef(editorOpen);
  editing.current = editorOpen;
  const token = useRef("");
  const blocked = useRef(false);
  const pendingRecovery = useRef(false);
  const running = useRef<Promise<boolean> | null>(null);
  // Future-dated transactions already offered to the scheduler this session (see `post`).
  const askedAhead = useRef(new Set<string>());
  // The budget and day posting last entered nothing for (see `post`).
  const enteredNothing = useRef<{ budget: Budget; day: string } | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const dirty = () => !!current.current && current.current !== saved.current;

  /** Sends the draft to Rust, which keeps its recovery copy. */
  const push = (next: Budget) =>
    api
      .push(next)
      .then((r) => {
        if (r.recoveryError) setError(t(RECOVERY_ERROR));
      })
      .catch(() => setError(t(RECOVERY_ERROR)));
  const accept = useCallback((b: Budget | null, status: DatabaseStatus) => {
    past.current = [];
    future.current = [];
    notSavedChange.current = null;
    updateHistory();
    current.current = b;
    saved.current = b;
    token.current = status.token;
    setBudget(b);
    setMetadata(status);
    blocked.current = false;
    setSync("saved");
    setError("");
  }, []);

  /** Shows the review of an edit and waits for the answer. Edits and history wait meanwhile, and
   * the operation's progress dialog gives way to it. */
  const ask = (review: Review) =>
    new Promise<ReviewAnswer>((resolve) => {
      const was = operationRef.current;
      const label = operationLabel.current;
      operationRef.current = true;
      setOperation("");
      setReviewing({
        review,
        answer: (answer) => {
          setReviewing(null);
          operationRef.current = was;
          setOperation(label);
          resolve(answer);
        },
      });
    });
  /** Commits the draft; an edit that needs approval is reviewed and, once approved, committed with
   * the review's key. A review gone stale is shown again. Declined, nothing is saved. */
  const commitReviewed = async (history: boolean) => {
    let approval: Approval | undefined;
    for (let attempt = 0; ; attempt++) {
      try {
        return await (approval || history ? api.commit(token.current, approval, history) : api.commit(token.current));
      } catch (e) {
        if (!needsReview(e) || attempt > 3) throw e;
        const review = await api.editPreview(token.current);
        approval = undefined;
        if (!review.approvals.length) continue;
        const answer = await ask(review);
        if (answer !== "approve") throw new ReviewDeclined(answer);
        approval = { previewKey: review.previewKey };
      }
    }
  };
  /** A change declined at its review is kept: the step `redo` names (Redo for an edit) makes it
   * again from here. Its message, numbered, offers Try again (useNotSavedMessage). */
  const keepDeclined = (redo: boolean) => {
    const next = (redo ? future : past).current.at(-1);
    if (!next || answered.current) return;
    const id = ++notSavedCount.current;
    notSavedChange.current = { id, redo, here: current.current, next };
    setNotSaved(id);
  };
  /** The draft goes back to the saved budget after its review was declined. An Undo or Redo goes
   * back where it was in the history; an edit waits in Redo, to be made (and reviewed) again. */
  const declineDraft = (e: ReviewDeclined) => {
    const kept = current.current;
    const base = saved.current;
    const replay = replaying.current;
    replaying.current = null;
    if (kept && replay?.budget === kept) {
      const from = replay.redo ? future : past,
        to = replay.redo ? past : future;
      to.current.pop();
      from.current.push(kept);
    } else if (kept) {
      const at = base ? past.current.lastIndexOf(base) : -1;
      if (at >= 0) past.current = past.current.slice(0, at);
      future.current = [kept];
    }
    current.current = base;
    setBudget(base);
    if (base) void push(base);
    updateHistory();
    declined.current = e;
    if (kept) keepDeclined(replay?.budget === kept ? replay.redo : true);
    setSync("saved");
    setError("");
  };

  const flush = useCallback(async (): Promise<boolean> => {
    clearTimeout(timer.current);
    if (running.current) return running.current;
    if (blocked.current || pendingRecovery.current) return false;
    declined.current = null;
    const work = async () => {
      try {
        if (!dirty() && current.current) {
          const status = await api.status();
          if (status.token !== token.current)
            throw new Error(
              // The prefix marks a conflict for the catch below; people never see it.
              "CONFLICT: " + t("The database changed. Fetch the saved version before continuing."),
            );
          setMetadata(status);
        }
        while (dirty() && current.current) {
          setSync("saving");
          const snapshot = current.current;
          await api.push(snapshot);
          // An Undo or Redo is put back as it was saved; anything else is checked as a new edit.
          const status = await commitReviewed(replaying.current?.budget === snapshot);
          if (replaying.current?.budget === snapshot) replaying.current = null;
          // Edits made meanwhile were queued behind this save and are already
          // in the draft; the loop saves them next.
          saved.current = snapshot;
          token.current = status.token;
          setMetadata(status);
        }
        setSync("saved");
        setError("");
        return true;
      } catch (e) {
        if (e instanceof ReviewDeclined) {
          declineDraft(e);
          return false;
        }
        const message = String(e);
        blocked.current = message.includes("CONFLICT:");
        setSync(blocked.current ? "conflict" : "error");
        setError(message.replace(/^(Error: )?CONFLICT: /, ""));
        return false;
      }
    };
    running.current = work();
    const result = await running.current;
    running.current = null;
    return result;
  }, []);

  const change = (next: Budget) => {
    current.current = next;
    setBudget(next);
    void push(next);
    if (!blocked.current) {
      setSync("pending");
      clearTimeout(timer.current);
      timer.current = setTimeout(() => void flush(), 400);
    }
  };
  const edit = useCallback(
    (update: (draft: Budget) => void) => {
      if (!current.current || pendingRecovery.current || operationRef.current)
        return;
      const next = produce(current.current, update);
      if (next === current.current) return;
      rememberHistory();
      change(next);
    },
    [flush],
  );
  /** Like `edit`, but not undoable: setup the user didn't do by hand. */
  const settle = useCallback(
    (update: (draft: Budget) => void) => {
      if (!current.current || pendingRecovery.current || operationRef.current) return;
      const next = produce(current.current, update);
      if (next !== current.current) change(next);
    },
    [flush],
  );

  /**
   * An Undo or Redo that could change a protected reconciled entry (F05): its review first, then
   * the save, and only then does the history move. Declined or failed, neither stack moves and
   * the draft stays as it was. "moved", "declined" or "failed".
   */
  const guardedTravel = (redo: boolean) =>
    exclusive(msg("Saving changes…"), async (): Promise<"moved" | "declined"> => {
      const from = redo ? future : past,
        to = redo ? past : future;
      const here = current.current;
      const next = from.current[from.current.length - 1];
      if (!here || !next) return "declined";
      const patch = diff(here, next);
      let review = await api.editPreview(token.current, patch);
      for (let attempt = 0; ; attempt++) {
        let approval: Approval | undefined;
        if (review.approvals.length) {
          const answer = await ask(review);
          if (answer !== "approve") {
            declined.current = new ReviewDeclined(answer);
            keepDeclined(redo);
            return "declined";
          }
          approval = { previewKey: review.previewKey };
        }
        await api.push(next);
        try {
          const status = await api.commit(token.current, approval, true);
          from.current.pop();
          to.current.push(here);
          current.current = next;
          saved.current = next;
          token.current = status.token;
          setBudget(next);
          setMetadata(status);
          updateHistory();
          setSync("saved");
          setError("");
          return "moved";
        } catch (e) {
          await push(here);
          // The budget or the edit changed since the review: reviewed and asked again.
          if (!needsReview(e) || attempt >= 3) throw e;
          review = await api.editPreview(token.current, patch);
        }
      }
    }).catch((e: unknown): "declined" | "failed" => {
      // A draft saved first was declined at its review: nothing moved.
      if (e instanceof ReviewDeclined) return "declined";
      const message = String(e);
      if (message.includes("CONFLICT:")) {
        blocked.current = true;
        setSync("conflict");
      }
      setError(message.replace(/^(Error: )?[A-Z_]{3,}: /, ""));
      return "failed";
    });
  /** Whether Undo (or Redo) can go now: something to go to, and nothing else going on. */
  const canTravel = (redo: boolean) =>
    !!current.current && !pendingRecovery.current && !operationRef.current && !blocked.current &&
    (redo ? future : past).current.length > 0;
  /** Goes a step back in the history, or forward again. Says whether it started: it doesn't while
   * something else is going on, or with nowhere to go. Ordinary steps are immediate; one that
   * could change a protected reconciled entry is reviewed first (guardedTravel). */
  const travel = useCallback(
    (redo = false) => {
      if (!canTravel(redo)) return false;
      const from = redo ? future : past,
        to = redo ? past : future;
      const next = from.current[from.current.length - 1];
      if (protectsReconciled(current.current, next)) {
        void guardedTravel(redo);
        return true;
      }
      from.current.pop();
      to.current.push(current.current!);
      updateHistory();
      replaying.current = { budget: next, redo };
      change(next);
      // Saved at once, as history: a line it brings back is put back as it was.
      void flush();
      return true;
    },
    [flush],
  );
  /** The message's Try again: makes the declined change numbered `id` again, to be reviewed again.
   * Nothing for an older message, once tried, or once the history has moved since. Says whether it
   * started. */
  const tryAgain = useCallback(
    (id: number) => {
      const kept = notSavedChange.current;
      if (kept?.id !== id) return false;
      const from = kept.redo ? future : past;
      if (current.current !== kept.here || from.current.at(-1) !== kept.next) {
        notSavedChange.current = null;
        return false;
      }
      notSavedChange.current = null;
      if (travel(kept.redo)) return true;
      notSavedChange.current = kept;
      return false;
    },
    [travel],
  );
  /** `travel`, finished: "moved" once the step is saved, "declined" when its review was declined,
   * "busy" when it couldn't start, or "failed". */
  const travelNow = async (redo = false): Promise<"moved" | "declined" | "busy" | "failed"> => {
    if (!canTravel(redo)) return "busy";
    const next = (redo ? future : past).current[(redo ? future : past).current.length - 1];
    // Its caller answers a decline itself (an assistant card keeps its Undo): no message of its own.
    answered.current = true;
    try {
      if (protectsReconciled(current.current, next)) return await guardedTravel(redo);
      travel(redo);
      if (await flush()) return "moved";
      return declined.current ? "declined" : "failed";
    } finally {
      answered.current = false;
    }
  };
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      if (
        editing.current ||
        target.closest?.("input,textarea,select,[contenteditable=true]") ||
        !(e.metaKey || e.ctrlKey)
      )
        return;
      if (
        e.key.toLowerCase() === "z" ||
        (e.ctrlKey && e.key.toLowerCase() === "y")
      ) {
        e.preventDefault();
        travel(e.shiftKey || e.key.toLowerCase() === "y");
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [travel]);

  const forgetRecovery = async () => {
    await api.discardRecovery();
    localStorage.removeItem(LEGACY_RECOVERY);
  };
  const fetchDatabase = useCallback(async () => {
    clearTimeout(timer.current);
    if (running.current) await running.current;
    const draftAtStart = current.current;
    try {
      const data = await api.load();
      if (current.current !== draftAtStart) {
        setError(
          t("You made another edit while the database was being fetched. Your edit has been kept; fetch again when ready."),
        );
        void push(current.current!);
        return;
      }
      accept(data.budget, data);
      await forgetRecovery();
      setRecovery(null);
      pendingRecovery.current = false;
    } catch (e) {
      setError(String(e));
      setSync("error");
    }
  }, [accept]);

  /** Background adoption never resolves a recovery choice or discards an editor. */
  const canAdoptIncoming = () => recoveryReady && !pendingRecovery.current && !editing.current && !dirty() && !running.current && !operationRef.current;
  const refreshDatabase = async () => {
    if (!canAdoptIncoming()) return;
    const expected = token.current;
    const data = await api.load();
    if (canAdoptIncoming() && token.current === expected) accept(data.budget, data);
    else if (current.current && dirty()) await push(current.current);
  };

  useEffect(() => {
    if (!desktop) {
      setSync("error");
      setError(
        "Open the desktop app to use the Rust database. Run npm run desktop from the desktop folder.",
      );
      return;
    }
    let cancelled = false;
    void api
      .load()
      .then(async (data) => {
        if (cancelled) return;
        pendingRecovery.current = true;
        accept(data.budget, data);
        try {
          const nativeDraft = await api.recoveryRead();
          if (cancelled) return;
          const raw = localStorage.getItem(LEGACY_RECOVERY);
          const draft =
            nativeDraft ??
            (raw
              ? { budget: (JSON.parse(raw) as Recovery).budget, matches: false }
              : null);
          pendingRecovery.current = !!draft;
          if (draft) setRecovery(draft);
        } catch {
          pendingRecovery.current = false;
          setError(
            t("An unreadable recovery draft was found. The saved database has been loaded."),
          );
        }
        setRecoveryReady(true);
      })
      .catch((e) => {
        if (!cancelled) {
          setError(String(e));
          setSync("error");
        }
      });
    return () => {
      cancelled = true;
    };
  }, [accept]);

  /** Keeps a month's figures for the budget as it stands. */
  const remember = (b: Budget, m: string, asOfMonth: string, attempt: number, s: Summary) => {
    const kept = months.current;
    if (!kept || kept.budget !== b || kept.asOfMonth !== asOfMonth || kept.day !== calculationDay || kept.attempt !== attempt)
      months.current = { budget: b, asOfMonth, day: calculationDay, attempt, figures: new Map([[m, s]]) };
    else kept.figures.set(m, s);
  };

  useEffect(() => {
    if (!budget) return;
    const ready = known(budget, month);
    if (ready) {
      setCalculated({ budget, month, asOfMonth: calculationMonth, attempt: calculationAttempt, summary: ready });
      setCalculationFailure(null);
      return;
    }
    const controller = new AbortController();
    void api
      .calculate(budget, month, { asOfMonth: calculationMonth, asOfDate: calculationDay, signal: controller.signal })
      .then((s) => {
        if (!controller.signal.aborted) {
          remember(budget, month, calculationMonth, calculationAttempt, s);
          setCalculated({ budget, month, asOfMonth: calculationMonth, attempt: calculationAttempt, summary: s });
          setCalculationFailure(null);
        }
      })
      .catch((e) => {
        if (!controller.signal.aborted)
          setCalculationFailure({ budget, month, asOfMonth: calculationMonth, attempt: calculationAttempt, message: String(e) });
      });
    return () => {
      controller.abort();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `known` reads the kept months for these.
  }, [budget, month, calculationDay, calculationAttempt]);

  // Once a month is on screen, the months either side are worked out ahead, one after the other,
  // so the arrows step at once. A step or an edit before they're done drops what's left.
  useEffect(() => {
    if (!budget || !summary) return;
    const controller = new AbortController();
    void (async () => {
      for (const m of [shiftMonth(month, 1), shiftMonth(month, -1)]) {
        if (controller.signal.aborted) return;
        if (known(budget, m)) continue;
        try {
          const s = await api.calculate(budget, m, { asOfMonth: calculationMonth, asOfDate: calculationDay, signal: controller.signal });
          if (!controller.signal.aborted) remember(budget, m, calculationMonth, calculationAttempt, s);
        } catch {
          return;
        }
      }
    })();
    return () => controller.abort();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- runs once a month's figures are in.
  }, [budget, month, calculationDay, calculationAttempt, !!summary]);

  useEffect(() => {
    if (!desktop) return;
    const check = async () => {
      if (
        !current.current ||
        running.current ||
        pendingRecovery.current ||
        operationRef.current
      )
        return;
      try {
        const expected = token.current;
        const status = await api.status();
        // A save/import can start while the status request is in flight. Adopting
        // another writer's token here would let its old snapshot save over that
        // writer without the conflict check noticing.
        if (running.current || operationRef.current || pendingRecovery.current || expected !== token.current) return;
        if (status.token !== token.current) {
          if (dirty() || editing.current) {
            blocked.current = true;
            clearTimeout(timer.current);
            setSync("conflict");
            setError(
              t("The database changed while you were editing. Export your draft, or fetch the saved version."),
            );
          } else {
            const data = await api.load();
            if (
              !dirty() &&
              !editing.current &&
              !running.current &&
              !operationRef.current &&
              !pendingRecovery.current &&
              expected === token.current
            )
              accept(data.budget, data);
            else if (current.current) void push(current.current);
          }
        }
      } catch (e) {
        setError(String(e));
        setSync("error");
      }
    };
    const interval = setInterval(() => void check(), 3000);
    window.addEventListener("focus", check);
    return () => {
      clearInterval(interval);
      window.removeEventListener("focus", check);
    };
  }, [accept]);

  /** The on-close backup, when it's turned on. The native store applies the saved retention
   * policy whenever it creates a backup; a failed one never keeps the window open. */
  const backupOnClose = async () => {
    if (!getPref("backupOnClose")) return;
    try {
      await api.backup();
    } catch {
      // Best effort: saving is what closing needs.
    }
  };
  /** What quitting needs first, for closing the window or installing an update: everything
   * saved, then the on-close backup. False when the changes can't be saved. */
  const prepareExit = useCallback(async (): Promise<boolean> => {
    if (operationRef.current || !(await flush())) return false;
    await backupOnClose();
    await drainBeforeExit();
    return true;
  }, [flush]);

  useEffect(() => {
    if (!desktop) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void getCurrentWindow()
      .onCloseRequested(async (event) => {
        // An installer may close the app after saving. Edits remain locked, so
        // don't veto that shutdown or start a second backup during deployment.
        if (updateReadyToClose.current) return;
        if (operationRef.current) {
          event.preventDefault();
          return;
        }
        // An update waiting to install on close, unless a recovery draft is waiting too.
        const task = pendingRecovery.current ? null : exitTask.current;
        if (task) {
          event.preventDefault();
          // As installing by hand does, it holds the edit lock from the save until the window
          // goes, so nothing changes after it's saved, and Windows (or a second close) may end
          // the app only while it's held. Closing never waits long on the update, nor on its failing.
          let saved = false;
          try {
            await exclusive(msg("Installing the update…"), async () => {
              saved = true;
              await backupOnClose();
              await drainBeforeExit();
              updateReadyToClose.current = true;
              await Promise.race([task().catch(() => {}), new Promise((done) => setTimeout(done, EXIT_UPDATE_WAIT))]);
              await getCurrentWindow().destroy();
            });
          } catch {
            if (!saved) setError(t(NOT_SAVED_ON_CLOSE));
          } finally {
            updateReadyToClose.current = false;
          }
          return;
        }
        if (exitDrain.current || pendingRecovery.current || dirty() || running.current || getPref("backupOnClose")) {
          event.preventDefault();
          if (await prepareExit()) await getCurrentWindow().destroy();
          else setError(t(NOT_SAVED_ON_CLOSE));
        }
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      });
    const key = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === "s") {
        e.preventDefault();
        void flush();
      }
    };
    window.addEventListener("keydown", key);
    return () => {
      disposed = true;
      unlisten?.();
      window.removeEventListener("keydown", key);
    };
  }, [flush, prepareExit]);

  const exclusive = async <T>(
    label: string,
    work: () => Promise<T>,
  ): Promise<T> => {
    if (operationRef.current || pendingRecovery.current)
      throw new Error(t("Finish the current operation or recovery first."));
    operationRef.current = true;
    operationLabel.current = label;
    setOperation(label);
    try {
      if (!(await flush()))
        throw declined.current ?? new Error(t("Resolve unsaved changes before continuing."));
      return await work();
    } finally {
      operationRef.current = false;
      operationLabel.current = "";
      setOperation("");
    }
  };
  const importYnab = (request: YnabImportRequest) =>
    exclusive(msg("Importing from YNAB…"), async () => {
      const unlisten = await listen<string>("ynab-import-progress", (e) =>
        setOperation(e.payload),
      );
      try {
        const result = await api.syncYnab(request, token.current);
        if (result.reviewId) return result;
        accept(result.snapshot.budget, result.snapshot);
        await forgetRecovery();
        return result;
      } finally {
        unlisten();
      }
    });
  const acceptYnab = (reviewId: string) =>
    exclusive(msg("Saving the import…"), async () => {
      const result = await api.acceptYnab(reviewId, token.current);
      if (result.reviewId) return result;
      accept(result.snapshot.budget, result.snapshot);
      await forgetRecovery();
      return result;
    });
  const resolveYnab = (reviewId: string, choices: Record<string, string>) =>
    exclusive(msg("Applying reviewed import…"), async () => {
      const result = await api.resolveYnab(reviewId, choices, token.current);
      accept(result.snapshot.budget, result.snapshot);
      await forgetRecovery();
      return result;
    });
  const restoreBackup = (budget: Budget) =>
    exclusive(msg("Restoring backup…"), async () => {
      const snapshot = await api.restoreBackup(budget, token.current);
      accept(snapshot.budget, snapshot);
      await forgetRecovery();
    });
  const transform = (work: (budget: Budget) => Promise<Budget>) =>
    exclusive(msg("Saving changes…"), async () => {
      const next = await work(current.current!);
      await api.validate(next);
      rememberHistory();
      current.current = next;
      setBudget(next);
      await push(next);
      if (!(await flush())) {
        // Its review was declined: nothing was saved, and the form that sent it can try again.
        if (declined.current) throw declined.current;
        throw new AppliedChangeError(() => exclusive(msg("Saving changes…"), async () => {}));
      }
    });
  useEffect(() => {
    if (!desktop) return;
    const post = async () => {
      // Transactions entered for a day ahead are scheduled ones: Rust moves them to Scheduled
      // (schedule_future), except imported or cleared ones, which this asks about only once.
      const ahead =
        current.current?.transactions.filter((t) => scheduledAhead(t) && !askedAhead.current.has(t.id)) ?? [];
      const day = today();
      if (
        !current.current ||
        !recoveryReady ||
        (!ahead.length &&
          (!current.current.schedules?.some(
            (s) => !s.paused && s.nextDate && s.nextDate <= day,
          ) ||
            // What was due entered nothing for this budget today (held, below): asked again once
            // either changes, not at every focus, whose wait holds the window's clicks.
            (enteredNothing.current?.budget === current.current && enteredNothing.current.day === day))) ||
        dirty() ||
        editing.current ||
        pendingRecovery.current ||
        operationRef.current ||
        running.current
      )
        return;
      operationRef.current = true;
      setOperation(msg("Posting scheduled transactions…"));
      const asked = current.current;
      const sent = token.current;
      try {
        const data = await api.runSchedules(sent, day);
        for (const t of ahead) askedAhead.current.add(t.id);
        // Only when something was entered (a new token). A due transfer the engine holds (a loan
        // installment with a question open, schedules.rs) enters nothing: taking the same budget
        // back as a new one asked again at once, without end, and the month's totals, started
        // over each time, never came in (V-record-wait).
        if (data.token !== sent) accept(data.budget, data);
        else enteredNothing.current = { budget: asked, day };
      } catch (e) {
        setError(String(e));
      } finally {
        operationRef.current = false;
        setOperation("");
      }
    };
    const interval = setInterval(() => void post(), 60000);
    void post();
    window.addEventListener("focus", post);
    return () => {
      clearInterval(interval);
      window.removeEventListener("focus", post);
    };
  }, [budget, accept, recoveryReady]);

  /** Saves the open budget, then opens another one and offers its recovery file, if any. */
  const switchBudget = (id: string, reviewDeletion = false) =>
    exclusive(msg("Opening budget…"), async () => {
      if (reviewDeletion) await api.libraryAction("review_deletion", id);
      const data = reviewDeletion ? await api.load() : await api.openBudget(id);
      setCalculated(null);
      accept(data.budget, data);
      setRecovery(null);
      pendingRecovery.current = false;
      const draft = await api.recoveryRead().catch(() => null);
      if (draft) {
        pendingRecovery.current = true;
        setRecovery(draft);
      }
    });
  const restoreRecovery = async () => {
    if (!recovery) return;
    await api.validate(recovery.budget);
    current.current = recovery.budget;
    setBudget(recovery.budget);
    setRecovery(null);
    pendingRecovery.current = false;
    await push(recovery.budget);
    localStorage.removeItem(LEGACY_RECOVERY);
    if (!recovery.matches) {
      blocked.current = true;
      setSync("conflict");
      setError(
        t("The recovered draft was based on an older database. Export it for comparison, or fetch the database."),
      );
    } else {
      setSync("pending");
      await flush();
    }
  };
  return {
    budget,
    /** The first load has finished looking for a recovery draft, so edits can go through. */
    ready: recoveryReady,
    /** Id of the open budget (the first part of the save token). */
    budgetId: metadata?.token.split(":")[0] ?? "",
    switchBudget,
    dismissError: () => setError(""),
    canUndo: history.undo,
    canRedo: history.redo,
    undo: () => travel(),
    redo: () => travel(true),
    /** Undo (or Redo), finished: whether it was saved, declined at its review, or couldn't go. */
    travelNow,
    /** The review of an edit waiting on the person (EditReview.tsx), with how to answer it. */
    reviewing,
    /** Review 5: the number of the newest change declined at its review (0: none), whose message
     * offers `tryAgain` (useNotSavedMessage). */
    notSaved,
    tryAgain,
    operation,
    importYnab,
    acceptYnab,
    resolveYnab,
    restoreBackup,
    transform,
    installUpdate: (install: () => Promise<void>) =>
      exclusive(msg("Installing the update…"), async () => {
        await backupOnClose();
        await drainBeforeExit();
        updateReadyToClose.current = true;
        try { await install(); } finally { updateReadyToClose.current = false; }
      }),
    summary,
    displaySummary,
    /** The month `displaySummary` is for: the month asked for, or the last one while it's worked out. */
    displayMonth,
    calculationMonth,
    calculationError,
    retryCalculation: () => setCalculationAttempt((n) => n + 1),
    sync,
    error,
    metadata,
    recovery,
    edit,
    settle,
    flush,
    prepareExit,
    /** Sets what closing the window does once everything is saved (null for nothing). */
    setExitTask: (task: (() => Promise<unknown>) | null) => {
      exitTask.current = task;
    },
    setExitDrain: (task: (() => Promise<unknown>) | null) => { exitDrain.current = task; },
    canAdoptIncoming,
    refreshDatabase,
    fetchDatabase,
    restoreRecovery,
    dirty,
  };
}
