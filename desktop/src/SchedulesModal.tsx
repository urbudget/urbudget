import { useLayoutEffect, useRef, type ReactNode } from "react";
import { CornerDownLeft, Pause, Play, Plus, SkipForward, Trash2 } from "lucide-react";
import { Modal } from "./forms";
import { formatDate, money } from "./format";
import { frequencies } from "./Planning";
import { today, type Budget, type Schedule } from "./types";
import type { Upcoming } from "./Register";
import { api } from "./bridge";
import { t, tn } from "./i18n";
import { usePref } from "./prefs";
import { useFlip, useOpenWhenReady } from "./ui";
import { usePageData } from "./ui/page";
import { takeScheduleFocus } from "./search/requests";

/**
 * The engine's `schedulesSummary` (schedules.rs): the schedules still to come, and of the active
 * ones every occurrence due from today through `through` and not entered yet (earlier missed ones
 * too), what goes out and comes in, in all and by account. Positive amounts.
 */
export type SchedulesSummary = {
  today: string;
  through: string;
  active: number;
  paused: number;
  due: number;
  goingOut: number;
  comingIn: number;
  /** The same by account: a transfer is due, going out and coming in, in both of its accounts. */
  accounts: { accountId: string; due: number; comingIn: number; goingOut: number }[];
  /** Some schedule couldn't be followed through the window. */
  incomplete: boolean;
};
/** A register's next 30 days in the engine's figures: every account's, or one account's. */
export type ScheduledFigures = { goingOut: number; comingIn: number; due: number };

/** The next 30 days' scheduled figures for a register (`accountId` "all" for every account);
 * undefined until the engine has them. */
export function useScheduledFigures(budget: Budget, accountId: string): ScheduledFigures | undefined {
  const day = today();
  const page = usePageData<SchedulesSummary>(
    "schedulesSummary",
    day,
    async (signal) => api.schedulesSummary(budget, day, 30, signal),
    [budget],
  );
  const summary = page.data;
  if (!summary) return undefined;
  if (accountId === "all") return { goingOut: summary.goingOut, comingIn: summary.comingIn, due: summary.due };
  const own = summary.accounts.find((a) => a.accountId === accountId);
  return { goingOut: own?.goingOut ?? 0, comingIn: own?.comingIn ?? 0, due: own?.due ?? 0 };
}

/**
 * A register's scheduled transactions in one list (its Scheduled button): what's due in the next
 * 30 days, every schedule soonest first with paused ones after, and a way to add one. Each opens
 * in the schedule editor; the buttons on it enter, skip, pause or delete it.
 */
export function SchedulesModal({ ready = true, ...list }: Parameters<typeof SchedulesList>[0] & {
  /** What's in it is read: it opens then, as tall as it will be, rather than growing on screen. */
  ready?: boolean;
}) {
  return useOpenWhenReady(ready) ? <SchedulesList {...list} /> : null;
}

function SchedulesList({
  title,
  items,
  figures,
  showAccount,
  close,
  onEdit,
  onEnter,
  onSkip,
  onPause,
  onDelete,
  found,
}: {
  title: string;
  items: Upcoming[];
  /** The next 30 days in the engine's figures (useScheduledFigures); undefined while they're read. */
  figures?: ScheduledFigures;
  /** All transactions lists every account's, so each says whose it is. */
  showAccount: boolean;
  close: () => void;
  /** Opens a schedule in the editor, or a new one. */
  onEdit: (s?: Schedule) => void;
  onEnter: (u: Upcoming) => void;
  onSkip: (u: Upcoming) => void;
  onPause: (s: Schedule, paused: boolean) => void;
  onDelete: (u: Upcoming) => void;
  /** Under the schedules: payments that repeat and aren't scheduled yet (Repeating.tsx). */
  found?: ReactNode;
}) {
  const [enterDue] = usePref("enterDue");
  const list = [...items].sort(
    (a, b) => Number(a.s.paused) - Number(b.s.paused) || a.date.localeCompare(b.date),
  );
  const paused = list.filter((u) => u.s.paused).length;
  // Entered, skipped or paused, a schedule moves to its new date's place: it glides there, and
  // the others make room, rather than the list reshuffling under the pointer.
  const listRef = useRef<HTMLUListElement>(null);
  const shown = useRef(items);
  useFlip(listRef, shown.current !== items);
  useLayoutEffect(() => {
    shown.current = items;
  });
  useLayoutEffect(() => {
    // Search's way to a schedule (Request 57): at it, highlighted a moment, nothing selected.
    const request = takeScheduleFocus();
    if (!request) return;
    const row = listRef.current?.querySelector<HTMLElement>(`[data-schedule="${CSS.escape(request.scheduleId)}"]`);
    row?.scrollIntoView?.({ block: "center" });
    row?.classList.add("search-highlight");
    const timer = setTimeout(() => row?.classList.remove("search-highlight"), 2400);
    return () => clearTimeout(timer);
  }, []);
  return (
    <Modal title={title} close={close} wide className="schedules-modal">
      <div className="schedules-intro">
        <div className="figures" role="group" aria-label={t("Scheduled and the next 30 days")}>
          <div className="stat">
            <span>{t("Scheduled")}</span>
            <strong>
              {list.length - paused}
              {paused > 0 && <small> · {tn(paused, "{count} paused", "{count} paused")}</small>}
            </strong>
          </div>
          <div className="stat">
            <span>{t("Due in 30 days")}</span>
            <strong>{figures?.due ?? ""}</strong>
          </div>
          <div className="stat">
            <span>{t("Going out")}</span>
            <strong>{figures ? money(figures.goingOut) : ""}</strong>
          </div>
          <div className="stat">
            <span>{t("Coming in")}</span>
            <strong className={figures?.comingIn ? "positive" : ""}>{figures ? money(figures.comingIn) : ""}</strong>
          </div>
        </div>
        <button className="primary" onClick={() => onEdit()}>
          <Plus size={15} /> {t("New scheduled transaction")}
        </button>
      </div>
      <p className="help">
        {enterDue
          ? t("A transaction dated ahead waits here and is entered on its date, uncleared and waiting for approval; a repeating one carries on from there.")
          : t("A transaction dated ahead waits here until you enter it; a repeating one carries on from there.")}
      </p>
      {!list.length ? (
        <div className="schedules-empty">
          <h3>{t("Nothing scheduled")}</h3>
          <p>{t("Add a transaction with a later date, or choose how often it repeats, and it waits here.")}</p>
        </div>
      ) : (
        <ul ref={listRef} className="schedule-list" aria-label={t("Scheduled transactions")}>
          {list.map((u) => {
            const often = t(frequencies[u.s.frequency] ?? u.s.frequency);
            return (
              <li key={u.s.id} data-flip={u.s.id} data-schedule={u.s.id} data-due={u.date} className={u.s.paused ? "paused" : undefined}>
                <button className="schedule-main" onClick={() => onEdit(u.s)} title={t("Edit")}>
                  <span className="schedule-date">{formatDate(u.date)}</span>
                  <span className="schedule-name">{u.transfer?.label ?? u.payee}</span>
                  <span className="schedule-meta">
                    {u.s.paused && <span className="repeat-label paused-label">{t("Paused")}</span>}
                    <span className="repeat-label">{often}</span>
                    {[showAccount && u.account, u.category].filter(Boolean).join(" · ")}
                  </span>
                </button>
                <span className={`schedule-amount${u.amount > 0 ? " positive" : ""}`}>{money(u.amount)}</span>
                <span className="schedule-actions-row">
                  <button
                    className="icon-button"
                    aria-label={t("Enter {payee} now", { payee: u.payee })}
                    title={t("Enter now: adds it to the register dated today")}
                    onClick={() => onEnter(u)}
                  >
                    <CornerDownLeft size={15} />
                  </button>
                  <button
                    className="icon-button"
                    aria-label={t("Skip {payee} on {date}", { payee: u.payee, date: formatDate(u.date) })}
                    title={u.s.frequency === "never" ? t("Skip it: it won't be entered") : t("Skip {date}", { date: formatDate(u.date) })}
                    onClick={() => onSkip(u)}
                  >
                    <SkipForward size={15} />
                  </button>
                  <button
                    className="icon-button"
                    aria-label={u.s.paused ? t("Resume {payee}", { payee: u.payee }) : t("Pause {payee}", { payee: u.payee })}
                    title={u.s.paused ? t("Resume") : t("Pause")}
                    onClick={() => onPause(u.s, !u.s.paused)}
                  >
                    {u.s.paused ? <Play size={15} /> : <Pause size={15} />}
                  </button>
                  <button
                    className="icon-button danger-hover"
                    aria-label={t("Delete {payee}", { payee: u.payee })}
                    title={t("Delete")}
                    onClick={() => onDelete(u)}
                  >
                    <Trash2 size={15} />
                  </button>
                </span>
              </li>
            );
          })}
        </ul>
      )}
      {found}
    </Modal>
  );
}
