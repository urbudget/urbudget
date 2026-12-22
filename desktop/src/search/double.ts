// A typed stand-in for the search engine (Request 57), for tests only. It follows contract 2 to the
// letter on what the window can see: sessions, strictly increasing requests, the four-part binding
// of every page, the error prefixes, independent sources, answers as figures with sentence ids, and
// Hide amounts withholding memo excerpts. Its matching is deliberately simple (folded words over a fixed
// synthetic budget, the one in docs/plans/2026-12-17-search-review/search-sample.json): ranking,
// intents and the shared matcher are the engine's, and are tested there.
import registry from "../../../shared/fixtures/search-destinations.json";
import {
  CONTRACT_VERSION,
  ERRORS,
  type ClientSources,
  type Group,
  type GroupKind,
  type Opened,
  type RegistryExport,
  type Resolved,
  type SearchContext,
  type SearchDestination,
  type SearchHit,
  type SearchPage,
  type SearchRequest,
  type SourceState,
  type SourceStatus,
} from "./contract";
import type { OpenArgs, RefreshArgs, SearchTransport } from "./transport";
import { EngineError } from "../engineCall";

export const REGISTRY = registry as unknown as RegistryExport;

export type DoubleOptions = {
  /** Milliseconds before a call answers; by default at once. */
  delay?: (call: "open" | "query" | "refresh" | "resolve", request?: SearchRequest) => number;
  /** The budget source's state for every page (loading, partial, unavailable). */
  budgetState?: () => SourceState;
  /** Record ids `search_resolve` finds gone (a deleted receipt). */
  missing?: Set<string>;
};

export type DoubleCall = { call: string; session?: string; request?: number; text?: string; contextKey?: string; patch?: unknown; baseToken?: string };

export type SearchDouble = SearchTransport & {
  calls: DoubleCall[];
  sessions: Map<string, { last: number; key: string; epoch: number; language: string; budgetId?: string; sources?: ClientSources }>;
  options: DoubleOptions;
};

const sleep = (ms: number) => (ms > 0 ? new Promise((r) => setTimeout(r, ms)) : Promise.resolve());
/** The double's own contextKey: a hash of the context, as the engine's is of its JSON. */
function keyOf(context: SearchContext) {
  let h = 0x811c9dc5;
  for (const ch of JSON.stringify(context)) {
    h ^= ch.charCodeAt(0);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h.toString(16).padStart(8, "0");
}
export const fold = (text: string) =>
  text
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .replace(/ـ/g, "")
    .toLocaleLowerCase()
    .trim();
const words = (text: string) => fold(text).split(/\s+/).filter(Boolean);
const matches = (haystack: string, query: string) => {
  const h = fold(haystack);
  return words(query).every((w) => h.includes(w));
};
const reasonFor = (title: string, query: string): SearchHit["reason"] => {
  const t = fold(title),
    q = fold(query);
  return t === q ? "exact" : t.startsWith(q) ? "prefix" : "words";
};

// The sample budget's searchable records, as the engine's index would answer them on 17 December 2026.
const TRANSACTIONS = [
  { id: "mixed", date: "2026-12-12", accountId: "checking", payee: "Maple Market", memo: "Saturday", amount: -7240, lines: [{ lineKey: "mixed:0", categoryId: "food", amount: -5420 }, { lineKey: "mixed:1", categoryId: "home", amount: -1820 }], text: "apples soap Elm counter" },
  { id: "small", date: "2026-12-05", accountId: "checking", payee: "Maple Market", memo: "بَقَّالَة", amount: -2000, lines: [{ lineKey: "small:0", categoryId: "food", amount: -2000 }], text: "" },
  { id: "other", date: "2026-11-28", accountId: "checking", payee: "Maple Market Express", memo: "Café", amount: -1000, lines: [{ lineKey: "other:0", categoryId: "home", amount: -1000 }], text: "" },
  { id: "credit", date: "2026-12-13", accountId: "checking", payee: "Grove refund", memo: "Returned goods", amount: 1000, lines: [{ lineKey: "credit:0", categoryId: "food", amount: 1000 }], text: "" },
];
const CATEGORIES = [
  { id: "food", name: "Groceries", group: "Everyday", available: 13580 },
  { id: "home", name: "Household", group: "Everyday", available: 2180 },
  { id: "power", name: "Electricity", group: "Bills", available: 0 },
];
const ACCOUNTS = [
  { id: "checking", name: "Checking", balance: 59760 },
  { id: "savings", name: "Savings", balance: 5000 },
];
const LEARN = [
  { key: "term:available", kind: "term" as const, id: "available", title: "Available" },
  { key: "lesson:numbers", kind: "lesson" as const, id: "numbers", title: "Three numbers on every category" },
  { key: "lesson:adding", kind: "lesson" as const, id: "adding", title: "Adding what you spend" },
  { key: "term:split", kind: "term" as const, id: "split", title: "Split" },
  { key: "tour:reports", kind: "tour" as const, id: "reports", title: "Tour of Reports" },
];
const DECEMBER = { from: "2026-12-01", to: "2026-12-31", rule: "month", wholeMonths: true };

function spendingAnswer(token?: string): SearchHit {
  const ids = ["small", "mixed", "credit"];
  return {
    key: "answer:spending:food:2026-12",
    kind: "answer",
    reason: "intent",
    title: "Groceries",
    fields: { categoryId: "food", month: "2026-12" },
    answer: {
      intent: "spending",
      subject: { kind: "category", categoryId: "food" },
      period: DECEMBER,
      asOf: "2026-12-17",
      figures: [{ role: "spent", amount: 6420 }, { role: "count", count: 3 }],
      summary: "spentAcross",
      transactions: ids,
      lines: [{ lineKey: "small:0", categoryId: "food", amount: 2000 }, { lineKey: "mixed:0", categoryId: "food", amount: 5420 }, { lineKey: "credit:0", categoryId: "food", amount: -1000 }],
    },
    // An answer's evidence: exactly its ids, no filters (registry::contributions).
    destination: { key: "transactions.query", args: { transactionIds: ids, lineKeys: ["small:0", "mixed:0", "credit:0"], ...(token ? { revision: token } : {}) } },
    related: [
      { role: "howItAddsUp", destination: { key: "budget.explain", args: { categoryId: "food", month: "2026-12" } } },
      { role: "definition", destination: { key: "learn.item", args: { learnKind: "term", learnId: "available" } }, title: "Available" },
    ],
  };
}

function categoryHit(c: (typeof CATEGORIES)[number], reason: SearchHit["reason"]): SearchHit {
  return {
    key: `category:${c.id}`,
    kind: "category",
    reason,
    title: c.name,
    fields: { categoryId: c.id, path: [c.group, c.name], available: c.available, month: "2026-12" },
    destination: { key: "budget.category", args: { categoryId: c.id, month: "2026-12" } },
    related: [
      { role: "spendingThisMonth", link: { intent: "spending", subject: { kind: "category", categoryId: c.id }, period: DECEMBER } },
      { role: "howItAddsUp", destination: { key: "budget.explain", args: { categoryId: c.id, month: "2026-12" } } },
      { role: "activity", destination: { key: "budget.categoryActivity", args: { categoryId: c.id, month: "2026-12" } } },
    ],
  };
}

export function createDouble(options: DoubleOptions = {}): SearchDouble {
  const calls: DoubleCall[] = [];
  const sessions: SearchDouble["sessions"] = new Map();
  let next = 0;
  const wait = (call: "open" | "query" | "refresh" | "resolve", request?: SearchRequest) => sleep(options.delay?.(call, request) ?? 0);

  const open = async (args: OpenArgs): Promise<Opened> => {
    calls.push({ call: "open", contextKey: keyOf(args.context) });
    if (args.contract !== CONTRACT_VERSION) throw new EngineError(ERRORS.version, `expected ${CONTRACT_VERSION}`);
    await wait("open");
    const session = `s${++next}`;
    const key = keyOf(args.context);
    sessions.set(session, { last: 0, key, epoch: 1, language: args.context.language, budgetId: args.context.budget?.id, sources: args.sources });
    return { session, contextKey: key, languageEpoch: 1, budget: args.context.access === "open" || args.context.access === "practice" ? "complete" : "unavailable" };
  };

  const refresh = async (args: RefreshArgs): Promise<Opened> => {
    calls.push({ call: "refresh", session: args.session, patch: args.patch, baseToken: args.baseToken, contextKey: keyOf(args.context) });
    const s = sessions.get(args.session);
    if (!s) throw new EngineError(ERRORS.noSession, "unknown session");
    await wait("refresh");
    if (args.context.language !== s.language) {
      s.epoch++;
      s.language = args.context.language;
    }
    s.key = keyOf(args.context);
    s.budgetId = args.context.budget?.id;
    return { session: args.session, contextKey: s.key, languageEpoch: s.epoch, budget: "complete" };
  };

  const query = async (context: SearchContext, request: SearchRequest): Promise<SearchPage> => {
    calls.push({ call: "query", session: request.session, request: request.request, text: request.text });
    const s = sessions.get(request.session);
    if (!s) throw new EngineError(ERRORS.noSession, "unknown session");
    if (request.request <= s.last) throw new EngineError(ERRORS.staleRequest, `${request.request}`);
    if ((context.budget?.id ?? undefined) !== s.budgetId) throw new EngineError(ERRORS.staleContext, "budget");
    s.last = request.request;
    await wait("query", request);
    const latest = sessions.get(request.session);
    const superseded = !latest || latest.last !== request.request;
    const page = build(context, request, s.sources);
    return { ...page, session: request.session, request: request.request, contextKey: keyOf(context), languageEpoch: s.epoch, ...(superseded ? { superseded } : {}) };
  };

  function build(context: SearchContext, request: SearchRequest, sources?: ClientSources): Omit<SearchPage, "session" | "request" | "contextKey" | "languageEpoch"> {
    const text = request.text;
    const scope = request.scope;
    const privateRows = context.access === "open" || context.access === "practice";
    const budgetState: SourceState = privateRows ? (options.budgetState?.() ?? "complete") : "unavailable";
    const groups: Group[] = [];
    const titles = new Map(context.handlers.map((h) => [h.key, h]));
    const want = (kind: GroupKind) => (request.group ? request.group === kind : true) && inScope(kind, scope);
    const limit = request.group || scope !== "all" ? (request.pageSize ?? 50) : 3;
    const push = (kind: GroupKind, hits: SearchHit[], state: SourceState = "complete", seeAll?: SearchDestination) => {
      if (!want(kind)) return;
      if (!hits.length && state === "complete") return;
      groups.push({ kind, hits: hits.slice(0, limit), total: state === "complete" ? hits.length : undefined, more: hits.length > limit, state, ...(seeAll ? { seeAll } : {}) });
    };
    let best: SearchHit | undefined;
    const spending = request.link?.intent === "spending" || /spen[dt].*grocer|grocer.*spen[dt]/.test(fold(text));
    if (spending && privateRows && budgetState === "complete") best = spendingAnswer(context.budget?.token);
    else if (/^(balance|how much is in)\b/.test(fold(text)) && privateRows && budgetState === "complete")
      best = {
        key: "choices:balance",
        kind: "choices",
        reason: "intent",
        title: "Which account?",
        fields: {},
        choices: ACCOUNTS.map((a) => ({
          key: `account:${a.id}`,
          kind: "account" as const,
          reason: "intent" as const,
          title: a.name,
          fields: { accountId: a.id, available: a.balance },
          destination: { key: "accounts.register", args: { accountId: a.id } },
        })),
      };

    if (text.trim() && !spending) {
      // Budget rows: only with access, and only once the budget source answers.
      if (privateRows) {
        if (budgetState === "complete" || budgetState === "partial") {
          const payees = [...new Set(TRANSACTIONS.map((t) => t.payee))].filter((p) => matches(p, text));
          push(
            "payees",
            payees
              .sort((a, b) => a.length - b.length)
              .map((p) => ({
                key: `payee:${p}`,
                kind: "payee",
                reason: reasonFor(p, text),
                title: p,
                fields: { count: TRANSACTIONS.filter((t) => t.payee === p).length },
                destination: { key: "payees.history", args: { payee: p } },
                related: [{ role: "payeeRules", destination: { key: "payees.rules", args: { payee: p } } }],
              })),
            budgetState,
          );
          const tx = TRANSACTIONS.filter((t) => matches(`${t.payee} ${t.memo} ${t.text} ${(t.amount / 100).toFixed(2)}`, text));
          push(
            "transactions",
            tx.map((t) => {
              const memo = matches(t.memo, text) && !matches(t.payee, text);
              return {
                key: `transaction:${t.id}`,
                kind: "transaction",
                reason: "words",
                title: t.payee,
                fields: {
                  date: t.date,
                  accountId: t.accountId,
                  amount: t.amount,
                  lines: t.lines,
                  matched: memo ? "memo" : "payee",
                  // Hide amounts: a memo's text is withheld; the row says only that it matched.
                  ...(memo && !context.privacy.hideAmounts ? { excerpt: t.memo } : {}),
                },
                destination: { key: "transactions.focus", args: { transactionId: t.id, accountId: t.accountId, lineKeys: t.lines.map((l) => l.lineKey), ...(context.budget ? { revision: context.budget.token } : {}) } },
                related: [{ role: "payeeHistory", destination: { key: "payees.history", args: { payee: t.payee } } }],
              } satisfies SearchHit;
            }),
            budgetState,
            tx.length ? { key: "transactions.query", args: { text } } : undefined,
          );
          const views = (sources?.savedViews ?? []).filter((v) => matches(v.name, text));
          push(
            "savedViews",
            views.map((v) => ({
              key: `savedView:${v.id}`,
              kind: "savedView",
              reason: reasonFor(v.name, text),
              title: v.name,
              fields: {},
              destination: { key: v.broken ? "transactions.savedViewRepair" : "transactions.savedView", args: { savedViewId: v.id } },
            })),
          );
          push("categories", CATEGORIES.filter((c) => matches(`${c.name} ${c.group}`, text)).map((c) => categoryHit(c, reasonFor(c.name, text))), budgetState);
          push(
            "accounts",
            ACCOUNTS.filter((a) => matches(a.name, text)).map((a) => ({
              key: `account:${a.id}`,
              kind: "account",
              reason: reasonFor(a.name, text),
              title: a.name,
              fields: { accountId: a.id, available: a.balance, labels: { section: "cash" } },
              destination: { key: "accounts.register", args: { accountId: a.id } },
            })),
            budgetState,
          );
        } else if (budgetState === "loading" || budgetState === "unavailable") {
          for (const kind of ["payees", "transactions", "categories"] as GroupKind[]) push(kind, [], budgetState);
        }
      }
      // Go to: every destination this client handles, by its visible title or the registry's aliases.
      // Never one this platform opens only with an argument (requiredOn): Go to offers keys bare.
      const listed = REGISTRY.destinations.filter(
        (d) =>
          d.platforms.includes(context.platform) &&
          !d.requiredOn?.[context.platform]?.length &&
          !["record", "learn"].includes(d.kind) &&
          d.capabilities.every((c) => context.capabilities.includes(c)) &&
          titles.has(d.id) &&
          (privateRows || ["library", "learn", "settings", "account"].includes(d.area)),
      );
      const goTo = listed.flatMap((d) => {
        const title = titles.get(d.id)?.title ?? d.title;
        const byTitle = matches(title, text);
        const byAlias = !byTitle && d.aliases.some((a) => fold(a) === fold(text) || fold(a).startsWith(fold(text)));
        if (!byTitle && !byAlias) return [];
        return [{ key: `destination:${d.id}`, kind: "destination" as const, reason: byTitle ? reasonFor(title, text) : ("alias" as const), title, fields: {}, destination: { key: d.id, args: {} } }];
      });
      goTo.sort((a, b) => rank(a.reason) - rank(b.reason) || a.title.length - b.title.length);
      push("goTo", goTo);
      push(
        "learn",
        LEARN.filter((l) => matches(l.title, text)).map((l) => ({
          key: l.key,
          kind: l.kind,
          reason: reasonFor(l.title, text),
          title: l.title,
          fields: {},
          destination: { key: "learn.item", args: { learnKind: l.kind, learnId: l.id } },
        })),
      );
      if (!best) {
        const all = groups.flatMap((g) => (g.state === "complete" || g.state === "partial" ? g.hits : []));
        const top = [...all].sort((a, b) => rank(a.reason) - rank(b.reason))[0];
        if (top) {
          best = top;
          for (const g of groups) g.hits = g.hits.filter((h) => h.key !== top.key);
        }
      }
    }
    const sourceStates: SourceStatus[] = [
      { source: "app", state: "complete" },
      { source: "learn", state: "complete" },
      { source: "budget", state: budgetState },
      { source: "savedViews", state: privateRows ? "complete" : "unavailable" },
      { source: "attention", state: sources?.attention ? "complete" : "unavailable" },
    ];
    const suggestions = /\blast month\b/.test(fold(text))
      ? [{ kind: "period" as const, period: { from: "2026-11-01", to: "2026-11-30", rule: "lastMonth", wholeMonths: true }, phrase: "last month" }]
      : [];
    return {
      contract: CONTRACT_VERSION,
      interpretation: { catalogVersion: registry.catalogVersion, ...(spending ? { intent: "spending" as const, subject: { kind: "category" as const, categoryId: "food" }, period: DECEMBER } : {}), terms: words(text) },
      ...(best ? { best } : {}),
      groups: groups.filter((g) => g.hits.length || g.state !== "complete"),
      sources: sourceStates,
      ...(suggestions.length ? { suggestions } : {}),
    };
  }

  const resolve = async (session: string, context: SearchContext, destination: SearchDestination): Promise<Resolved> => {
    calls.push({ call: "resolve", session });
    if (!sessions.has(session)) throw new EngineError(ERRORS.noSession, "unknown session");
    await wait("resolve");
    const ids = [destination.args.transactionId, ...(destination.args.transactionIds ?? []), destination.args.categoryId, destination.args.accountId].filter(Boolean) as string[];
    if (ids.some((id) => options.missing?.has(id))) return { valid: false, destination, reason: "missing" };
    // What this platform needs beyond `required` (requiredOn), as the engine's resolve refuses it bare.
    const needs = REGISTRY.destinations.find((d) => d.id === destination.key)?.requiredOn?.[context.platform] ?? [];
    if (needs.some((name) => destination.args[name as keyof SearchDestination["args"]] === undefined)) return { valid: false, destination, reason: "capability" };
    if (!(context.access === "open" || context.access === "practice") && registry.destinations.find((d) => d.id === destination.key)?.kind === "record")
      return { valid: false, destination, reason: "access" };
    return { valid: true, destination };
  };

  return {
    calls,
    sessions,
    options,
    open,
    query,
    refresh,
    sources: async (session, sources) => {
      calls.push({ call: "sources", session });
      const s = sessions.get(session);
      if (!s) throw new EngineError(ERRORS.noSession, "unknown session");
      s.sources = sources;
      return { contextKey: s.key };
    },
    resolve,
    close: async (session) => {
      calls.push({ call: "close", session });
      sessions.delete(session);
    },
    registry: async () => REGISTRY,
  };
}

const RANK = { intent: 0, filter: 1, exact: 2, prefix: 3, words: 4, alias: 5 } as const;
const rank = (r: SearchHit["reason"]) => RANK[r];
function inScope(kind: GroupKind, scope: SearchRequest["scope"]) {
  if (scope === "all") return true;
  if (scope === "transactions") return kind === "payees" || kind === "transactions" || kind === "savedViews";
  if (scope === "goTo") return kind === "goTo";
  if (scope === "learn") return kind === "learn";
  return ["categories", "accounts", "bills", "loans", "holdings", "attention"].includes(kind);
}
