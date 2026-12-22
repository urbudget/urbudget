// The window's one search host (Request 57; plan sections 2, 5 and 6): the shortcut, the
// launchers' way in, the dialog, the session's lifecycle, the trip to a result and Back from it.
// App renders it around the first-run, empty-library and app branches alike (never around loading
// or the setup walkthrough), so a launcher and ⌘K/Ctrl+K reach the same dialog everywhere.
//
// - ⌘K (macOS) or Ctrl+K opens search; pressed again inside search, the field takes the keyboard.
//   It isn't opened over an editor (exclusive form or inline edit), a multi-selection, a tour or a
//   blocking confirmation: it says why and leaves them as they are, so no draft is ever discarded.
// - Opening a result: `search_resolve` first (a changed one is asked again in place), then the
//   destination's handler (routes.ts). Search closes and the trip starts: Back (Alt+Left, ⌘[, the
//   mouse's back button) reopens search as it was: query, scope, group, active row, scroll. Closing
//   it then puts the window back where search was opened (screen, month, filters, the report and its
//   own Back). Going anywhere else ends the trip and the session.
// - The session closes when the budget closes or is replaced, access is lost or the profile
//   changes; it is refreshed with the draft's patch after edits, undo, Try again, imports and sync
//   (any new budget object) and on any change of context, language included.
// - Nothing about a search is stored: no query text or ids in storage, history state or logs.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Search } from "lucide-react";
import { getLanguage, t } from "../i18n";
import { amountsHidden } from "../privacy";
import { loadViews, problemsOf, type ViewScope } from "../savedViews";
import type { Budget } from "../types";
import { useBack, useToast } from "../ui";
import { useAmountsHidden } from "../ui/privacy";
import type { Attention } from "../needsCategory";
import { keyLabel, os, type Os } from "../platform";
import type { Names } from "./answers";
import type { ClientAttentionState, ClientSources, Scope, SearchContext, SearchDestination } from "./contract";
import { focusAnchor, onSearchRequest, requestSearch, type SearchRequestDetail } from "./requests";
import { ENGINE_ATTENTION, handlerList, HANDLERS, route, type RouteResult, type SearchNav } from "./routes";
import { SearchClient } from "./session";
import { SearchDialog, type OpenOutcome, type SearchSnapshot, type ZeroRow } from "./SearchDialog";
import "./search.css";

export type SearchBranch = "app" | "library" | "firstRun";

/** What the launchers use: open search from this control, and the shortcut's label. */
type Launcher = { open: (invoker?: HTMLElement | null) => void; shortcut: string; available: boolean };
const LauncherContext = createContext<Launcher>({ open: () => {}, shortcut: "", available: false });
export const useSearchLauncher = () => useContext(LauncherContext);
/** The shortcut as this system writes it: ⌘K on a Mac, Ctrl+K elsewhere. */
export const searchShortcut = () => keyLabel("Ctrl+K");
/**
 * Whether a key press is the search shortcut on [system]: ⌘K on macOS, Ctrl+K elsewhere (plan
 * section 3). On a Mac, Ctrl+K stays the text fields' own (delete to the end of the line).
 */
export function isSearchShortcut(e: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "shiftKey" | "altKey">, system: Os = os): boolean {
  const command = system === "macos" ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
  return command && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "k";
}

export type SearchHostProps = {
  branch: SearchBranch;
  nav: SearchNav;
  budget: Budget | null;
  budgetId: string;
  /** The budget's save token (`metadata.token`). */
  token: string;
  /** The practice budget is open. */
  practice: boolean;
  /** The signed-in profile's key (savedViews.profileKey), "local" without one. */
  profile: string;
  views: ViewScope | null;
  page: string;
  accountId?: string;
  categoryId?: string;
  /** The month the window shows, and today's (kept current: App's day moves on at midnight). */
  month: string;
  today: string;
  capabilities: string[];
  /** Why search can't open now (an editor, a selection, a tour, a confirmation), or null. */
  guard: () => string | null;
  /** Where the window is: changes when the person goes somewhere. */
  location: string;
  /** Where search was opened, and putting the window back there. */
  origin: () => unknown;
  restore: (origin: unknown) => void;
  /** A trip to a result is under way (App keeps a report's child as it is meanwhile). */
  onTrip: (active: boolean) => void;
  /** The client's own attention groups, when it has any. */
  attention?: () => ClientAttentionState["groups"];
  /** The shared attention read (attention.rs) for today: the budget's own groups open exactly its members. */
  readAttention?: () => Promise<Attention>;
  names: Names;
  children: ReactNode;
};

/** The budget object each draft generation was: a new object is a new generation. */
const generations = new WeakMap<object, number>();
let generation = 0;
const generationOf = (b: Budget | null) => {
  if (!b) return 0;
  let g = generations.get(b);
  if (g === undefined) generations.set(b, (g = ++generation));
  return g;
};

type Trip = { snapshot: SearchSnapshot; origin: unknown; landed: string | null; settled: boolean };

export function SearchHost(props: SearchHostProps) {
  const { branch, nav, budget, budgetId, profile, location, children } = props;
  const toast = useToast();
  const hidden = useAmountsHidden();
  const client = useMemo(() => new SearchClient(), []);
  const [open, setOpen] = useState<{ initial?: Partial<SearchSnapshot>; helpPage?: SearchRequestDetail["helpPage"] } | null>(null);
  const [focusKey, setFocusKey] = useState(0);
  const [trip, setTrip] = useState<Trip | null>(null);
  const invoker = useRef<HTMLElement | null>(null);
  const originAtOpen = useRef<unknown>(null);
  const latest = useRef(props);
  latest.current = props;

  const context = useCallback((): SearchContext => {
    const p = latest.current;
    return {
      scene: "main",
      profile: p.profile,
      ...(p.budget ? { budget: { id: p.budgetId, token: p.token, draftGeneration: generationOf(p.budget) } } : {}),
      access: p.budget ? (p.practice ? "practice" : "open") : "noBudget",
      platform: "desktop",
      capabilities: p.capabilities,
      handlers: handlerList(!!p.budget, p.capabilities),
      language: getLanguage(),
      formatting: {},
      privacy: { hideAmounts: amountsHidden() },
      calculation: { viewMonth: p.month, asOfMonth: p.today.slice(0, 7), asOfDate: p.today },
      page: { page: p.page, ...(p.accountId && p.accountId !== "all" ? { accountId: p.accountId } : {}), ...(p.categoryId ? { categoryId: p.categoryId } : {}) },
    };
  }, []);

  // Saved views and attention, sent when they differ from what the session has.
  const sentSources = useRef("");
  const sources = useCallback((): ClientSources => {
    const p = latest.current;
    const views = p.views && p.budget ? loadViews(p.views) : [];
    const out: ClientSources = {
      savedViews: views.map((v) => ({ id: v.id, name: v.name, account: v.account, broken: !!p.budget && problemsOf(v, p.budget).length > 0 })),
    };
    const groups = p.attention?.() ?? [];
    if (p.budget && groups.length)
      out.attention = { profileId: p.profile, budgetId: p.budgetId, sourceRevision: String(generationOf(p.budget)), asOf: new Date().toISOString(), groups };
    return out;
  }, []);
  const syncSources = useCallback(async () => {
    const next = sources();
    const json = JSON.stringify(next);
    if (json === sentSources.current) return;
    sentSources.current = json;
    await client.setSources(next).catch(() => {});
  }, [client, sources]);

  // The budget closing or being replaced, or another profile: the session and any trip end.
  const identity = `${budgetId}|${profile}|${budget ? "open" : "none"}`;
  const lastIdentity = useRef(identity);
  useEffect(() => {
    if (lastIdentity.current === identity) return;
    lastIdentity.current = identity;
    sentSources.current = "";
    void client.close();
    setTrip(null);
    setOpen(null);
  }, [identity, client]);
  useEffect(() => () => void client.close(), [client]);

  // Asked again whenever the budget object or the context changes while search is open.
  // The day too: past midnight, relative dates, due windows and this month's figures move on.
  const contextKey = `${generationOf(budget)}|${getLanguage()}|${hidden}|${props.page}|${props.accountId ?? ""}|${props.categoryId ?? ""}|${props.month}|${props.today}|${props.capabilities.join(",")}`;
  const [refreshKey, setRefreshKey] = useState(0);
  useEffect(() => setRefreshKey((n) => n + 1), [contextKey]);

  const start = useCallback(
    (detail: SearchRequestDetail = {}) => {
      if (open) {
        setFocusKey((n) => n + 1);
        return;
      }
      const reason = latest.current.guard();
      if (reason) {
        toast({ message: reason });
        return;
      }
      invoker.current = detail.invoker ?? (document.activeElement instanceof HTMLElement ? document.activeElement : null);
      originAtOpen.current = latest.current.origin();
      // A new search ends a trip in progress: its Back now belongs to this one.
      if (trip) {
        setTrip(null);
        latest.current.onTrip(false);
      }
      void syncSources();
      setOpen({ initial: { text: detail.text ?? "", scope: detail.scope ?? "all" }, helpPage: detail.helpPage });
    },
    [open, toast, trip, syncSources],
  );

  // ⌘K / Ctrl+K: inside a page's own search field, that field's text comes along (the field keeps it).
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!isSearchShortcut(e)) return;
      e.preventDefault();
      const el = document.activeElement;
      const local = el instanceof HTMLInputElement && el.closest(".search-box, [data-local-search]") ? el.value : undefined;
      start({ text: local, invoker: el instanceof HTMLElement ? el : null });
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [start]);
  useEffect(() => onSearchRequest((detail) => start(detail)), [start]);

  const giveFocusBack = () => {
    const el = invoker.current;
    invoker.current = null;
    if (el?.isConnected) setTimeout(() => el.focus({ preventScroll: true }));
  };
  const closeDialog = () => {
    setOpen(null);
    if (trip) {
      // Back reopened search over a result: closing it goes back where search was opened.
      latest.current.restore(trip.origin);
      setTrip(null);
      latest.current.onTrip(false);
    }
    giveFocusBack();
  };

  // A destination's handler, through the anchor it names.
  const routeNav = useMemo<SearchNav>(
    () => ({
      ...nav,
      page: (page, anchor) => {
        nav.page(page, anchor);
        if (anchor) void focusAnchor(anchor);
      },
      budget: (o) => {
        nav.budget(o);
        if (o.anchor) void focusAnchor(o.anchor);
      },
      register: (accountId, filter, anchor) => {
        nav.register(accountId, filter, anchor);
        if (anchor) void focusAnchor(anchor);
      },
      settings: (tab, anchor) => {
        nav.settings(tab, anchor);
        if (anchor) void focusAnchor(`settings.${anchor}`);
      },
      learnPage: (anchor) => {
        nav.learnPage(anchor);
        if (anchor) void focusAnchor(`learn.${anchor}`);
      },
    }),
    [nav],
  );

  const finish = (result: RouteResult, snapshot: SearchSnapshot): OpenOutcome => {
    if (result.kind === "missing") return { kind: "refreshed" };
    if (result.kind === "pickAccount") {
      const accounts = latest.current.nav.accounts(result.need).filter((a) => !result.only || result.only.includes(a.id));
      return { kind: "pick", accounts, choose: async (id) => finish(result.then(id), snapshot) };
    }
    // Opened: search steps aside, and Back brings it back as it was.
    setTrip({ snapshot, origin: originAtOpen.current, landed: null, settled: false });
    latest.current.onTrip(true);
    setOpen(null);
    return { kind: "opened" };
  };
  const openDestination = async (destination: SearchDestination, snapshot: SearchSnapshot, fromPage: boolean): Promise<OpenOutcome> => {
    let target = destination;
    if (fromPage) {
      const resolved = await client.resolve(destination).catch(() => null);
      if (!resolved?.valid) return { kind: "refreshed" };
      target = resolved.destination;
    }
    if (ENGINE_ATTENTION.includes(target.key)) {
      // The shared read's group as it is now, opened member for member; gone or unreadable: look again.
      const read = await latest.current.readAttention?.().catch(() => null);
      const group = read?.groups.find((g) => g.destination === target.key);
      if (!group || group.availability === "unavailable" || !group.members.length) return { kind: "refreshed" };
      // The read is today's month; another month's categories are that month's own view.
      const otherMonth = !!target.args.month && target.args.month !== read!.month;
      return finish(route(target, routeNav, otherMonth ? undefined : group), snapshot);
    }
    return finish(route(target, routeNav), snapshot);
  };

  // Where the trip landed; going anywhere else afterwards ends it, and the session with it.
  useEffect(() => {
    if (!trip || open) return;
    if (!trip.settled) {
      if (trip.landed !== location) setTrip({ ...trip, landed: location });
      return;
    }
    if (location !== trip.landed) {
      setTrip(null);
      latest.current.onTrip(false);
      void client.close();
      sentSources.current = "";
    }
  }, [location, trip, open, client]);
  useEffect(() => {
    if (!trip || trip.settled) return;
    const timer = setTimeout(() => setTrip((now) => (now && !now.settled ? { ...now, settled: true } : now)), 400);
    return () => clearTimeout(timer);
  }, [trip]);
  useBack(trip && !open ? () => {
    const reason = latest.current.guard();
    if (reason) toast({ message: reason });
    else setOpen({ initial: trip.snapshot });
  } : null);

  const zero = useCallback(
    (scope: Scope): ZeroRow[] => zeroRows(latest.current, scope, open?.helpPage),
    [open?.helpPage],
  );
  const launcher = useMemo<Launcher>(() => ({ open: (el) => start({ invoker: el }), shortcut: searchShortcut(), available: true }), [start]);

  return (
    <LauncherContext.Provider value={launcher}>
      {children}
      {open && (
        <SearchDialog
          key={branch}
          run={(input) => client.query(context(), latest.current.budget, { ...input })}
          names={props.names}
          zero={zero}
          initial={open.initial}
          open={(destination, snapshot) => openDestination(destination, snapshot, !isZero(destination, snapshot))}
          close={closeDialog}
          refreshKey={refreshKey}
          focusKey={focusKey}
          budgetOpen={!!props.budget}
        />
      )}
    </LauncherContext.Provider>
  );
}

/** A destination from the zero-query rows (the window's own) isn't resolved: no page made it. */
const isZero = (_d: SearchDestination, s: SearchSnapshot) => !s.text.trim() && !s.chips.length && !s.link;

/**
 * Before anything is typed: where people go, and one suggestion from where search was opened. No
 * history of searches, ever. Without a budget, only setup and guidance.
 */
export function zeroRows(p: SearchHostProps, scope: Scope, helpPage?: SearchRequestDetail["helpPage"]): ZeroRow[] {
  const row = (key: string, section: ZeroRow["section"], extra: Partial<ZeroRow> = {}): ZeroRow | null => {
    const h = HANDLERS[key];
    if (!h || (!p.budget && h.needsBudget !== false)) return null;
    return { key, title: t(h.title), section, destination: { key, args: {} }, ...(h.breadcrumb ? { detail: h.breadcrumb.map((b) => t(b)).join(" › ") } : {}), ...extra };
  };
  const out: (ZeroRow | null)[] = [];
  if (!p.budget) {
    out.push(row("library.create", "setup"), row("library.open", "setup"), row("library.practice", "setup"), row("learn.home", "learn"), row("learn.startHere", "learn"));
    return out.filter((r): r is ZeroRow => !!r);
  }
  if (scope === "learn" || helpPage) {
    if (helpPage) out.push({ key: `help:${helpPage}`, title: t("Help with this page"), section: "suggested", destination: { key: "help.contextual", args: { anchor: helpPage } } });
    out.push(row("learn.home", "learn"), row("learn.startHere", "learn"), row("learn.checkin", "learn"));
    return out.filter((r): r is ZeroRow => !!r);
  }
  // The suggestion: from the page search was opened on.
  if (p.page === "transactions" && p.accountId && p.accountId !== "all")
    out.push({ key: "searchAccount", title: t("Search this account's transactions"), section: "suggested", search: { scope: "transactions" } });
  else if (p.page === "budget" && p.categoryId)
    out.push({
      key: "spendingThisMonth",
      title: t("Spending this month"),
      detail: p.names.category(p.categoryId),
      section: "suggested",
      link: {
        link: { intent: "spending", subject: { kind: "category", categoryId: p.categoryId }, period: { from: `${p.month}-01`, to: monthEnd(p.month), rule: "month", wholeMonths: true } },
        label: t("Spending this month"),
      },
    });
  else if (p.page === "learn") out.push({ key: "searchLearn", title: t("Search Learn"), section: "suggested", search: { scope: "learn" } });
  const goTo = ["budget.month", "transactions.all", "transactions.add", "reports.overview", "transactions.needsCategory", "learn.home", "settings.shortcuts"];
  // Needs a category through today, as the engine dates its own: the list is what Budget counts.
  for (const key of goTo) out.push(row(key, "goTo", key === "transactions.needsCategory" ? { destination: { key, args: { to: p.today } } } : {}));
  return out.filter((r): r is ZeroRow => !!r);
}
const monthEnd = (month: string) => {
  const [y, m] = month.split("-").map(Number);
  return `${month}-${String(new Date(y, m, 0).getDate()).padStart(2, "0")}`;
};

/** The sidebar's search field (expanded) or magnifier (collapsed), and the top row's where there's no sidebar. */
export function SearchLauncher({ variant }: { variant: "field" | "icon" | "top" }) {
  const { open, shortcut, available } = useSearchLauncher();
  if (!available) return null;
  const label = t("Search UrBudget");
  if (variant === "icon")
    return (
      <button className="icon-button search-launcher-icon" aria-label={label} aria-keyshortcuts={os === "macos" ? "Meta+K" : "Control+K"} title={`${label} (${shortcut})`} onClick={(e) => open(e.currentTarget)}>
        <Search size={17} aria-hidden />
      </button>
    );
  return (
    <button
      className={`search-launcher${variant === "top" ? " search-launcher-top" : ""}`}
      aria-keyshortcuts={os === "macos" ? "Meta+K" : "Control+K"}
      // The shortcut in the tooltip and the accessible description at every width: the field's own
      // ⌘K is hidden from screen readers and cut off when the sidebar is narrow.
      title={`${label} (${shortcut})`}
      onClick={(e) => open(e.currentTarget)}
    >
      <Search size={15} aria-hidden />
      <span className="search-launcher-label">{label}</span>
      <kbd aria-hidden>{shortcut}</kbd>
    </button>
  );
}

/**
 * Under a page's own search field: the same words in all of UrBudget. Only the field's text goes
 * along; the field keeps its own text and state.
 */
export function SearchEverywhere({ text }: { text: string }) {
  const { available } = useSearchLauncher();
  if (!available || !text.trim()) return null;
  return (
    <button className="link-button search-everywhere" onClick={(e) => requestSearch({ text, invoker: e.currentTarget })}>
      <Search size={13} aria-hidden /> {t("Search all of UrBudget")}
    </button>
  );
}
