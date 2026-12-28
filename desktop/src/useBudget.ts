import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getPref, usePref } from "./prefs";
import { listen } from "@tauri-apps/api/event";
import { produce, setAutoFreeze } from "immer";
import { api, desktop, type EditAt, type Edited, type Reviewed } from "./bridge";
import { patchSteps, type Step } from "./steps";
import { ReviewDeclined, type Approval, type Review, type ReviewAnswer } from "./EditReview";
import { codeOf, engineCall, EngineError } from "./engineCall";
import { useCalculationDay } from "./useCalculationMonth";
import { errorText, shiftMonth } from "./format";
import { msg, t, useLanguage } from "./i18n";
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

// Edits, Undo and Redo go through the engine's history (edit_history.rs), as on the phones: each edit is
// a list of steps saved at once, as one change with one Undo, and its reply says what changed. The
// window keeps the saved budget as it received it, plus the edits it hasn't sent yet.

export type SyncState =
  "loading" | "saved" | "pending" | "saving" | "conflict" | "error";
type Recovery = { budget: Budget; matches: boolean };
const NOT_SAVED_ON_CLOSE = msg(
  "The window is staying open because changes are not saved. Resolve the database conflict or export your draft first.",
);
/** How long closing waits for Windows to install a Store update before the window goes anyway
 * (the update installs another time). */
const EXIT_UPDATE_WAIT = 2 * 60_000;
/** How long an edit made in place waits for the next before they're sent, together: a figure
 * typed and corrected, or tabbed through, is one edit with one Undo. */
const SETTLE = 400;
/** What `transform` saves: engine steps, made on the saved budget it's given when it's work, or
 * a budget made from that one, saved as what changed. */
export type Work = Step[] | ((budget: Budget) => Budget | Step[] | Promise<Budget | Step[]>);
/** Saves the work as one edit with one Undo; the budget saved, or none when it changed nothing. */
export type Transform = (work: Work) => Promise<Budget | void>;
/**
 * The runtime's methods that work on the saved budget, each sent once the edits waiting are saved
 * (`useBudget().saved`): `read` asks one that reads it (a bank's review); `commit` sends one that
 * saves its own change (a bank's holdings, a broker's statement, the assistant's notes or card) as
 * one edit with one Undo, reviewed first when it needs approval, as `transform`'s are. Its reply,
 * with the budget saved; a change of nothing keeps the revision and the budget.
 */
export type Saved = {
  read: <T>(method: string, params?: Record<string, unknown>) => Promise<T>;
  commit: <T extends object = object>(method: string, params?: Record<string, unknown>) => Promise<Edited & T>;
};
/** An edit in place (`useBudget().edit`): how it changes the window's copy, and the engine steps
 * that make it, when it has them. */
export type Edit = (update: (draft: Budget) => void, steps?: Step[]) => void;
/** An edit made on the window's copy and not sent yet: how it changes a budget, and the engine
 * steps that make it, when it has them (else a patch of what `update` changes). A `quiet` one is
 * setup nobody made by hand (`settle`): it's sent on its own, with no Undo. */
type Pending = { update: (draft: Budget) => void; steps?: Step[]; quiet?: boolean };
/** `base` with `edits` made on it. */
const fold = (base: Budget, edits: Pending[]) => edits.reduce((b, e) => produce(b, e.update), base);
/** The steps that make `edits` on `base`, in order. */
function stepsOf(base: Budget, edits: Pending[]): Step[] {
  const steps: Step[] = [];
  for (const e of edits) {
    const next = produce(base, e.update);
    steps.push(...(e.steps ?? patchSteps(base, next)));
    base = next;
  }
  return steps;
}
const conflict = (e: unknown) => codeOf(e) === "CONFLICT";
/** A refusal while a newer UrBudget's copy holds the budget (format.rs `newer_cloud_copy`). */
const updateRequired = (e: unknown) => codeOf(e) === "UPDATE_REQUIRED";
/** An error as people read it: without its code. */
const plain = errorText;

export function useBudget(month: string, editorOpen = false, readOnly?: { current: boolean }) {
  // Commands captured by a shortcut, an old sheet or a calculation must
  // consult today's role before changing even the optimistic window copy.
  const requireWriter = () => {
    if (readOnly?.current) throw new Error(t("You can view this budget, but not change it. Its owner can make you an editor."));
  };
  const [budget, setBudget] = useState<Budget | null>(null);
  // The day as well as the month: a loan minimum can fall due overnight (funding.rs).
  const calculationDay = useCalculationDay();
  const calculationMonth = calculationDay.slice(0, 7);
  const [calculationAttempt, setCalculationAttempt] = useState(0);
  // The engine words each row's target in the language in use, so another language works the
  // figures out again, as a retry does: what's shown stays until they're in.
  const language = useLanguage();
  const calculatedIn = useRef(language);
  useEffect(() => {
    if (calculatedIn.current === language) return;
    calculatedIn.current = language;
    setCalculationAttempt((n) => n + 1);
  }, [language]);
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
  /** The last edit the person chose not to approve, until the next save starts. */
  const declined = useRef<ReviewDeclined | null>(null);
  /** Review 5: the change declined at its review, kept for its message's Try again: an edit's
   * steps, or an Undo or Redo (the history keeps it where it was). The newest only, once, and only
   * at the revision it was declined at. */
  const notSavedChange = useRef<{ id: number; token: string; steps?: Step[]; redo?: boolean } | null>(null);
  const [notSaved, setNotSaved] = useState(0);
  const notSavedCount = useRef(0);
  /** A `travelNow` is running: its caller answers a decline itself. */
  const answered = useRef(false);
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
  /** The saved budget, as the window received it: what the next edit is made on. */
  const saved = useRef<Budget | null>(null);
  /** The window's copy: the saved budget with the edits not sent yet, and being sent. */
  const current = useRef<Budget | null>(null);
  const pending = useRef<Pending[]>([]);
  const sending = useRef<Pending[]>([]);
  /** Whether the engine's history can undo and redo at this revision, as its last reply said. */
  const [history, setHistory] = useState({ undo: false, redo: false });
  const stacks = useRef(history);
  const setStacks = (undo: boolean, redo: boolean) => {
    stacks.current = { undo, redo };
    setHistory(stacks.current);
  };
  /** This window's edits, by number, as the history has them done and undone (newest last), so
   * what follows one of them (an assistant card) can tell when Undo takes it back or Redo makes it
   * again. Only numbers: the engine keeps the changes. */
  const trail = useRef({ done: [] as number[], undone: [] as number[], next: 1 });
  const [edits, setEdits] = useState<{ done: readonly number[]; undone: readonly number[] }>({ done: [], undone: [] });
  const moveTrail = (kind: "edit" | "undo" | "redo" | "reset") => {
    const { done, undone } = trail.current;
    if (kind === "reset") trail.current = { ...trail.current, done: [], undone: [] };
    else if (kind === "edit") trail.current = { ...trail.current, done: [...done, trail.current.next++].slice(-50), undone: [] };
    else {
      const [from, to] = kind === "undo" ? [done, undone] : [undone, done];
      const moved = from.at(-1);
      if (moved === undefined) return;
      const rest = from.slice(0, -1);
      trail.current = { ...trail.current, ...(kind === "undo" ? { done: rest, undone: [...to, moved] } : { undone: rest, done: [...to, moved] }) };
    }
    setEdits({ done: trail.current.done, undone: trail.current.undone });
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
  // What edits are made at: the month on screen, seen today, so their replies' totals are the
  // ones `calculate` gives here.
  const context = useRef({ month, calculationMonth, calculationDay, calculationAttempt });
  context.current = { month, calculationMonth, calculationDay, calculationAttempt };
  const dirty = () => pending.current.length > 0 || sending.current.length > 0;

  const show = (b: Budget | null) => {
    current.current = b;
    setBudget(b);
  };
  /** What the engine's history holds at the revision loaded: none after a save that wasn't an
   * edit here (an import, a sync); a budget switched back to keeps its own. */
  const readStacks = async () => {
    try {
      const status = await api.historyStatus();
      if (status?.token === token.current) setStacks(status.undoAvailable, status.redoAvailable);
    } catch {
      // Unknown: none, as after a load.
    }
  };
  const accept = useCallback((b: Budget | null, status: DatabaseStatus) => {
    pending.current = [];
    sending.current = [];
    notSavedChange.current = null;
    setStacks(false, false);
    moveTrail("reset");
    saved.current = b;
    show(b);
    token.current = status.token;
    setMetadata(status);
    blocked.current = false;
    setSync("saved");
    setError("");
    if (b) void readStacks();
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
  /** Where an edit, Undo or Redo is made: at this revision, for the month on screen, today. */
  const at = (approval?: Approval): EditAt => ({
    expectedToken: token.current,
    month: context.current.month,
    asOfMonth: context.current.calculationMonth,
    asOfDate: context.current.calculationDay,
    ...(approval ? { approval } : {}),
  });
  /** Takes what an edit, Undo or Redo saved: its revision, what the history holds there, and the
   * month's totals, which show at once. Returns the budget saved. */
  const adopt = (reply: Edited, when: typeof context.current, kind: "edit" | "undo" | "redo" | "reset") => {
    // A change of nothing keeps the revision, and the history as it was.
    if (reply.token !== token.current) moveTrail(kind);
    saved.current = reply.budget;
    token.current = reply.token;
    setMetadata({ token: reply.token, savedAt: reply.savedAt, databasePath: reply.databasePath });
    setStacks(reply.undoAvailable, reply.redoAvailable);
    if (reply.summary) remember(reply.budget, when.month, when.calculationMonth, when.calculationDay, when.calculationAttempt, reply.summary);
    return reply.budget;
  };
  /** Saves `steps` on the saved budget as one edit with one Undo. One that needs approval is
   * reviewed first (asked again if the review went stale; `review` false refuses it instead).
   * Declined, nothing is saved (ReviewDeclined). Not `undoable`, it has no Undo and the history
   * starts again after it. Returns the budget saved. */
  const send = async (steps: Step[], review = true, undoable = true): Promise<Budget> =>
    (await saveReviewed((where) => api.editBudget(saved.current!, where, steps, undoable), review, undoable ? "edit" : "reset")).budget;
  /** `save`, as `send` saves. A change that needs approval comes back as its review, with nothing
   * saved (`Reviewed`): it's asked, then made again with the review's key; a key gone stale gets
   * the review again, asked again. Returns the reply taken. */
  const saveReviewed = async <T extends Edited>(save: (where: EditAt) => Promise<T | Reviewed>, review: boolean, kind: "edit" | "reset" | "undo" | "redo"): Promise<T> => {
    let approval: Approval | undefined;
    for (let attempt = 0; ; attempt++) {
      const when = { ...context.current };
      const reply = await save(at(approval));
      if (!("review" in reply)) {
        adopt(reply, when, kind);
        return reply;
      }
      // Not asked (posting what's due, by itself): refused, as the review says.
      if (!review || attempt > 3) throw new EngineError("CONFIRM_RECONCILED", t("This changes reconciled entries in an account that asks before they change."));
      approval = await reviewed(reply.review);
    }
  };
  /** The review asked: the key to save it with. A decline is thrown (ReviewDeclined). */
  const reviewed = async (found: Review): Promise<Approval> => {
    const answer = await ask(found);
    if (answer !== "approve") throw new ReviewDeclined(answer);
    return { previewKey: found.previewKey };
  };
  /** After an edit Rust couldn't write: the recovery draft it left, offered as at startup. Only a
   * draft of this revision (`matches`), so a file left by something else isn't taken for it; none
   * after a conflict, or after a refusal while a newer UrBudget's copy holds the budget, whose
   * message says what to do (the draft stays in its file for after the update). */
  const offerRecovery = async (e: unknown) => {
    if (conflict(e) || updateRequired(e)) return;
    const draft = await api.recoveryRead().catch(() => null);
    if (draft?.matches) {
      pendingRecovery.current = true;
      setRecovery(draft);
    }
  };
  /** An edit, Undo or Redo that failed saved nothing. A conflict stops edits until the budget is
   * fetched again. An edit Rust couldn't write (`recover`) is kept in its recovery file, offered
   * as at startup (`offerRecovery`). */
  const failed = async (e: unknown, recover = false) => {
    if (conflict(e)) {
      blocked.current = true;
      clearTimeout(timer.current);
      setSync("conflict");
    } else setSync(dirty() ? "pending" : "saved");
    setError(plain(e));
    if (recover) await offerRecovery(e);
  };
  /** Review 5: a change declined at its review saved nothing. It's kept for its message's Try
   * again, numbered, unless the caller answers the decline itself (useNotSavedMessage). */
  const keepDeclined = (change: { steps?: Step[]; redo?: boolean }) => {
    if (answered.current) return;
    const id = ++notSavedCount.current;
    notSavedChange.current = { id, token: token.current, ...change };
    setNotSaved(id);
  };

  /** Sends the edits waiting, as one edit; edits made meanwhile go next. Says whether everything
   * is saved. Declined or refused, the window goes back to the saved budget. */
  const flush = useCallback(async (): Promise<boolean> => {
    clearTimeout(timer.current);
    if (running.current) return running.current;
    if (blocked.current || pendingRecovery.current) return false;
    declined.current = null;
    const work = async () => {
      try {
        if (!dirty() && current.current) {
          const status = await api.status().catch((e: unknown) => {
            // Whether it's saved isn't known: never "saved".
            setSync("error");
            setError(plain(e));
            return null;
          });
          if (!status) return false;
          if (status.token !== token.current)
            throw new EngineError("CONFLICT", t("The database changed. Fetch the saved version before continuing."));
        }
        while (pending.current.length) {
          setSync("saving");
          // Setup made quietly (`settle`) goes on its own, with no Undo; the edits around it go as one.
          const quiet = !!pending.current[0].quiet;
          const run = pending.current.findIndex((e) => !!e.quiet !== quiet);
          const batch = (sending.current = pending.current.splice(0, run < 0 ? pending.current.length : run));
          const steps = stepsOf(saved.current!, batch);
          try {
            const after = steps.length ? await send(steps, true, !quiet) : saved.current!;
            sending.current = [];
            // Edits made meanwhile, made again on what was saved; the loop sends them next.
            show(fold(after, pending.current));
          } catch (e) {
            sending.current = [];
            // A conflict keeps them on screen to export, until the budget is fetched again.
            if (conflict(e)) pending.current.unshift(...batch);
            else {
              show(fold(saved.current!, pending.current));
              if (e instanceof ReviewDeclined) keepDeclined({ steps });
            }
            throw e;
          }
        }
        setSync("saved");
        setError("");
        return true;
      } catch (e) {
        if (e instanceof ReviewDeclined) {
          declined.current = e;
          setSync("saved");
          setError("");
          return false;
        }
        await failed(e, true);
        return false;
      }
    };
    running.current = work();
    const result = await running.current;
    running.current = null;
    return result;
  }, []);

  /**
   * An edit in place: shown at once, and sent once edits settle (SETTLE), together with any made
   * meanwhile, as one edit with one Undo. `steps`, when given, are the engine's methods that make
   * it, sent in place of a patch of `update`, which shows it until they're saved.
   */
  const edit: Edit = useCallback(
    (update: (draft: Budget) => void, steps?: Step[]) => {
      if (readOnly?.current) {
        setError(t("You can view this budget, but not change it. Its owner can make you an editor."));
        return;
      }
      if (!current.current || pendingRecovery.current || operationRef.current)
        return;
      const next = produce(current.current, update);
      if (next === current.current) return;
      pending.current.push({ update, steps });
      show(next);
      if (!blocked.current) {
        setSync("pending");
        clearTimeout(timer.current);
        timer.current = setTimeout(() => void flush(), SETTLE);
      }
    },
    [flush],
  );

  /** Like `edit`, but with no Undo: setup nobody made by hand (a new budget's language defaults).
   * Sent on its own, and the history starts again after it. */
  const settle = useCallback(
    (update: (draft: Budget) => void) => {
      if (readOnly?.current || !current.current || pendingRecovery.current || operationRef.current) return;
      const next = produce(current.current, update);
      if (next === current.current) return;
      pending.current.push({ update, quiet: true });
      show(next);
      if (!blocked.current) {
        setSync("pending");
        clearTimeout(timer.current);
        timer.current = setTimeout(() => void flush(), SETTLE);
      }
    },
    [flush],
  );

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
  /** Saves `work` as one edit with one Undo, after the edits waiting, and returns the budget saved.
   * A refusal saves nothing and is thrown to the form that sent it, as a decline is (ReviewDeclined). */
  const transform: Transform = (work) =>
    exclusive(msg("Saving changes…"), async () => {
      requireWriter();
      const base = saved.current!;
      const made = typeof work === "function" ? await work(base) : work;
      requireWriter();
      const steps = Array.isArray(made) ? made : patchSteps(base, made);
      if (!steps.length) return;
      try {
        const after = await send(steps);
        show(after);
        setSync("saved");
        setError("");
        return after;
      } catch (e) {
        if (e instanceof ReviewDeclined) {
          declined.current = e;
          keepDeclined({ steps });
        } else if (conflict(e)) await failed(e);
        else await offerRecovery(e);
        throw e;
      }
    });

  /** The runtime's methods that work on the saved budget (`Saved`). */
  const savedCalls: Saved = {
    read: async (method, params = {}) => {
      if (!(await flush())) throw declined.current ?? new Error(t("Resolve unsaved changes before continuing."));
      return engineCall(method, params);
    },
    commit: (method, params = {}) =>
      exclusive(msg("Saving changes…"), async () => {
        requireWriter();
        try {
          const reply = await saveReviewed((where) => api.commit(saved.current!, method, { ...params, ...where }), true, "edit");
          show(reply.budget);
          setSync("saved");
          setError("");
          return reply as never;
        } catch (e) {
          if (e instanceof ReviewDeclined) declined.current = e;
          else if (conflict(e)) await failed(e);
          else await offerRecovery(e);
          throw e;
        }
      }),
  };

  /** Whether Undo (or Redo) can go now: something to go to, and nothing else going on. Edits not
   * sent yet are sent first, so Undo takes them back. */
  const canTravel = (redo: boolean) =>
    !readOnly?.current && !!current.current && !pendingRecovery.current && !operationRef.current && !blocked.current &&
    (redo ? stacks.current.redo && !dirty() : stacks.current.undo || dirty());
  /**
   * Undo (or Redo) through the engine's history. One that could change a protected reconciled
   * entry is reviewed first; declined, nothing moves. "moved", "declined" or "failed".
   */
  const go = (redo: boolean) =>
    exclusive("", async (): Promise<"moved" | "declined"> => {
      requireWriter();
      let moved: Edited;
      try {
        moved = await saveReviewed((where) => (redo ? api.redoBudget : api.undoBudget)(saved.current!, where), true, redo ? "redo" : "undo");
      } catch (e) {
        if (!(e instanceof ReviewDeclined)) throw e;
        declined.current = e;
        keepDeclined({ redo });
        return "declined";
      }
      show(moved.budget);
      setSync("saved");
      setError("");
      return "moved";
    }).catch(async (e: unknown): Promise<"declined" | "failed"> => {
      // Edits sent first were declined at their review: nothing moved.
      if (e instanceof ReviewDeclined) return "declined";
      if (!blocked.current) await failed(e);
      return "failed";
    });
  /** Goes a step back in the history, or forward again. Says whether it started: it doesn't while
   * something else is going on, or with nowhere to go. */
  const travel = useCallback((redo = false) => {
    if (!canTravel(redo)) return false;
    void go(redo);
    return true;
  }, []);
  /** The message's Try again: makes the declined change numbered `id` again, to be reviewed again.
   * Nothing for an older message, once tried, or once anything was saved since. Says whether it
   * started. */
  const tryAgain = useCallback(
    (id: number) => {
      const kept = notSavedChange.current;
      if (kept?.id !== id) return false;
      notSavedChange.current = null;
      if (kept.token !== token.current || dirty()) return false;
      if (kept.steps) {
        if (operationRef.current || pendingRecovery.current || blocked.current) {
          notSavedChange.current = kept;
          return false;
        }
        void transform(kept.steps).catch((e: unknown) => {
          if (!(e instanceof ReviewDeclined)) setError(plain(e));
        });
        return true;
      }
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
    // Its caller answers a decline itself (an assistant card keeps its Undo): no message of its own.
    answered.current = true;
    try {
      return await go(redo);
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

  const forgetRecovery = () => api.discardRecovery();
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
  const closeUnreadable = async (id: string) => {
    const data = await api.load();
    if (data.budget !== null || token.current.split(":")[0] !== id) return false;
    clearTimeout(timer.current);
    accept(null, data);
    setRecovery(null);
    pendingRecovery.current = false;
    return true;
  };

  // A native sync report and the other-window poll can observe the same commit.
  // Share only the in-flight snapshot for that exact transition. Never cache an open
  // budget or reuse a read for an access change, explicit reload or library switch.
  const reading = useRef<{ from: string; to: string; request: ReturnType<typeof api.load> } | null>(null);
  const readRevision = useCallback((to?: string) => {
    if (!to) return api.load();
    const from = token.current;
    const active = reading.current;
    if (active?.from === from && active.to === to) return active.request;
    const request = api.load({ from, to, base: saved.current }).finally(() => {
      if (reading.current?.request === request) reading.current = null;
    });
    reading.current = { from, to, request };
    return request;
  }, []);

  const refreshDatabase = async (revision?: string) => {
    if (!canAdoptIncoming()) return;
    const expected = token.current;
    const data = await readRevision(revision);
    if (canAdoptIncoming() && token.current === expected) accept(data.budget, data);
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
          const draft = await api.recoveryRead();
          if (cancelled) return;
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

  /** Keeps a month's figures for the budget as it stands, seen on `day`. */
  const remember = (b: Budget, m: string, asOfMonth: string, day: string, attempt: number, s: Summary) => {
    const kept = months.current;
    if (!kept || kept.budget !== b || kept.asOfMonth !== asOfMonth || kept.day !== day || kept.attempt !== attempt)
      months.current = { budget: b, asOfMonth, day, attempt, figures: new Map([[m, s]]) };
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
          remember(budget, month, calculationMonth, calculationDay, calculationAttempt, s);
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
          if (!controller.signal.aborted) remember(budget, m, calculationMonth, calculationDay, calculationAttempt, s);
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
            const data = await readRevision(status.token);
            if (
              !dirty() &&
              !editing.current &&
              !running.current &&
              !operationRef.current &&
              !pendingRecovery.current &&
              expected === token.current
            )
              accept(data.budget, data);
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
  }, [accept, readRevision]);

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
  /** Fresh Start from the open budget once what the window has is saved (`api.freshStart`):
   * the new budget's id. */
  const freshStart = (name: string, localOnly = false) =>
    exclusive(msg("Creating…"), () => api.freshStart(name, today(), token.current, localOnly));
  /** Restores a backup as one change, which Undo takes back as any edit (the store keeps a backup
   * of the budget first): a .json file's budget, or the path of one of its own backups. */
  const restoreBackup = (from: Budget | string) =>
    exclusive(msg("Restoring backup…"), async () => {
      const restored = await (typeof from === "string" ? api.restoreBackupFile(from, token.current) : api.restoreBackup(from, token.current));
      accept(restored.budget, restored);
      setStacks(restored.undoAvailable, restored.redoAvailable);
      await forgetRecovery();
    });
  const [enterDue] = usePref("enterDue");
  useEffect(() => {
    if (!desktop) return;
    const post = async () => {
      const b = current.current;
      const day = today();
      // Transactions entered for a day ahead are scheduled ones: saving one with today as its
      // `through` moves each such one to Scheduled (schedule_future), except imported or cleared
      // ones, which this asks about only once.
      const ahead = b?.transactions.filter((t) => scheduledAhead(t) && !askedAhead.current.has(t.id)) ?? [];
      if (
        !b ||
        !recoveryReady ||
        (!ahead.length &&
          // Switched off in Settings, what's due waits for the person to enter it.
          (!enterDue ||
            !b.schedules?.some((s) => !s.paused && s.nextDate && s.nextDate <= day) ||
            // What was due entered nothing for this budget today (held, below): asked again once
            // either changes, not at every focus, whose wait holds the window's clicks.
            (enteredNothing.current?.budget === b && enteredNothing.current.day === day))) ||
        dirty() ||
        editing.current ||
        pendingRecovery.current ||
        operationRef.current ||
        running.current ||
        blocked.current ||
        // An Undo waiting to be redone: an edit now would end its Redo. Posted after the next edit.
        stacks.current.redo
      )
        return;
      operationRef.current = true;
      setOperation(msg("Posting scheduled transactions…"));
      try {
        // One edit, one Undo: what's ahead to Scheduled, then whatever is due entered (unless off).
        const steps: Step[] = [
          ...(ahead.length ? [{ method: "saveTransaction", params: { transaction: ahead[0], through: day } }] : []),
          ...(enterDue ? [{ method: "applySchedules", params: { through: day } }] : []),
        ];
        const after = await send(steps, false);
        for (const t of ahead) askedAhead.current.add(t.id);
        // A due transfer the engine holds (a loan installment with a question open, schedules.rs)
        // enters nothing, and the budget comes back as it was (V-record-wait).
        if (after === b) enteredNothing.current = { budget: b, day };
        else show(after);
      } catch (e) {
        enteredNothing.current = { budget: b, day };
        // Saved elsewhere meanwhile: the check above takes that revision, and this asks again.
        if (!conflict(e)) setError(plain(e));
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
  }, [budget, accept, recoveryReady, enterDue]);

  /** Saves the open budget, then opens another one and offers its recovery file, if any. */
  const switchBudget = (id: string) =>
    exclusive(msg("Opening budget…"), async () => {
      const data = await api.openBudget(id);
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
  /** Saves the recovery file's change as one edit, and the file goes (the host's
   * `restore_recovery`). One made on an older revision isn't: saved over the newer one it would
   * take back what came after, so it stays offered, to export. */
  const restoreRecovery = async () => {
    if (!recovery || !saved.current) return;
    if (!recovery.matches) {
      setError(
        t("The recovered draft was based on an older database. Export it for comparison, or fetch the database."),
      );
      return;
    }
    pendingRecovery.current = false;
    operationRef.current = true;
    try {
      // A recovered change to a reconciled entry comes back as its review, the file kept, and is
      // saved once approved.
      show((await saveReviewed((where) => api.restoreRecovery(saved.current!, where), true, "edit")).budget);
      setRecovery(null);
      setSync("saved");
      setError("");
    } catch (e) {
      pendingRecovery.current = true;
      if (!(e instanceof ReviewDeclined)) throw e;
    } finally {
      operationRef.current = false;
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
    /** This window's edits by number, done and undone, newest last (`lastEdit` is the newest). */
    edits,
    lastEdit: () => trail.current.done.at(-1) ?? null,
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
    freshStart,
    transform,
    saved: savedCalls,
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
    closeUnreadable,
    refreshDatabase,
    fetchDatabase,
    restoreRecovery,
    dirty,
  };
}
