// Practice's task bar, the first-month card and the weekly check-in (docs/plans/
// learn-the-method-2.md, parts 4 and 5). The engine says what's done (guide/practice.rs,
// guide/journey.rs); the device keeps it done once it has been.
import { useEffect, useRef, useState } from "react";
import { CalendarCheck, Check, ChevronDown, ChevronUp, Circle, FlaskConical, ListChecks, LogOut, RotateCcw, X } from "lucide-react";
import { api } from "./bridge";
import { errorText } from "./format";
import { Modal } from "./forms";
import { PhraseText, runAction, useLearn } from "./Guide";
import { startPractice } from "./GuideLearn";
import {
  addToList,
  clearList,
  checkinReturn,
  journeyHidden,
  movedBetweenCategories,
  openCheckin,
  openLearn,
  practice,
  useGuideActions,
  useGuideList,
  useJourneyHidden,
  type Checkin,
  type Journey,
  type Milestone,
  type TaskState,
  type TipAction,
} from "./guideState";
import { Popover, SlowSpinner, useToast } from "./ui";
import { t, useLanguage } from "./i18n";
import { today, type Budget } from "./types";
import { forgetViews } from "./savedViews";

/** Asks the engine again whenever the budget changes; errors leave the last answer. */
function useAsk<T>(ask: (signal: AbortSignal) => Promise<T>, deps: unknown[]): T | undefined {
  const [found, setFound] = useState<T>();
  useEffect(() => {
    const abort = new AbortController();
    (async () => {
      try {
        const value = await ask(abort.signal);
        if (!abort.signal.aborted) setFound(value);
      } catch {
        // The guide is never worth an error: without an answer the page is as it was.
      }
    })();
    return () => abort.abort();
  }, deps);
  return found;
}

/**
 * The bar across the top while the practice budget is open: the task, what to do or what
 * happened, and the way out.
 */
export function PracticeBar({ budget }: { budget: Budget }) {
  const learn = useLearn();
  const done = useGuideList("tasks");
  const actions = useGuideActions();
  const toast = useToast();
  const language = useLanguage();
  const [picked, setPicked] = useState(practice.task);
  const [list, setList] = useState(false);
  const listButton = useRef<HTMLButtonElement>(null);
  const states = useAsk<TaskState[]>((signal) => api.guideTasks(budget, today().slice(0, 7), signal), [budget, language]);
  // A task the engine says is done stays done here, even if the budget later changes.
  useEffect(() => {
    for (const s of states ?? []) if (s.done) addToList("tasks", s.id);
  }, [states]);
  if (!learn) return null;
  const tasks = learn.tasks;
  const open = tasks.filter((task) => !done.includes(task.id));
  const current = tasks.find((task) => task.id === picked) ?? open[0];
  const step = current ? tasks.indexOf(current) + 1 : tasks.length;
  const finished = !!current && done.includes(current.id);
  const choose = (id: string | null) => {
    practice.pick(id);
    setPicked(id);
  };
  const leave = async () => {
    try {
      const entries = await api.listBudgets();
      const back = entries.find((e) => e.id === practice.from() && (e.lifecycle ?? "active") === "active") ?? entries.find((e) => e.id !== practice.id() && (e.lifecycle ?? "active") === "active");
      if (back) await actions.openBudget(back.id);
    } catch (e) {
      toast({ message: errorText(e), tone: "error" });
    }
  };
  const over = async () => {
    const old = practice.id();
    // The budget to go back to outlives the practice budget it's replacing.
    const from = practice.from();
    try {
      practice.forget();
      await startPractice({ ...actions, budgetId: from }, budget.currency);
      choose(null);
      // The old practice budget goes for good, not to Trash: nothing in it was anyone's.
      if (old && old !== practice.id()) {
        await api.deleteBudget(old);
        await api.purgeBudget(old);
        forgetViews(old);
      }
    } catch (e) {
      toast({ message: errorText(e), tone: "error" });
    }
  };
  return (
    <section className={`practice-bar${finished ? " finished" : ""}`} aria-label={t("Practice")}>
      <FlaskConical className="practice-icon" size={18} aria-hidden />
      <div className="practice-body">
        {current ? (
          <>
            <small className="practice-step">
              {t("Practice")} · {t("Task {step} of {total}", { step, total: tasks.length })}
            </small>
            <strong>
              {finished && <Check size={15} className="practice-check" aria-hidden />} {current.title}
            </strong>
            <p aria-live="polite">{finished ? current.done : current.hint}</p>
          </>
        ) : (
          <>
            <small className="practice-step">{t("Practice")}</small>
            <strong>{t("All done: you've tried every task.")}</strong>
            <p>{t("The practice budget isn't synced.")}</p>
          </>
        )}
      </div>
      <div className="practice-actions">
        {finished && open.length > 0 && (
          <button className="primary small" onClick={() => choose(open[0].id)}>
            {t("Next task")}
          </button>
        )}
        <button ref={listButton} className="secondary small" onClick={() => setList(!list)} aria-expanded={list}>
          <ListChecks size={14} aria-hidden /> {t("Tasks")}
        </button>
        <button className="secondary small" onClick={() => void over()} title={t("Start over")}>
          <RotateCcw size={14} aria-hidden /> {t("Start over")}
        </button>
        <button className="secondary small" onClick={() => void leave()}>
          <LogOut size={14} aria-hidden /> {t("Leave practice")}
        </button>
      </div>
      {list && (
        <Popover open anchor={listButton} onClose={() => setList(false)} placement="bottom-end" label={t("Tasks")} className="practice-tasks">
          <ol>
            {tasks.map((task) => (
              <li key={task.id}>
                <button
                  className={task.id === current?.id ? "current" : undefined}
                  onClick={() => {
                    choose(task.id);
                    setList(false);
                  }}
                >
                  {done.includes(task.id) ? <Check size={14} className="practice-check" aria-label={t("Done")} /> : <Circle size={14} aria-hidden />}
                  <span>{task.title}</span>
                </button>
              </li>
            ))}
          </ol>
          {done.length > 0 && (
            <button className="link-button" onClick={() => clearList("tasks")}>
              {t("Start over")}
            </button>
          )}
        </Popover>
      )}
    </section>
  );
}

/**
 * A milestone's buttons, which run the engine's actions in the app. A lesson opened from here
 * offers no Try it: the milestone is done in this budget, not the practice one.
 */
function ActionButtons({ action, other, about, primary = true }: { action?: TipAction; other?: TipAction; about: { categoryId?: string; accountId?: string; lesson?: string }; primary?: boolean }) {
  const actions = useGuideActions();
  const toast = useToast();
  const toBudget = () => {};
  const run = (a: TipAction) =>
    a.kind === "learn" ? openLearn(about.lesson, false, false) : runAction(a, about, actions, toBudget, (message) => toast({ message, tone: "error" }));
  return (
    <>
      {action && (
        <button className={primary ? "primary small" : "secondary small"} onClick={() => run(action)}>
          {action.label}
        </button>
      )}
      {other && (
        <button className="link-button" onClick={() => run(other)}>
          {other.label}
        </button>
      )}
    </>
  );
}

/**
 * Your first month: the next of five milestones, and all five when opened. In today's month, on a
 * new budget, until hidden or its summary has been seen.
 */
export function JourneyCard({ budget, budgetId, month }: { budget: Budget; budgetId: string; month: string }) {
  const hidden = useJourneyHidden(budgetId);
  const ticks = useGuideList("ticks", budgetId);
  const kept = useGuideList("milestones", budgetId);
  const language = useLanguage();
  const [open, setOpen] = useState(false);
  const thisMonth = month === today().slice(0, 7);
  // The milestones this device keeps done go with the ticks: the engine counts them done, so the
  // summary comes once the card shows all five, and stays.
  const asked = [...ticks, ...kept.filter((id) => !ticks.includes(id))];
  const journey = useAsk<Journey | null>((signal) => (hidden || !thisMonth ? Promise.resolve(null) : api.guideJourney(budget, today(), asked, signal)), [budget, asked.join(","), hidden, thisMonth, language]);
  useEffect(() => {
    for (const m of journey?.milestones ?? []) if (m.done) addToList("milestones", m.id, budgetId);
  }, [journey]);
  // The plan bent however money moved between categories, here or on another device.
  useEffect(() => {
    if (!hidden && thisMonth && !ticks.includes("moved") && movedBetweenCategories(budget)) addToList("ticks", "moved", budgetId);
  }, [budget, ticks.join(","), budgetId, hidden, thisMonth]);
  if (hidden || !thisMonth || !journey) return null;
  const done = (m: Milestone) => m.done || kept.includes(m.id);
  const milestones = journey.milestones;
  const count = milestones.filter(done).length;
  const next = milestones.find((m) => !done(m));
  if (!next) {
    return journey.summary ? (
      <section className="journey-card finished" aria-label={t("All five milestones done")}>
        <CalendarCheck className="journey-icon" size={18} aria-hidden />
        <div className="journey-body">
          <strong>{t("All five milestones done")}</strong>
          <p>
            <PhraseText phrase={journey.summary} />
          </p>
        </div>
        <button className="primary small" onClick={() => journeyHidden.hide(budgetId)}>
          {t("Got it")}
        </button>
      </section>
    ) : null;
  }
  const spending = milestones.find((m) => m.id === "spending");
  return (
    <section className="journey-card" aria-label={t("Your first month")}>
      <CalendarCheck className="journey-icon" size={18} aria-hidden />
      <div className="journey-body">
        <div className="journey-head">
          <strong>{t("Your first month")}</strong>
          <span className="journey-count">{t("{done} of {total}", { done: count, total: milestones.length })}</span>
          <span className="journey-meter" aria-hidden>
            {milestones.map((m) => (
              <span key={m.id} className={done(m) ? "on" : undefined} />
            ))}
          </span>
        </div>
        {open ? (
          <ol className="journey-list">
            {milestones.map((m) => (
              <li key={m.id} className={done(m) ? "done" : m === next ? "next" : undefined}>
                {done(m) ? <Check size={14} aria-label={t("Done")} /> : <Circle size={14} aria-hidden />}
                <span>
                  <strong>{m.title}</strong>
                  {!done(m) && <small>{m.text}</small>}
                </span>
              </li>
            ))}
          </ol>
        ) : (
          <p className="journey-next">
            <span>{t("Next: {step}", { step: next.title })}</span> {next.text}
          </p>
        )}
        <div className="journey-actions">
          <ActionButtons action={next.action} other={next.other} about={next} />
          {spending && done(spending) && (
            <button className="link-button" onClick={openCheckin}>
              {t("Weekly check-in")}
            </button>
          )}
        </div>
      </div>
      <div className="journey-tools">
        <button className="icon-button" aria-expanded={open} title={open ? t("Show less") : t("Show all")} aria-label={open ? t("Show less") : t("Show all")} onClick={() => setOpen(!open)}>
          {open ? <ChevronUp size={16} /> : <ChevronDown size={16} />}
        </button>
        <button className="icon-button" title={t("Hide")} aria-label={t("Hide")} onClick={() => journeyHidden.hide(budgetId)}>
          <X size={16} />
        </button>
      </div>
    </section>
  );
}

/** The weekly check-in: five steps, each done or with what to do, and a line to end on. */
export function CheckinDialog({ budget, close, toBudget }: { budget: Budget; close: () => void; toBudget: () => void }) {
  const language = useLanguage();
  const actions = useGuideActions();
  const toast = useToast();
  const checkin = useAsk<Checkin>((signal) => api.guideCheckin(budget, today(), signal), [budget, language]);
  const run = (a: TipAction, about: { categoryId?: string; accountId?: string }) => {
    close();
    // When what the step opens is done with, the check-in comes back for the next step.
    checkinReturn.arm();
    runAction(a, about, actions, toBudget, (message) => {
      checkinReturn.cancel();
      toast({ message, tone: "error" });
    });
  };
  return (
    <Modal title={t("Weekly check-in")} close={close} className="guide-checkin">
      {checkin ? (
        <>
          <ol className="checkin-steps">
            {checkin.steps.map((step) => (
              <li key={step.id} className={step.done ? "done" : undefined}>
                <span className={`checkin-mark${step.done ? " on" : ""}`} aria-hidden>
                  {step.done ? <Check size={13} /> : null}
                </span>
                <div>
                  <strong>{step.title}</strong>
                  <p>
                    <PhraseText phrase={step.detail} />
                  </p>
                  {!step.done && (step.action || step.other) && (
                    <div className="checkin-actions">
                      {step.action && (
                        <button className="secondary small" onClick={() => run(step.action!, step)}>
                          {step.action.label}
                        </button>
                      )}
                      {step.other && (
                        <button className="link-button" onClick={() => run(step.other!, step)}>
                          {step.other.label}
                        </button>
                      )}
                    </div>
                  )}
                </div>
              </li>
            ))}
          </ol>
          <p className="checkin-closing">
            <PhraseText phrase={checkin.closing} />
          </p>
          <div className="modal-actions">
            <button className="primary" autoFocus onClick={close}>
              {t("Done")}
            </button>
          </div>
        </>
      ) : (
        <SlowSpinner className="guide-loading" label={t("Weekly check-in")} />
      )}
    </Modal>
  );
}
