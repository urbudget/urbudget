// Learn (docs/plans/learn-the-method-2.md, part 3): the lessons in four tracks, the glossary, and
// the way into practice. One dialog: the list, a lesson, or the glossary in its place.
import { useMemo, useState } from "react";
import { BookOpen, Check, ChevronLeft, ChevronRight, FlaskConical, Search } from "lucide-react";
import { api } from "./bridge";
import { errorText } from "./format";
import { Modal } from "./forms";
import { LessonBody, useLearn } from "./Guide";
import { addToList, clearList, practice, startTour, useGuideActions, useGuideList, type GuideActions, type Learn, type Lesson } from "./guideState";
import { SlowSpinner, useToast } from "./ui";
import { t } from "./i18n";
import { today, type Budget } from "./types";

/**
 * Opens the practice budget, making it first when there's none (or it was deleted), and
 * remembers the budget to come back to. `task` is the one to start on.
 */
export async function startPractice(actions: GuideActions, currency: string | undefined, task?: string) {
  const entries = await api.listBudgets();
  let id = practice.id();
  const kept = !!id && entries.some((e) => e.id === id && (e.lifecycle ?? "active") === "active");
  const from = actions.budgetId && actions.budgetId !== id ? actions.budgetId : practice.from();
  if (!kept) {
    const made = await api.practiceBudget(today().slice(0, 7), today(), currency);
    // Local only: practice is never synced or shared.
    id = await api.createBudget(made, undefined, true);
    clearList("tasks");
  }
  practice.remember(id!, from);
  practice.pick(task ?? null);
  if (actions.budgetId !== id) await actions.openBudget(id!);
}

function LessonRow({ lesson, done, open }: { lesson: Lesson; done: boolean; open: () => void }) {
  return (
    <li>
      <button className="guide-lesson-row" onClick={open}>
        <span className={`guide-done${done ? " on" : ""}`} aria-hidden>
          {done && <Check size={12} />}
        </span>
        <span>
          <strong>{lesson.title}</strong>
          <small>{lesson.summary}</small>
        </span>
        <ChevronRight className="guide-chevron" size={16} aria-hidden />
        {done && <span className="sr-only">{t("Done")}</span>}
      </button>
    </li>
  );
}

function Glossary({ learn, openLesson }: { learn: Learn; openLesson: (id: string) => void }) {
  const [query, setQuery] = useState("");
  const shown = useMemo(() => {
    const q = query.trim().toLocaleLowerCase();
    return q ? learn.glossary.filter((term) => `${term.term} ${term.text}`.toLocaleLowerCase().includes(q)) : learn.glossary;
  }, [learn, query]);
  return (
    <div className="guide-glossary">
      <label className="guide-search">
        <Search size={15} aria-hidden />
        <input autoFocus type="search" placeholder={t("Search the glossary")} aria-label={t("Search the glossary")} value={query} onChange={(e) => setQuery(e.target.value)} />
      </label>
      <dl className="guide-terms">
        {shown.map((term) => (
          <div key={term.id}>
            <dt>{term.term}</dt>
            <dd>
              {term.text}{" "}
              {term.lesson && (
                <button className="link-button" onClick={() => openLesson(term.lesson!)}>
                  {t("Lesson")}
                </button>
              )}
            </dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

/**
 * Learn: open at the list, at a lesson, or at the glossary. A lesson opened with `practice` false
 * (from Your first month) offers no Try it.
 */
export function LearnDialog({ start, close, budget }: { start: { lesson?: string; glossary?: boolean; practice?: boolean }; close: () => void; budget?: Budget }) {
  const learn = useLearn();
  const done = useGuideList("lessons");
  const actions = useGuideActions();
  const toast = useToast();
  // `practice` stays with the view it was opened at: a lesson chosen from the list offers Try it.
  const [view, setView] = useState<{ lesson?: string; glossary?: boolean; practice?: boolean }>(start);
  const [busy, setBusy] = useState(false);
  const lessons = learn?.tracks.flatMap((track) => track.lessons) ?? [];
  const lesson = view.lesson ? lessons.find((l) => l.id === view.lesson) : undefined;
  const practise = async (task?: string) => {
    setBusy(true);
    try {
      await startPractice(actions, budget?.currency, task);
      close();
    } catch (e) {
      toast({ message: errorText(e), tone: "error" });
      setBusy(false);
    }
  };
  const back = (
    <button className="link-button guide-back" onClick={() => setView({})}>
      <ChevronLeft size={15} aria-hidden className="guide-back-icon" /> {t("Learn")}
    </button>
  );
  const title = lesson?.title ?? (view.glossary ? t("Glossary") : t("Learn"));
  return (
    <Modal title={title} close={close} className="guide-learn">
      {!learn ? (
        <SlowSpinner className="guide-loading" label={t("Learn")} />
      ) : lesson ? (
        <>
          {back}
          <LessonBody
            key={lesson.id}
            cards={lesson.cards}
            question={lesson.question}
            close={() => setView({})}
            onFinished={() => addToList("lessons", lesson.id)}
            extra={
              lesson.task && view.practice !== false
                ? { label: t("Try it"), run: () => void practise(lesson.task) }
                : lesson.tour
                  ? {
                      label: t("Show me around"),
                      run: () => {
                        close();
                        startTour(lesson.tour!);
                      },
                    }
                  : undefined
            }
          />
        </>
      ) : view.glossary ? (
        <>
          {back}
          <Glossary learn={learn} openLesson={(id) => setView({ lesson: id })} />
        </>
      ) : (
        <div className="guide-learn-list">
          <button className="guide-practice" disabled={busy} onClick={() => void practise()}>
            <FlaskConical size={20} aria-hidden />
            <span>
              <strong>{t("Practice budget")}</strong>
              <small>{t("A budget to try things in, with tasks that check themselves.")}</small>
            </span>
            {busy ? <SlowSpinner size={14} label={t("Practice budget")} /> : <ChevronRight className="guide-chevron" size={16} aria-hidden />}
          </button>
          {learn.tracks.map((track) => (
            <section key={track.id} aria-labelledby={`track-${track.id}`}>
              <h3 id={`track-${track.id}`} className="guide-track">
                {track.title}
                <small>{t("{done} of {total}", { done: track.lessons.filter((l) => done.includes(l.id)).length, total: track.lessons.length })}</small>
              </h3>
              <ul className="guide-lessons">
                {track.lessons.map((l) => (
                  <LessonRow key={l.id} lesson={l} done={done.includes(l.id)} open={() => setView({ lesson: l.id })} />
                ))}
              </ul>
            </section>
          ))}
          <button className="guide-practice guide-glossary-row" onClick={() => setView({ glossary: true })}>
            <BookOpen size={18} aria-hidden />
            <span>
              <strong>{t("Glossary")}</strong>
              <small>{t("The words the app uses, in a line or two.")}</small>
            </span>
            <ChevronRight className="guide-chevron" size={16} aria-hidden />
          </button>
        </div>
      )}
    </Modal>
  );
}
