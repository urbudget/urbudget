// Search UrBudget's dialog on the desktop (Request 57; plan sections 2, 3 and 6). Centred near the
// top: a live field first, scope tabs, removable chips, then one grouped grid of rows.
//
// Keyboard: the field is a labelled combobox over the grid. Up and Down move the active row
// (aria-activedescendant) while the keyboard stays in the field, so typing goes on at once; Enter
// opens the active row; Escape closes (never mid-composition). Tab and Shift+Tab cycle the field,
// the chosen scope tab, each chip's remove button, the active row's Related button when it has one,
// and Close, skipping what isn't there, and never leave the dialog.
//
// Rows: the best match first (an answer, a choice to make, or the top row), then up to three per
// group in All, each group expanding in place; Transactions has "See all matching transactions".
// Related is its own cell; its links open underneath as rows. Suggestions are offered, never
// applied without a choice. Loading, no matches and an unavailable source each read differently,
// and a partial or unavailable source never reads as all clear. The active row is the best match as
// slower groups arrive, unless another was moved to: that one keeps its place.
import { Fragment, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { ChevronDown, ChevronRight, Search, ShieldAlert, X } from "lucide-react";
import { formatDate } from "../format";
import { getDirection, t, tn } from "../i18n";
import { Amount, RevealButton, RevealScope, useAmountsHidden, useReveal } from "../ui/privacy";
import { BusyLabel } from "../ui";
import { AnswerSentence, GROUP_LABELS, kindLabel, periodText, relatedLabel, SCOPE_LABELS, type Names } from "./answers";
import {
  ALL_GROUP_ROWS,
  SCOPES,
  type FilterChip,
  type GroupKind,
  type QueryLink,
  type Related,
  type Scope,
  type SearchDestination,
  type SearchHit,
  type SearchPage,
  type Suggestion,
} from "./contract";
import type { QueryResult } from "./session";

/** What Back from a result puts back: the query, scope, expanded group, active row and scroll. */
export type SearchSnapshot = {
  text: string;
  scope: Scope;
  expanded: GroupKind | null;
  chips: FilterChip[];
  link: { link: QueryLink; label: string } | null;
  active: string | null;
  related: string | null;
  scroll: number;
};
/** A row the window offers before anything is typed (destinations and a contextual suggestion). */
export type ZeroRow = {
  key: string;
  title: string;
  detail?: string;
  section: "suggested" | "goTo" | "learn" | "setup";
  destination?: SearchDestination;
  /** A scoped search instead of a destination (Search this account, Search Learn). */
  search?: { scope: Scope; text?: string };
  link?: { link: QueryLink; label: string };
};
/** What opening something came to. */
export type OpenOutcome =
  | { kind: "opened" }
  /** The result changed or went: the page is asked again in place. */
  | { kind: "refreshed" }
  | { kind: "pick"; accounts: { id: string; name: string }[]; choose: (id: string) => Promise<OpenOutcome> };

export type SearchDialogProps = {
  /** Runs one query with the window's context as it is now. */
  run: (input: { text: string; scope: Scope; group?: GroupKind; filters?: FilterChip[]; link?: QueryLink }) => Promise<QueryResult>;
  names: Names;
  zero: (scope: Scope) => ZeroRow[];
  initial?: Partial<SearchSnapshot>;
  open: (destination: SearchDestination, snapshot: SearchSnapshot) => Promise<OpenOutcome>;
  close: () => void;
  /** Moves on when the budget or the context changes: the page is asked again. */
  refreshKey: number;
  /** Moves on when the shortcut is pressed inside search: the field takes the keyboard. */
  focusKey: number;
  /** Milliseconds between keystrokes and the query; tests use 0. */
  debounce?: number;
  /**
   * Whether a budget is open. Without one the budget's sources are unavailable by design (nothing
   * to search, access `noBudget`), so they never read as results missing or offer to search again.
   */
  budgetOpen?: boolean;
};

type Row = {
  id: string;
  key: string;
  section: string;
  kind: "hit" | "choice" | "prompt" | "more" | "seeAll" | "related" | "zero" | "suggestion" | "retry" | "pick";
  hit?: SearchHit;
  destination?: SearchDestination;
  relatedOf?: string;
  rel?: Related;
  zero?: ZeroRow;
  suggestion?: Suggestion;
  group?: GroupKind;
  account?: { id: string; name: string };
  total?: number;
};

const cleanId = (key: string) => `search-row-${key.replace(/[^A-Za-z0-9_-]/g, "_")}`;
const chipLabel = (chip: FilterChip, names: Names): string => {
  switch (chip.kind) {
    case "dateRange":
      return t("{from} to {to}", { from: formatDate(chip.from), to: formatDate(chip.to) });
    case "account":
      return names.account(chip.accountId) ?? t("Account");
    case "category":
      return names.category(chip.categoryId) ?? t("Category");
    case "payeeIs":
      return chip.payee;
    case "inflow":
      return t("Money in");
    case "outflow":
      return t("Money out");
    case "split":
      return t("Split transactions");
    case "transfer":
      return t("Transfers");
    case "needsCategory":
      return t("Needs a category");
    case "unapproved":
      return t("Unapproved");
    case "flagged":
      return t("Flagged");
  }
};
const suggestionLabel = (s: Suggestion) => {
  switch (s.kind) {
    case "correction":
      return t("Search for “{text}” instead", { text: s.text });
    case "period":
      return t("{phrase}: {range}", { phrase: s.phrase, range: periodText(s.period) });
    case "date":
      return t("{phrase} as a date", { phrase: s.phrase });
    case "filter":
      return t("Only {phrase}", { phrase: s.phrase });
  }
};

export function SearchDialog(props: SearchDialogProps) {
  const { run, names, zero, initial, open, close, refreshKey, focusKey, debounce = 40, budgetOpen = true } = props;
  const [text, setText] = useState(initial?.text ?? "");
  const [scope, setScope] = useState<Scope>(initial?.scope ?? "all");
  const [expanded, setExpanded] = useState<GroupKind | null>(initial?.expanded ?? null);
  const [chips, setChips] = useState<FilterChip[]>(initial?.chips ?? []);
  const [link, setLink] = useState<SearchSnapshot["link"]>(initial?.link ?? null);
  const [page, setPage] = useState<SearchPage | null>(null);
  /** The page under an expanded group, kept while the group's own page shows. */
  const [base, setBase] = useState<SearchPage | null>(null);
  const [status, setStatus] = useState<"idle" | "loading" | "ready" | "unavailable">("idle");
  const [active, setActive] = useState<string | null>(initial?.active ?? null);
  const [relatedOpen, setRelatedOpen] = useState<string | null>(initial?.related ?? null);
  const [picking, setPicking] = useState<Extract<OpenOutcome, { kind: "pick" }> | null>(null);
  const [notice, setNotice] = useState("");
  const [retry, setRetry] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const grid = useRef<HTMLDivElement>(null);
  const closeButton = useRef<HTMLButtonElement>(null);
  const tabs = useRef(new Map<Scope, HTMLButtonElement>());
  const restoreScroll = useRef<number | null>(initial?.scroll ?? null);
  const hidden = useAmountsHidden();
  const rtl = getDirection() === "rtl";
  const empty = !text.trim() && !chips.length && !link;

  // The window going to the background covers search while amounts are hidden (and ends reveals).
  const [away, setAway] = useState(false);
  useEffect(() => {
    const blur = () => setAway(true);
    const focus = () => setAway(false);
    window.addEventListener("blur", blur);
    window.addEventListener("focus", focus);
    return () => {
      window.removeEventListener("blur", blur);
      window.removeEventListener("focus", focus);
    };
  }, []);

  useEffect(() => {
    input.current?.focus();
  }, [focusKey]);

  // A change of the person's own is a new search, and an earlier notice no longer applies. The
  // query a notice itself asks again (retry) keeps it: it says why the rows changed.
  useEffect(
    () => setNotice(""),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [text, scope, expanded, JSON.stringify(chips), JSON.stringify(link)],
  );

  // Only reuse a collapsed page for the question that produced it. Group
  // expansion alone keeps that page, but a new chip or link invalidates it.
  useLayoutEffect(() => { setBase(null); }, [text, scope, chips, link]);

  // Each change asks again: the latest request alone is shown (session.ts refuses the rest).
  const query = useRef(0);
  useEffect(() => {
    const mine = ++query.current;
    if (empty) {
      setPage(null);
      setBase(null);
      setStatus("idle");
      return;
    }
    if (!page || status === "unavailable") setStatus("loading");
    let poll: ReturnType<typeof setTimeout> | undefined;
    let full = base;
    const ask = async () => {
      // A group shown in full with no page of every group under it (Back to search after Show
      // all): that page first, so the other groups come back with it, as they were.
      if (expanded && !full) {
        const all = await run({ text, scope, filters: chips.length ? chips : undefined, link: link?.link });
        if (mine !== query.current) return;
        if (all.kind === "page") {
          full = all.page;
          setBase(all.page);
        }
      }
      const result = await run({ text, scope, group: expanded ?? undefined, filters: chips.length ? chips : undefined, link: link?.link });
      if (mine !== query.current) return;
      if (result.kind === "stale") return;
      if (result.kind === "unavailable") {
        setStatus("unavailable");
        return;
      }
      setPage(result.page);
      if (!expanded) setBase(result.page);
      else if (full && full.contextKey !== result.page.contextKey) {
        // The other groups came from before the budget changed: the list shows every group again.
        setBase(null);
        setExpanded(null);
      }
      setStatus("ready");
      // A source still loading: ask again shortly; the active row keeps its place as rows arrive.
      if (result.page.sources.some((s) => s.state === "loading")) poll = setTimeout(() => void ask(), 300);
    };
    const timer = setTimeout(() => void ask(), debounce);
    return () => {
      ++query.current;
      clearTimeout(timer);
      if (poll) clearTimeout(poll);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [text, scope, expanded, JSON.stringify(chips), JSON.stringify(link), refreshKey, retry]);

  // The rows in display order, the keyboard's list.
  const rows = useMemo<Row[]>(() => {
    const out: Row[] = [];
    if (picking) {
      for (const account of picking.accounts) out.push({ id: cleanId(`pick:${account.id}`), key: `pick:${account.id}`, section: "pick", kind: "pick", account });
      return out;
    }
    if (empty) {
      for (const z of zero(scope)) out.push({ id: cleanId(`zero:${z.key}`), key: `zero:${z.key}`, section: z.section, kind: "zero", zero: z, destination: z.destination });
      return out;
    }
    if (status === "unavailable") {
      out.push({ id: cleanId("retry"), key: "retry", section: "state", kind: "retry" });
      return out;
    }
    if (!page) return out;
    const shown = expanded && base ? base : page;
    const withRelated = (row: Row) => {
      out.push(row);
      if (relatedOpen === row.key)
        for (const [i, rel] of (row.hit?.related ?? []).entries())
          out.push({ id: cleanId(`${row.key}:rel:${i}`), key: `${row.key}:rel:${i}`, section: row.section, kind: "related", rel, relatedOf: row.key, destination: rel.destination });
    };
    const best = page.best ?? (expanded ? base?.best : undefined);
    if (best) {
      if (best.kind === "choices") {
        out.push({ id: cleanId(best.key), key: best.key, section: "best", kind: "prompt", hit: best });
        for (const choice of best.choices ?? []) withRelated({ id: cleanId(`${best.key}/${choice.key}`), key: `${best.key}/${choice.key}`, section: "best", kind: "choice", hit: choice, destination: choice.destination });
      } else withRelated({ id: cleanId(best.key), key: best.key, section: "best", kind: "hit", hit: best, destination: best.destination });
    }
    for (const group of shown.groups) {
      const g = expanded === group.kind ? (page.groups.find((x) => x.kind === group.kind) ?? group) : group;
      const limit = expanded === g.kind || scope !== "all" ? g.hits.length : ALL_GROUP_ROWS;
      for (const hit of g.hits.slice(0, limit)) withRelated({ id: cleanId(`${g.kind}:${hit.key}`), key: `${g.kind}:${hit.key}`, section: g.kind, kind: "hit", hit, destination: hit.destination, group: g.kind });
      if (g.more && expanded !== g.kind && scope === "all")
        out.push({ id: cleanId(`more:${g.kind}`), key: `more:${g.kind}`, section: g.kind, kind: "more", group: g.kind, total: g.total });
      if (g.kind === "transactions" && g.seeAll) out.push({ id: cleanId("seeAll"), key: "seeAll", section: g.kind, kind: "seeAll", destination: g.seeAll, group: g.kind });
    }
    for (const [i, s] of (page.suggestions ?? []).entries()) out.push({ id: cleanId(`suggestion:${i}`), key: `suggestion:${i}:${s.kind}`, section: "suggestions", kind: "suggestion", suggestion: s });
    if (budgetOpen && page.sources.some((s) => s.state === "unavailable" && (s.source === "budget" || s.source === "savedViews")))
      out.push({ id: cleanId("retry"), key: "retry", section: "state", kind: "retry" });
    return out;
  }, [picking, empty, zero, scope, status, page, base, expanded, relatedOpen, budgetOpen]);

  // The active row: the best match, until the person moves to another. That one is kept while rows
  // arrive, until it's gone: by its key, or as the same result, now under its group rather than the
  // best match, or the best match itself.
  const moved = (r: Row) => r.kind === "hit" && !!r.hit && (r.section === "best" ? !!active?.endsWith(`:${r.hit.key}`) : r.hit.key === active);
  const chosen = active === null ? undefined : (rows.find((r) => r.key === active && r.kind !== "prompt") ?? rows.find(moved));
  const activeRow = chosen ?? rows.find((r) => r.kind !== "prompt") ?? null;
  useEffect(() => {
    if (activeRow && active !== null && activeRow.key !== active) setActive(chosen?.key ?? null);
  }, [activeRow?.key]);
  useLayoutEffect(() => {
    if (activeRow) document.getElementById(activeRow.id)?.scrollIntoView?.({ block: "nearest" });
  }, [activeRow?.id]);
  // Back puts the list where it was, once its rows are there.
  useLayoutEffect(() => {
    if (restoreScroll.current === null || !rows.length || !grid.current) return;
    grid.current.scrollTop = restoreScroll.current;
    restoreScroll.current = null;
  }, [rows.length]);

  const snapshot = useCallback(
    (): SearchSnapshot => ({ text, scope, expanded, chips, link, active: activeRow?.key ?? null, related: relatedOpen, scroll: grid.current?.scrollTop ?? 0 }),
    [text, scope, expanded, chips, link, activeRow?.key, relatedOpen],
  );

  const follow = async (outcome: OpenOutcome) => {
    if (outcome.kind === "pick") {
      setPicking(outcome);
      setActive(null);
    } else if (outcome.kind === "refreshed") {
      setPicking(null);
      setNotice(t("That result changed, so search looked again."));
      setRetry((n) => n + 1);
    }
  };
  const activate = async (row: Row | null) => {
    if (!row) return;
    switch (row.kind) {
      case "pick":
        if (picking && row.account) {
          const next = await picking.choose(row.account.id);
          if (next.kind !== "pick") setPicking(null);
          await follow(next);
        }
        return;
      case "more":
        setExpanded(row.group ?? null);
        return;
      case "retry":
        setRetry((n) => n + 1);
        return;
      case "suggestion": {
        const s = row.suggestion!;
        // A narrower question shows every group again: the expanded one's page was for the last.
        setExpanded(null);
        if (s.kind === "correction") setText((now) => now.replace(s.replaces, s.text));
        else if (s.kind === "period") setChips((now) => [...now, { kind: "dateRange", from: s.period.from, to: s.period.to }]);
        else if (s.kind === "date") {
          const day = `${s.year ?? new Date().getFullYear()}-${String(s.month).padStart(2, "0")}-${String(s.day).padStart(2, "0")}`;
          setChips((now) => [...now, { kind: "dateRange", from: day, to: day }]);
        } else setChips((now) => [...now, s.chip]);
        return;
      }
      case "related":
        if (row.rel?.link) {
          setLink({ link: row.rel.link, label: relatedLabel(row.rel) });
          setExpanded(null);
          setText("");
          setRelatedOpen(null);
          return;
        }
        break;
      case "zero":
        if (row.zero?.search) {
          setScope(row.zero.search.scope);
          if (row.zero.search.text !== undefined) setText(row.zero.search.text);
          return;
        }
        if (row.zero?.link) {
          setLink(row.zero.link);
          setExpanded(null);
          return;
        }
        break;
    }
    if (row.destination) await follow(await open(row.destination, snapshot()));
  };

  const move = (step: number) => {
    const list = rows.filter((r) => r.kind !== "prompt");
    if (!list.length) return;
    const at = activeRow ? list.findIndex((r) => r.key === activeRow.key) : -1;
    const next = list[(at + step + list.length) % list.length];
    setActive(next.key);
  };
  const relatedButton = () => (activeRow?.hit?.related?.length ? document.getElementById(`${activeRow.id}-related`) : null);

  const onFieldKey = (e: KeyboardEvent<HTMLInputElement>) => {
    // An input method's own keys: composition stays intact.
    if (e.nativeEvent.isComposing || e.keyCode === 229) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      move(e.key === "ArrowDown" ? 1 : -1);
    } else if (e.key === "Enter") {
      e.preventDefault();
      void activate(activeRow);
    } else if (e.key === "Backspace" && !text && chips.length) {
      setChips((now) => now.slice(0, -1));
      setExpanded(null);
    } else if (e.key === "Backspace" && !text && link) {
      setLink(null);
      setExpanded(null);
    }
  };
  const onDialogKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.nativeEvent.isComposing || e.keyCode === 229) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      if (picking) {
        setPicking(null);
        return;
      }
      close();
      return;
    }
    if (e.key !== "Tab") return;
    const panel = e.currentTarget;
    const order = [
      input.current,
      tabs.current.get(scope) ?? null,
      ...panel.querySelectorAll<HTMLElement>(".search-chip-remove"),
      ...panel.querySelectorAll<HTMLElement>(".search-reveal button"),
      relatedButton(),
      closeButton.current,
    ].filter((el): el is HTMLElement => !!el && el.isConnected);
    const at = order.indexOf(document.activeElement as HTMLElement);
    e.preventDefault();
    const next = at < 0 ? order[0] : order[(at + (e.shiftKey ? -1 : 1) + order.length) % order.length];
    next?.focus();
  };
  const onTabKey = (e: KeyboardEvent<HTMLButtonElement>, s: Scope) => {
    const forward = rtl ? "ArrowLeft" : "ArrowRight";
    const back = rtl ? "ArrowRight" : "ArrowLeft";
    if (e.key !== forward && e.key !== back) return;
    e.preventDefault();
    const i = SCOPES.indexOf(s);
    const next = SCOPES[(i + (e.key === forward ? 1 : -1) + SCOPES.length) % SCOPES.length];
    chooseScope(next);
    tabs.current.get(next)?.focus();
  };
  const chooseScope = (s: Scope) => {
    setScope(s);
    setExpanded(null);
  };

  const count = rows.filter((r) => r.kind === "hit" || r.kind === "choice").length;
  const sources = page?.sources ?? [];
  const incomplete = sources.some((s) => s.state !== "complete" && ((s.source === "budget" && budgetOpen) || s.source === "app" || s.source === "learn"));
  const loadingSource = sources.some((s) => s.state === "loading");
  const searching = status === "loading" || (status === "idle" && !page);
  // Said beside the tabs, where it moves nothing, and only once it has taken a moment.
  const working = picking || empty ? null
    : searching ? <BusyLabel busy idle={null} working={t("Searching…")} />
      : status !== "unavailable" && !count && !page?.best && loadingSource ? <BusyLabel busy idle={null} working={t("Still searching your budget…")} /> : null;
  const stateLine = (): ReactNode => {
    if (picking) return t("Which account?");
    if (empty) return null;
    if (searching) return null;
    if (status === "unavailable") return t("Search couldn't run just now.");
    if (!count && !page?.best) {
      if (loadingSource) return null;
      if (incomplete) return t("No matches so far. Some of your budget couldn't be searched.");
      // Only filters, with nothing typed: no empty quotes.
      const asked = text.trim() ? text : link?.label;
      return asked ? t("No matches for “{text}”.", { text: asked }) : t("No matches with these filters.");
    }
    if (incomplete) return t("Some results may be missing.");
    return null;
  };
  const announce = empty ? "" : status === "ready" ? tn(count, "{count} result", "{count} results") : "";
  const interpretation = page?.interpretation.period ? t("Period: {range}", { range: periodText(page.interpretation.period) }) : "";

  const sectionTitle = (section: string): string => {
    if (section === "best") return t("Best match");
    if (section === "suggestions") return t("Did you mean");
    if (section === "state" || section === "pick") return "";
    if (section === "suggested") return t("Suggested");
    if (section === "setup") return t("Get started");
    if (section in GROUP_LABELS) return t(GROUP_LABELS[section as GroupKind]);
    return "";
  };
  const sections: { section: string; rows: Row[] }[] = [];
  for (const row of rows) {
    const last = sections[sections.length - 1];
    if (last && last.section === row.section) last.rows.push(row);
    else sections.push({ section: row.section, rows: [row] });
  }

  return (
    <div
      className="search-shade"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) close();
      }}
    >
      <div className="search-dialog" role="dialog" aria-modal="true" aria-label={t("Search UrBudget")} onKeyDown={onDialogKey}>
        <div className="search-field">
          <Search size={17} aria-hidden />
          <input
            ref={input}
            role="combobox"
            aria-label={t("Search UrBudget")}
            aria-expanded={rows.length > 0}
            aria-controls="search-grid"
            aria-autocomplete="list"
            aria-activedescendant={activeRow ? `${activeRow.id}-main` : undefined}
            placeholder={t("Search UrBudget")}
            value={text}
            spellCheck={false}
            autoComplete="off"
            onChange={(e) => {
              setText(e.target.value);
              setExpanded(null);
              setRelatedOpen(null);
              setPicking(null);
              if (link && e.target.value) setLink(null);
              setActive(null);
            }}
            onKeyDown={onFieldKey}
          />
          <button ref={closeButton} className="icon-button search-close" aria-label={t("Close search")} onClick={close}>
            <X size={17} />
          </button>
        </div>
        <div className="search-scopes">
        <div role="tablist" aria-label={t("Search in")}>
          {SCOPES.map((s) => (
            <button
              key={s}
              ref={(el) => {
                if (el) tabs.current.set(s, el);
                else tabs.current.delete(s);
              }}
              role="tab"
              aria-selected={scope === s}
              aria-controls="search-grid"
              tabIndex={scope === s ? 0 : -1}
              className={scope === s ? "active" : undefined}
              onClick={() => chooseScope(s)}
              onKeyDown={(e) => onTabKey(e, s)}
            >
              {t(SCOPE_LABELS[s])}
            </button>
          ))}
        </div>
        <span className="search-working" role="status">{working}</span>
        </div>
        {(chips.length > 0 || link) && (
          <div className="search-chips" aria-label={t("Filters")} role="group">
            {link && (
              <span className="search-chip">
                {link.label}
                <button className="search-chip-remove" aria-label={t("Remove {name}", { name: link.label })} onClick={() => { setLink(null); setExpanded(null); }}>
                  <X size={12} aria-hidden />
                </button>
              </span>
            )}
            {chips.map((chip, i) => {
              const label = chipLabel(chip, names);
              return (
                <span className="search-chip" key={`${chip.kind}:${i}`}>
                  {label}
                  <button className="search-chip-remove" aria-label={t("Remove {name}", { name: label })} onClick={() => { setChips((now) => now.filter((_, j) => j !== i)); setExpanded(null); }}>
                    <X size={12} aria-hidden />
                  </button>
                </span>
              );
            })}
          </div>
        )}
        {interpretation && <p className="search-interpretation">{interpretation}</p>}
        {(stateLine() || notice) && (
          <p className="search-state" role="status">
            {notice || stateLine()}
          </p>
        )}
        <span className="sr-only" aria-live="polite">
          {announce}
        </span>
        <div ref={grid} id="search-grid" className="search-grid" role="grid" aria-label={t("Search results")}>
          {sections.map(({ section, rows: inSection }) => {
            const title = sectionTitle(section);
            const heading = `search-section-${section}`;
            return (
              <div key={section} role="rowgroup" aria-labelledby={title ? heading : undefined} className="search-section">
                {title && (
                  <div role="row" className="search-section-title">
                    <span role="columnheader" id={heading}>
                      {title}
                    </span>
                  </div>
                )}
                {inSection.map((row) => (
                  <Fragment key={row.hit?.kind === "answer" ? `${row.key}:${page?.request}` : row.key}>
                    <SearchRow
                      row={row}
                      names={names}
                      active={activeRow?.key === row.key}
                      relatedOpen={relatedOpen === row.key}
                      onActivate={() => {
                        setActive(row.key);
                        void activate(row);
                      }}
                      onRelated={() => setRelatedOpen((now) => (now === row.key ? null : row.key))}
                    />
                  </Fragment>
                ))}
              </div>
            );
          })}
        </div>
        {hidden && away && (
          <div className="search-cover" aria-hidden="true">
            <ShieldAlert size={22} />
          </div>
        )}
      </div>
    </div>
  );
}

function SearchRow({
  row,
  names,
  active,
  relatedOpen,
  onActivate,
  onRelated,
}: {
  row: Row;
  names: Names;
  active: boolean;
  relatedOpen: boolean;
  onActivate: () => void;
  onRelated: () => void;
}) {
  const hit = row.hit;
  const main = (): ReactNode => {
    switch (row.kind) {
      case "pick":
        return <span className="search-title">{row.account!.name}</span>;
      case "zero":
        return (
          <>
            <span className="search-title">{row.zero!.title}</span>
            {row.zero!.detail && <span className="search-detail">{row.zero!.detail}</span>}
          </>
        );
      case "more":
        return (
          <span className="search-more">
            <ChevronDown size={14} aria-hidden />
            {row.total !== undefined ? t("Show all {count}", { count: row.total }) : t("Show more")}
          </span>
        );
      case "seeAll":
        return <span className="search-more">{t("See all matching transactions")}</span>;
      case "retry":
        return <span className="search-more">{t("Try searching again")}</span>;
      case "suggestion":
        return <span className="search-title">{suggestionLabel(row.suggestion!)}</span>;
      case "related":
        return (
          <span className="search-related-link">
            <ChevronRight size={13} aria-hidden className="flip-rtl" />
            {relatedLabel(row.rel!)}
          </span>
        );
      case "prompt":
        return <span className="search-title">{hit!.title || t("Choose one")}</span>;
      default:
        return <HitText hit={hit!} names={names} />;
    }
  };
  const hasRelated = !!hit?.related?.length && row.kind !== "related";
  return (
    <div
      id={row.id}
      role="row"
      aria-selected={active}
      className={`search-row kind-${row.kind}${active ? " active" : ""}${hit?.fields.inactive ? " inactive" : ""}`}
    >
      <div
        id={`${row.id}-main`}
        role="gridcell"
        className="search-main"
        onMouseDown={(e) => e.preventDefault()}
        onClick={row.kind === "prompt" ? undefined : onActivate}
      >
        {main()}
      </div>
      {hasRelated && (
        <div role="gridcell" className="search-related-cell">
          <button
            id={`${row.id}-related`}
            className="link-button search-related"
            aria-expanded={relatedOpen}
            tabIndex={-1}
            onMouseDown={(e) => e.preventDefault()}
            onClick={onRelated}
          >
            {t("Related")}
          </button>
        </div>
      )}
    </div>
  );
}

/** Keep a reveal local to the answer the person chose. */
function AnswerText({ hit, names }: { hit: SearchHit; names: Names }) {
  const reveal = useReveal();
  return (
    <RevealScope revealed={reveal.revealed}>
      <span className="search-answer">
        <span className="search-title">{hit.title}</span>
        <AnswerSentence hit={hit} names={names} />
        {hit.answer?.period && <span className="search-detail">{periodText(hit.answer.period)}</span>}
      </span>
      {/* Inside the row's cell: showing the amounts mustn't also open the result. */}
      <span className="search-reveal" onClick={(e) => e.stopPropagation()}>
        <RevealButton revealed={reveal.revealed} onToggle={reveal.toggle} label={t("Show amounts in this answer")} />
      </span>
    </RevealScope>
  );
}

/** A result row's words: its title, kind and figures, masked while amounts are hidden. */
function HitText({ hit, names }: { hit: SearchHit; names: Names }) {
  const f = hit.fields;
  if (hit.kind === "answer") return <AnswerText hit={hit} names={names} />;
  const detail: ReactNode[] = [];
  if (hit.kind === "transaction") {
    if (f.date) detail.push(formatDate(f.date));
    if (f.accountId) detail.push(names.account(f.accountId) ?? "");
    if (f.matched === "memo")
      detail.push(
        f.excerpt ? (
          <span key="memo">{f.excerpt}</span>
        ) : (
          <span key="memo" className="search-memo" title={t("Memos can hold personal text, so they stay hidden while amounts are hidden.")}>
            {t("Matched memo")}
            <span className="sr-only"> {t("Memos can hold personal text, so they stay hidden while amounts are hidden.")}</span>
          </span>
        ),
      );
  }
  // A category's own place ("Snooze a target" for Rent) is under the whole of the category's path.
  else if (f.path?.length) detail.push((hit.kind === "destination" && f.categoryId ? f.path : f.path.slice(0, -1)).join(" › "));
  // The same symbol can be held in two accounts: the account tells the rows apart.
  else if (hit.kind === "holding" && f.accountId) detail.push(names.account(f.accountId) ?? "");
  else if (hit.kind === "destination" || hit.kind === "term" || hit.kind === "lesson" || hit.kind === "tour") {
    const crumb = hit.destination && names.crumb?.(hit.destination.key);
    if (crumb) detail.push(crumb);
  }
  const kind = kindLabel(hit);
  const figure = f.amount ?? (hit.kind === "category" || hit.kind === "account" ? f.available : undefined);
  return (
    <>
      <span className="search-title">
        {hit.title}
        {f.ordinal ? <span className="search-ordinal"> {f.ordinal}</span> : null}
      </span>
      {figure !== undefined && <Amount className="search-amount" value={figure} />}
      {(kind || detail.length > 0) && (
        <span className="search-detail">
          {[kind, ...detail].filter(Boolean).map((part, i) => (
            <Fragment key={i}>
              {i > 0 && " · "}
              {part}
            </Fragment>
          ))}
        </span>
      )}
    </>
  );
}
