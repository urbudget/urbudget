// How the window reaches the search engine (Request 57; contract.md section 1). The real transport
// is the runtime's `search_*` methods, as the phones call them: `search_open` and `search_refresh`
// go through the bridge's one queue with the draft's patch, so they're ordered with draft writes;
// `search_query` is its own call, independent of the save queue. A typed double (double.ts) takes
// its place in tests.
import { engineAsk, engineCall } from "../bridge";
import type { Budget } from "../types";
import type {
  ClientSources,
  DraftPatch,
  Opened,
  RegistryExport,
  Resolved,
  SearchContext,
  SearchDestination,
  SearchPage,
  SearchRequest,
} from "./contract";

export type OpenArgs = { contract: number; context: SearchContext; sources?: ClientSources };
export type RefreshArgs = { session: string; context: SearchContext; patch?: DraftPatch | null; baseToken?: string; baseDraftGeneration?: number };

export interface SearchTransport {
  /** `budget` is the window's draft, sent as the bridge's patch; null with no budget open. */
  open(args: OpenArgs, budget: Budget | null): Promise<Opened>;
  query(context: SearchContext, request: SearchRequest): Promise<SearchPage>;
  refresh(args: RefreshArgs, budget: Budget | null): Promise<Opened>;
  sources(session: string, sources: ClientSources): Promise<{ contextKey: string }>;
  resolve(session: string, context: SearchContext, destination: SearchDestination): Promise<Resolved>;
  close(session: string): Promise<void>;
  registry(): Promise<RegistryExport>;
}

/** The runtime's methods, as contract.md names them. */
export const tauriTransport: SearchTransport = {
  open: (args, budget) => (budget ? engineAsk<Opened>(budget, "search_open", args) : engineCall<Opened>("search_open", args)),
  query: (context, request) => engineCall<SearchPage>("search_query", { context, request }),
  refresh: (args, budget) =>
    budget ? engineAsk<Opened>(budget, "search_refresh", args, undefined, "draftPatch") : engineCall<Opened>("search_refresh", args),
  sources: (session, sources) => engineCall<{ contextKey: string }>("search_sources", { session, sources }),
  resolve: (session, context, destination) => engineCall<Resolved>("search_resolve", { session, context, destination }),
  close: (session) => engineCall<void>("search_close", { session }).then(() => undefined),
  registry: () => engineCall<RegistryExport>("search_registry", { platform: "desktop" }),
};

let override: SearchTransport | null = null;

/** Tests put a transport in place; null goes back to Tauri's. */
export function setSearchTransport(transport: SearchTransport | null) {
  override = transport;
}

/** The transport in use: a test's, else Tauri's. */
export async function transport(): Promise<SearchTransport> {
  return override ?? tauriTransport;
}
