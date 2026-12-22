// The window's search session (Request 57; contract.md sections 1 and 3; plan section 5, "Snapshot
// and query lifecycle", client side). One session per window, held in memory only: query text,
// ids and results never go to localStorage, sessionStorage, history state or a log.
//
// - `search_open` prepares the session through the bridge's queue with the draft's patch.
// - `search_query` is its own invocation. A page is shown only when its session, request number,
//   contextKey and languageEpoch are those of the latest request (`accepts`).
// - Any change to the context (language, Hide amounts, the month, the page, the handler list) is
//   sent with `search_refresh` before the next query, so every query's context is the one the
//   session last answered with a contextKey; a language change bumps the epoch and starts a new
//   request, and replies from before are refused even after switching back.
// - `search_refresh` takes the records changed since the prepared revision after an edit, undo,
//   import or sync; `search_sources` runs when saved views or attention change; `search_resolve`
//   runs before a row opens; `search_close` releases everything.
import { codeOf } from "../engineCall";
import { diff } from "../patch";
import type { Budget } from "../types";
import {
  CONTRACT_VERSION,
  ERRORS,
  type ClientSources,
  type Opened,
  type Resolved,
  type SearchContext,
  type SearchDestination,
  type SearchPage,
  type SearchRequest,
} from "./contract";
import { transport, type SearchTransport } from "./transport";

/** What became of a query. */
export type QueryResult =
  | { kind: "page"; page: SearchPage }
  /** A newer request, context or language overtook it: nothing to show. */
  | { kind: "stale" }
  /** The engine couldn't answer (no session could be made, the contract differs, a read failed). */
  | { kind: "unavailable"; version?: boolean };

export type QueryInput = Omit<SearchRequest, "session" | "request">;

/** Request numbers only grow, across sessions too. */
let requests = 0;
const fingerprint = (context: SearchContext) => JSON.stringify(context);
const is = (e: unknown, code: string) => codeOf(e) === code;

export class SearchClient {
  private session: string | null = null;
  private contextKey = "";
  private languageEpoch = 0;
  private language = "";
  private sent = "";
  private context: SearchContext | null = null;
  /** The budget the session was prepared (or last refreshed) from, for the next refresh's patch. */
  private prepared: Budget | null = null;
  private preparedToken: string | undefined;
  private latest = 0;
  private refreshNumber = 0;
  private refreshing = 0;
  private sources: ClientSources | undefined;
  private opening: Promise<boolean> | null = null;
  private closed = false;

  constructor(private readonly pick: () => Promise<SearchTransport> = transport) {}

  /** The session in use, for tests and diagnostics (never logged). */
  get current() {
    return this.session ? { session: this.session, contextKey: this.contextKey, languageEpoch: this.languageEpoch, latest: this.latest } : null;
  }

  /**
   * Opens a session for `context` (or brings the open one up to it): `budget` is the window's draft
   * (null with no budget open). True when a session is ready.
   */
  async prepare(context: SearchContext, budget: Budget | null, sources?: ClientSources): Promise<boolean> {
    this.closed = false;
    if (sources) this.sources = sources;
    while (this.opening) await this.opening.catch(() => {});
    if (this.session && this.context?.budget?.id === context.budget?.id && this.context?.access === context.access) {
      if (!this.refreshing && fingerprint(context) === this.sent && budget === this.prepared) return true;
      return this.refresh(context, budget);
    }
    // Another budget, or another access to it: the old session's index goes first.
    if (this.session) await this.close();
    this.closed = false;
    const opening = (async () => {
      const t = await this.pick();
      const opened = await t.open({ contract: CONTRACT_VERSION, context, ...(this.sources ? { sources: this.sources } : {}) }, budget);
      if (this.closed) {
        await t.close(opened.session).catch(() => {});
        return false;
      }
      this.adopt(opened, context, budget);
      return true;
    })();
    this.opening = opening;
    try {
      return await opening;
    } finally {
      if (this.opening === opening) this.opening = null;
    }
  }

  private adopt(opened: Opened, context: SearchContext, budget: Budget | null) {
    this.session = opened.session;
    this.contextKey = opened.contextKey;
    // A new epoch, or a new language, makes every earlier reply stale.
    this.languageEpoch = opened.languageEpoch;
    this.language = context.language;
    this.sent = fingerprint(context);
    this.context = context;
    this.prepared = budget;
    this.preparedToken = context.budget?.token;
  }

  /**
   * Brings the session up to `context` and `budget`: the records changed since the prepared
   * revision when the saved token is the same one, otherwise (a revision gap) a rebuild.
   */
  async refresh(context: SearchContext, budget: Budget | null, retried = false): Promise<boolean> {
    if (!this.session) return this.prepare(context, budget);
    const session = this.session;
    const mine = ++this.refreshNumber;
    const overlapping = this.refreshing++ > 0;
    try {
      const t = await this.pick();
      if (this.closed || mine !== this.refreshNumber || this.session !== session) return false;
      const base = this.context?.budget;
      const sameBase = !overlapping && !!this.prepared && !!budget && base && this.preparedToken === context.budget?.token;
      const patch = sameBase ? (diff(this.prepared!, budget!) ?? {}) : undefined;
      const opened = await t.refresh(
        { session, context, ...(patch !== undefined ? { patch, baseToken: this.preparedToken, baseDraftGeneration: base?.draftGeneration } : {}) },
        budget,
      );
      if (this.closed || mine !== this.refreshNumber || this.session !== session) return false;
      // A language switch starts a new request number whatever the engine says of the epoch.
      if (context.language !== this.language) this.latest = ++requests;
      this.adopt(opened, context, budget);
      return true;
    } catch (e) {
      if (mine !== this.refreshNumber || this.session !== session) return false;
      // The engine took an older refresh after this one, the latest (refreshes without a budget
      // aren't sent in order): this one asks again, or nothing would bring the session up to date.
      if (is(e, ERRORS.staleContext)) return retried ? false : this.refresh(context, budget, true);
      if (is(e, ERRORS.noSession)) {
        this.session = null;
        return this.prepare(context, budget);
      }
      throw e;
    } finally {
      this.refreshing--;
    }
  }

  /** Sends the saved views and attention summary; the next page answers with them. */
  async setSources(sources: ClientSources): Promise<void> {
    this.sources = sources;
    if (!this.session) return;
    const t = await this.pick();
    // This reply echoes the key at the time sources were read. Only open and
    // refresh establish a new key, and either may finish before this reply.
    if (this.session) await t.sources(this.session, sources);
  }

  /**
   * Runs one query against the session as `context` and `budget` stand. Only the latest request's
   * page comes back as a page; one overtaken comes back stale.
   */
  async query(context: SearchContext, budget: Budget | null, input: QueryInput, retried = false): Promise<QueryResult> {
    try {
      if (!(await this.prepare(context, budget))) return { kind: "stale" };
    } catch (e) {
      return { kind: "unavailable", version: is(e, ERRORS.version) };
    }
    const request = ++requests;
    this.latest = request;
    const session = this.session!;
    const asked = this.context;
    const t = await this.pick();
    let page: SearchPage;
    try {
      page = await t.query(this.context!, { ...input, session, request });
    } catch (e) {
      if (is(e, ERRORS.staleRequest)) return { kind: "stale" };
      if (!retried && is(e, ERRORS.noSession)) {
        this.session = null;
        return this.query(context, budget, input, true);
      }
      if (!retried && is(e, ERRORS.staleContext)) {
        // A refresh since, or one still going, is newer than this query's context: asking again
        // would take the session back to it.
        if (request !== this.latest || this.refreshing > 0 || this.context !== asked) return { kind: "stale" };
        this.sent = "";
        return this.query(context, budget, input, true);
      }
      if (request !== this.latest) return { kind: "stale" };
      return { kind: "unavailable", version: is(e, ERRORS.version) };
    }
    return this.accepts(page) ? { kind: "page", page } : { kind: "stale" };
  }

  /** Whether `page` belongs to the latest request: its session, number, context and language. */
  accepts(page: SearchPage): boolean {
    return (
      !page.superseded &&
      !this.closed &&
      page.session === this.session &&
      page.request === this.latest &&
      page.contextKey === this.contextKey &&
      page.languageEpoch === this.languageEpoch
    );
  }

  /** Revalidates a row's destination before it opens (access, identity, capability, record ids). */
  async resolve(destination: SearchDestination): Promise<Resolved> {
    if (!this.session || !this.context) return { valid: false, destination, reason: "stale" };
    const t = await this.pick();
    return t.resolve(this.session, this.context, destination);
  }

  /** Releases the index and every private thing the session holds. */
  async close(): Promise<void> {
    this.closed = true;
    this.refreshNumber++;
    const session = this.session;
    this.session = null;
    this.context = null;
    this.prepared = null;
    this.preparedToken = undefined;
    this.sent = "";
    this.contextKey = "";
    if (!session) return;
    try {
      await (await this.pick()).close(session);
    } catch {
      // Nothing to keep: the engine drops an unknown session too.
    }
  }
}
