// Learn (docs/plans/learn-the-method-2.md, part 3): its own page in the sidebar, with How budgeting
// works to start, the lessons in four tracks, practice, the weekly check-in, the tours and the
// glossary; and the dialog a lesson plays in, over whichever page opened it.
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { BookOpen, CalendarCheck, Check, ChevronRight, ExternalLink, FlaskConical, Map as MapIcon, Search } from "lucide-react";
import { api } from "./bridge";
import { errorText } from "./format";
import { Modal } from "./forms";
import { LessonBody, useLearn } from "./Guide";
import { useOpenGuide } from "./HowThisWorks";
import {
  addToList,
  clearList,
  openCheckin,
  openLearn,
  openLesson,
  practice,
  startTour,
  useGuideActions,
  useGuideList,
  usePracticeOpen,
  type GuideActions,
  type Learn,
  type Lesson,
  type PageTour,
} from "./guideState";
import { SlowSpinner, useToast } from "./ui";
import { msg, t, tn } from "./i18n";
import { today, type Budget } from "./types";
import { SearchEverywhere } from "./search/SearchHost";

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

/** A row of the Learn page: ticked once done (a lesson) or with an icon (practice, a tour). */
function LearnRow({ title, detail, done, icon, open, busy = false }: { title: string; detail: string; done?: boolean; icon?: ReactNode; open: () => void; busy?: boolean }) {
  return (
    <li>
      <button className="guide-lesson-row" onClick={open} disabled={busy}>
        {icon ?? (
          <span className={`guide-done${done ? " on" : ""}`} aria-hidden>
            {done && <Check size={12} />}
          </span>
        )}
        <span>
          <strong>{title}</strong>
          <small>{detail}</small>
        </span>
        {busy ? <SlowSpinner size={14} label={title} /> : <ChevronRight className="guide-chevron" size={16} aria-hidden />}
        {done && <span className="sr-only">{t("Done")}</span>}
      </button>
    </li>
  );
}
const LessonRow = ({ lesson, done, open }: { lesson: Lesson; done: boolean; open: () => void }) => (
  <LearnRow title={lesson.title} detail={lesson.summary} done={done} open={open} />
);

function Glossary({ learn, openLesson, focus = false }: { learn: Learn; openLesson: (id: string) => void; focus?: boolean }) {
  const [query, setQuery] = useState("");
  const shown = useMemo(() => {
    const q = query.trim().toLocaleLowerCase();
    return q ? learn.glossary.filter((term) => `${term.term} ${term.text}`.toLocaleLowerCase().includes(q)) : learn.glossary;
  }, [learn, query]);
  return (
    <div className="guide-glossary">
      <label className="guide-search">
        <Search size={15} aria-hidden />
        <input autoFocus={focus} type="search" placeholder={t("Search the glossary")} aria-label={t("Search the glossary")} value={query} onChange={(e) => setQuery(e.target.value)} data-local-search />
      </label>
      <SearchEverywhere text={query} />
      <dl className="guide-terms">
        {shown.map((term) => (
          <div key={term.id} data-search-anchor={`learn.term:${term.id}`} tabIndex={-1}>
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
 * A lesson, over the page that opened it (the Learn page, a tip, Your first month, a page's ?):
 * its cards, its question, and Done back to that page. One opened with `practice` false (from
 * Your first month) offers no Try it: that milestone is done in the person's own budget.
 */
export function LessonDialog({ lesson: id, practice: offerPractice = true, close, budget }: { lesson: string; practice?: boolean; close: () => void; budget?: Budget }) {
  const learn = useLearn();
  const actions = useGuideActions();
  const toast = useToast();
  const lesson = learn?.tracks.flatMap((track) => track.lessons).find((l) => l.id === id);
  // A lesson that isn't there (an old link) closes rather than showing nothing.
  useEffect(() => {
    if (learn && !lesson) close();
  }, [learn, lesson]);
  const practise = async (task?: string) => {
    try {
      await startPractice(actions, budget?.currency, task);
      close();
    } catch (e) {
      toast({ message: errorText(e), tone: "error" });
    }
  };
  return (
    <Modal title={lesson?.title ?? t("Learn")} close={close} className="guide-learn">
      {lesson ? (
        <LessonBody
          key={lesson.id}
          cards={lesson.cards}
          question={lesson.question}
          close={close}
          onFinished={() => addToList("lessons", lesson.id)}
          extra={
            lesson.task && offerPractice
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
      ) : (
        <SlowSpinner className="guide-loading" label={t("Learn")} />
      )}
    </Modal>
  );
}

/** The tours, as the Learn page lists them. */
const TOURS: { page: PageTour; title: string; detail: string }[] = [
  { page: "budget", title: msg("Tour of the Budget page"), detail: msg("Where things are on Budget, in five stops.") },
  { page: "transactions", title: msg("Tour of Transactions"), detail: msg("Adding, finding and changing what you spend.") },
  { page: "accounts", title: msg("Tour of Accounts"), detail: msg("Your accounts in the sidebar, and adding one.") },
  { page: "reports", title: msg("Tour of Reports"), detail: msg("Where the money went, and where you stand.") },
];

/**
 * The Learn page: How budgeting works to start, the lessons, practice, the weekly check-in, the
 * tours and the glossary, and the website's guide at the end. `focus` "glossary" brings the
 * glossary into view with its search ready (from a word's link elsewhere).
 */
export function LearnPage({ budget, focus, toBudget }: { budget?: Budget; focus?: "glossary" | null; toBudget: () => void }) {
  const learn = useLearn();
  const lessonsDone = useGuideList("lessons");
  const tasksDone = useGuideList("tasks");
  const actions = useGuideActions();
  const practicing = usePracticeOpen();
  const toast = useToast();
  const openGuide = useOpenGuide();
  const [busy, setBusy] = useState(false);
  const glossary = useRef<HTMLElement>(null);
  useEffect(() => {
    if (focus === "glossary" && learn) glossary.current?.scrollIntoView?.({ block: "start" });
  }, [focus, !!learn]);
  const practise = async () => {
    // Already in it: back to its Budget, where the tasks are.
    if (practicing) return toBudget();
    setBusy(true);
    try {
      await startPractice(actions, budget?.currency);
    } catch (e) {
      toast({ message: errorText(e), tone: "error" });
    } finally {
      setBusy(false);
    }
  };
  if (!learn) return <SlowSpinner className="guide-loading" label={t("Learn")} />;
  const total = learn.tasks.length;
  const done = learn.tasks.filter((task) => tasksDone.includes(task.id)).length;
  return (
    <div className="page learn-page">
      <section className="learn-section" aria-labelledby="learn-start" data-search-anchor="learn.startHere" tabIndex={-1}>
        <h2 id="learn-start">{t("Start here")}</h2>
        <ul className="guide-lessons">
          <LearnRow title={t("How budgeting works")} detail={t("The method in five ideas, in about a minute.")} done={lessonsDone.includes("minute")} open={() => openLesson("done")} />
        </ul>
      </section>
      <section className="learn-section" aria-labelledby="learn-lessons">
        <h2 id="learn-lessons">{t("Lessons")}</h2>
        {learn.tracks.map((track) => {
          // The method in a minute is How budgeting works, under Start here: not listed twice.
          const lessons = track.lessons.filter((l) => l.id !== "minute");
          return (
            <section key={track.id} aria-labelledby={`track-${track.id}`}>
              <h3 id={`track-${track.id}`} className="guide-track">
                {track.title}
                <small>{t("{done} of {total}", { done: lessons.filter((l) => lessonsDone.includes(l.id)).length, total: lessons.length })}</small>
              </h3>
              <ul className="guide-lessons">
                {lessons.map((l) => (
                  <LessonRow key={l.id} lesson={l} done={lessonsDone.includes(l.id)} open={() => openLearn(l.id)} />
                ))}
              </ul>
            </section>
          );
        })}
      </section>
      <section className="learn-section" aria-labelledby="learn-practice">
        <h2 id="learn-practice">{t("Practice")}</h2>
        <ul className="guide-lessons">
          <LearnRow
            title={t("Practice budget")}
            detail={`${t("A budget to try things in, with tasks that check themselves.")} · ${tn(total, "{done} of {total} task done", "{done} of {total} tasks done", { done, total })}`}
            icon={<FlaskConical className="learn-icon" size={18} aria-hidden />}
            open={() => void practise()}
            busy={busy}
          />
        </ul>
      </section>
      <section className="learn-section" aria-labelledby="learn-checkin">
        <h2 id="learn-checkin">{t("Weekly check-in")}</h2>
        <ul className="guide-lessons">
          <LearnRow
            title={t("Do the weekly check-in")}
            detail={t("Five steps, about ten minutes.")}
            icon={<CalendarCheck className="learn-icon" size={18} aria-hidden />}
            open={openCheckin}
          />
        </ul>
      </section>
      <section className="learn-section" aria-labelledby="learn-tours">
        <h2 id="learn-tours">{t("Tours")}</h2>
        <ul className="guide-lessons">
          {TOURS.map((tour) => (
            <LearnRow key={tour.page} title={t(tour.title)} detail={t(tour.detail)} icon={<MapIcon className="learn-icon" size={18} aria-hidden />} open={() => startTour(tour.page)} />
          ))}
        </ul>
      </section>
      <section className="learn-section" aria-labelledby="learn-glossary" ref={glossary}>
        <h2 id="learn-glossary">{t("Glossary")}</h2>
        <Glossary learn={learn} openLesson={(id) => openLearn(id)} focus={focus === "glossary"} />
      </section>
      <footer className="learn-more">
        <BookOpen size={16} aria-hidden />
        <span>{t("A short guide on urbudget.app: envelope budgeting in five steps, a first budget worked through, and a weekly routine.")}</span>
        <button type="button" className="link-button" onClick={openGuide}>
          <ExternalLink size={13} aria-hidden /> {t("Open the guide")}
        </button>
      </footer>
    </div>
  );
}
