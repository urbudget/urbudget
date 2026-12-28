// Learn (docs/plans/learn-the-method-2.md, part 3): its own page in the sidebar, in two tabs. Lessons
// has the lesson to do next, practice, the weekly check-in and the tours, then every lesson in its
// track; Glossary has the words. And the dialog a lesson plays in, over whichever page opened it.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { ArrowLeftRight, AppWindow, BookOpen, CalendarCheck, Check, Compass, CreditCard, ExternalLink, FlaskConical, Map as MapIcon, Search, type LucideIcon } from "lucide-react";
import { api } from "./bridge";
import { errorText } from "./format";
import { Modal } from "./forms";
import { Example, exampleMoney, LessonBody, useLearn } from "./Guide";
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
import { HeaderSlot, SlowSpinner, Tabs, useToast } from "./ui";
import { getLanguage, msg, t, tn } from "./i18n";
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
    id = await api.createBudget(made, true);
    clearList("tasks");
  }
  practice.remember(id!, from);
  practice.pick(task ?? null);
  if (actions.budgetId !== id) await actions.openBudget(id!);
}

/** A track's picture, by the engine's id for it (guide/content.rs). */
const TRACK_ICONS: Record<string, LucideIcon> = { method: Compass, cards: CreditCard, money: ArrowLeftRight, app: AppWindow };

/** The method in a minute is How budgeting works, by the name its dialog has and played by it. */
const MINUTE = "minute";
const lessonTitle = (l: Lesson) => (l.id === MINUTE ? t("How budgeting works") : l.title);
const lessonDetail = (l: Lesson) => (l.id === MINUTE ? t("The method in five ideas, in about a minute.") : l.summary);
const playLesson = (l: Lesson) => (l.id === MINUTE ? openLesson("done") : openLearn(l.id));

/** How far along something is: a bar filled that far, and the count beside it. */
function Progress({ done, total }: { done: number; total: number }) {
  return (
    <span className={`learn-progress${done === total ? " full" : ""}`}>
      <span className="learn-bar" aria-hidden>
        <span style={{ width: `${total ? (done / total) * 100 : 0}%` }} />
      </span>
      <small>{t("{done} of {total}", { done, total })}</small>
    </span>
  );
}

/** A lesson in its track: its place there, ticked once done, and marked when it's the one to do next. */
function LessonRow({ lesson, number, done, next }: { lesson: Lesson; number: number; done: boolean; next: boolean }) {
  return (
    <button className="learn-lesson" onClick={() => playLesson(lesson)}>
      <span className={`guide-mark${done ? " done" : next ? " next" : ""}`} aria-hidden>
        {done ? <Check size={13} strokeWidth={2.5} /> : number}
      </span>
      <span className="learn-lesson-text">
        <strong>{lessonTitle(lesson)}</strong>
        <small>{lessonDetail(lesson)}</small>
      </span>
      {done && <span className="sr-only">{t("Done")}</span>}
    </button>
  );
}

/** A track: its name, how far along it is, and its lessons in order, two across where there's room. */
function Track({ track, done, next }: { track: Learn["tracks"][number]; done: string[]; next?: string }) {
  const Icon = TRACK_ICONS[track.id] ?? BookOpen;
  return (
    <section className="panel learn-track" aria-labelledby={`track-${track.id}`}>
      <header>
        <h3 id={`track-${track.id}`}>
          <Icon size={16} aria-hidden /> {track.title}
        </h3>
        <Progress done={track.lessons.filter((l) => done.includes(l.id)).length} total={track.lessons.length} />
      </header>
      <ol>
        {track.lessons.map((l, i) => {
          const row = <LessonRow lesson={l} number={i + 1} done={done.includes(l.id)} next={l.id === next} />;
          // Search's Start here lands on How budgeting works, whichever lesson is next.
          return l.id === MINUTE ? (
            <li key={l.id} data-search-anchor="learn.startHere">
              {row}
            </li>
          ) : (
            <li key={l.id}>{row}</li>
          );
        })}
      </ol>
    </section>
  );
}

/** The lesson to do next, large, beside the fullest example in it (or its first words, when it has none). */
function NextLesson({ lesson, track, number, first, budget }: { lesson: Lesson; track: Learn["tracks"][number]; number: number; first: boolean; budget?: Budget }) {
  const card = lesson.cards.reduce((best, c) => (c.rows.length > best.rows.length ? c : best), lesson.cards[0]);
  return (
    <section className="panel learn-next" aria-labelledby="learn-next">
      <div className="learn-next-text">
        <p className="guide-kicker">
          {track.title} · {t("{step} of {total}", { step: number, total: track.lessons.length })}
        </p>
        <h2 id="learn-next">{lessonTitle(lesson)}</h2>
        <p>{lessonDetail(lesson)}</p>
        <button className="primary" aria-describedby="learn-next" onClick={() => playLesson(lesson)}>
          {first ? t("Start here") : t("Continue")}
        </button>
      </div>
      {card && (
        <div className="learn-next-preview" aria-hidden>
          <div className="learn-peek">
            <strong>{card.title}</strong>
            {card.rows.length ? <Example card={card} show={(cents) => exampleMoney(cents, budget?.currency)} /> : <p>{card.text}</p>}
          </div>
        </div>
      )}
    </section>
  );
}

/** One of the page's other ways to learn: what it is, and at its foot what to press. */
function WayCard({ id, icon: Icon, title, detail, children }: { id: string; icon: LucideIcon; title: string; detail: string; children: ReactNode }) {
  return (
    <section className="panel learn-way" aria-labelledby={id}>
      <h2 id={id}>
        <Icon size={16} aria-hidden /> {title}
      </h2>
      <p>{detail}</p>
      <div className="learn-way-foot">{children}</div>
    </section>
  );
}

/** The words, each with what it means and the lesson that teaches it. */
function Glossary({ learn, focus = false }: { learn: Learn; focus?: boolean }) {
  const [query, setQuery] = useState("");
  const lessons = useMemo(() => new Map(learn.tracks.flatMap((track) => track.lessons).map((l) => [l.id, l])), [learn]);
  const shown = useMemo(() => {
    const lang = getLanguage();
    const q = query.trim().toLocaleLowerCase(lang);
    return q ? learn.glossary.filter((term) => `${term.term} ${term.text}`.toLocaleLowerCase(lang).includes(q)) : learn.glossary;
  }, [learn, query]);
  return (
    <section className="learn-glossary" aria-label={t("Glossary")}>
      <div className="learn-find">
        <label className="guide-search">
          <Search size={15} aria-hidden />
          <input autoFocus={focus} type="search" placeholder={t("Search the glossary")} aria-label={t("Search the glossary")} value={query} onChange={(e) => setQuery(e.target.value)} data-local-search />
        </label>
        <SearchEverywhere text={query} />
      </div>
      {shown.length ? (
        <dl className="panel learn-terms">
          {shown.map((term) => {
            const lesson = term.lesson ? lessons.get(term.lesson) : undefined;
            return (
              <div key={term.id} data-search-anchor={`learn.term:${term.id}`} tabIndex={-1}>
                <dt>{term.term}</dt>
                <dd>{term.text}</dd>
                {lesson && (
                  <dd className="learn-term-lesson">
                    <button className="link-button" aria-label={`${t("Lesson")}: ${lessonTitle(lesson)}`} onClick={() => playLesson(lesson)}>
                      <BookOpen size={13} aria-hidden />
                      {lessonTitle(lesson)}
                    </button>
                  </dd>
                )}
              </div>
            );
          })}
        </dl>
      ) : (
        <p className="panel learn-none">{t("No matches")}</p>
      )}
    </section>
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

/** The tours, by the page each one is of. */
const TOURS: { page: PageTour; name: string; title: string; detail: string }[] = [
  { page: "budget", name: msg("Budget"), title: msg("Tour of the Budget page"), detail: msg("Where things are on Budget, in five stops.") },
  { page: "transactions", name: msg("Transactions"), title: msg("Tour of Transactions"), detail: msg("Adding, finding and changing what you spend.") },
  { page: "accounts", name: msg("Accounts"), title: msg("Tour of Accounts"), detail: msg("Your accounts in the sidebar, and adding one.") },
  { page: "reports", name: msg("Reports"), title: msg("Tour of Reports"), detail: msg("Where the money went, and where you stand.") },
];

type LearnTab = "lessons" | "glossary";

/**
 * The Learn page. Lessons: the next one to do, then practice, the weekly check-in and the tours,
 * then all of them by track, and the website's guide at the end. Glossary: the words, with a
 * search. `focus` "glossary" opens there with its search ready (from a word's link elsewhere).
 */
export function LearnPage({ budget, focus, toBudget }: { budget?: Budget; focus?: "glossary" | null; toBudget: () => void }) {
  const learn = useLearn();
  const [tab, setTab] = useState<LearnTab>(focus === "glossary" ? "glossary" : "lessons");
  return (
    <div className="page learn-page">
      <HeaderSlot>
        <Tabs<LearnTab>
          label={t("Learn")}
          tabs={[
            { id: "lessons", label: t("Lessons") },
            { id: "glossary", label: t("Glossary") },
          ]}
          value={tab}
          onChange={setTab}
        />
      </HeaderSlot>
      {!learn ? (
        <SlowSpinner className="guide-loading" label={t("Learn")} />
      ) : tab === "glossary" ? (
        <Glossary learn={learn} focus={focus === "glossary"} />
      ) : (
        <Lessons learn={learn} budget={budget} toBudget={toBudget} />
      )}
    </div>
  );
}

/** The page's Lessons tab. */
function Lessons({ learn, budget, toBudget }: { learn: Learn; budget?: Budget; toBudget: () => void }) {
  const lessonsDone = useGuideList("lessons");
  const tasksDone = useGuideList("tasks");
  const actions = useGuideActions();
  const practicing = usePracticeOpen();
  const toast = useToast();
  const openGuide = useOpenGuide();
  const [busy, setBusy] = useState(false);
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
  const lessons = learn.tracks.flatMap((track) => track.lessons.map((lesson, i) => ({ lesson, track, number: i + 1 })));
  const isDone = (l: Lesson) => lessonsDone.includes(l.id);
  const next = lessons.find(({ lesson }) => !isDone(lesson));
  const total = learn.tasks.length;
  const done = learn.tasks.filter((task) => tasksDone.includes(task.id)).length;
  return (
    <>
      {next && <NextLesson {...next} first={next === lessons[0]} budget={budget} />}
      <div className="learn-ways">
        <WayCard id="learn-practice" icon={FlaskConical} title={t("Practice budget")} detail={t("A budget to try things in, with tasks that check themselves.")}>
          <button className="secondary" onClick={() => void practise()} disabled={busy} aria-describedby="learn-practice">
            {busy && <SlowSpinner size={14} label={t("Practice budget")} />}
            {t("Open")}
          </button>
          <small>{tn(total, "{done} of {total} task done", "{done} of {total} tasks done", { done, total })}</small>
        </WayCard>
        <WayCard id="learn-checkin" icon={CalendarCheck} title={t("Weekly check-in")} detail={t("Five steps, about ten minutes.")}>
          <button className="secondary" onClick={openCheckin}>
            {t("Do the weekly check-in")}
          </button>
        </WayCard>
        <WayCard id="learn-tours" icon={MapIcon} title={t("Tours")} detail={t("Show me around")}>
          {TOURS.map((tour) => (
            <button key={tour.page} className="secondary" aria-label={t(tour.title)} title={t(tour.detail)} onClick={() => startTour(tour.page)}>
              {t(tour.name)}
            </button>
          ))}
        </WayCard>
      </div>
      <section className="learn-lessons" aria-labelledby="learn-lessons">
        <header>
          <h2 id="learn-lessons">{t("Lessons")}</h2>
          <Progress done={lessons.filter(({ lesson }) => isDone(lesson)).length} total={lessons.length} />
        </header>
        {learn.tracks.map((track) => (
          <Track key={track.id} track={track} done={lessonsDone} next={next?.lesson.id} />
        ))}
      </section>
      <footer className="learn-more">
        <BookOpen size={16} aria-hidden />
        <span>{t("A short guide on urbudget.app: envelope budgeting in five steps, a first budget worked through, and a weekly routine.")}</span>
        <button type="button" className="link-button" onClick={openGuide}>
          <ExternalLink size={13} aria-hidden /> {t("Open the guide")}
        </button>
      </footer>
    </>
  );
}
