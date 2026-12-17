// How the window reaches the search engine (Request 57; contract.md section 1). The real transport
// is the `search_*` Tauri commands: `search_open` and `search_refresh` go through the bridge's one
// queue with the draft's patch, so they're ordered with draft writes; `search_query` is its own
// invocation, independent of the save queue. A typed double (double.ts) takes its place in tests,
// and behind the development flag VITE_SEARCH_DOUBLE=1 until the engine's commands are merged. It is
// never shipped: a production build always talks to Tauri.
import { invoke } from "@tauri-apps/api/core";
import { read, readAs } from "../bridge";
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
export type RefreshArgs = { session: string; context: SearchContext; patch?: DraftPatch | null; baseToken?: string };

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

/** The Tauri commands, as contract.md names them. Argument names are camelCase, as Tauri reads them. */
export const tauriTransport: SearchTransport = {
  open: (args, budget) => (budget ? read<Opened>(budget, "search_open", args) : invoke<Opened>("search_open", args)),
  query: (context, request) => invoke<SearchPage>("search_query", { context, request }),
  refresh: (args, budget) =>
    budget ? readAs<Opened>(budget, "search_refresh", args, "draftPatch") : invoke<Opened>("search_refresh", args),
  sources: (session, sources) => invoke<{ contextKey: string }>("search_sources", { session, sources }),
  resolve: (session, context, destination) => invoke<Resolved>("search_resolve", { session, context, destination }),
  close: (session) => invoke<void>("search_close", { session }).then(() => undefined),
  registry: () => invoke<RegistryExport>("search_registry", { platform: "desktop" }),
};

let override: SearchTransport | null = null;
let developmentDouble: Promise<SearchTransport> | null = null;

/** Tests (and the capture harness) put a transport in place; null goes back to the default. */
export function setSearchTransport(transport: SearchTransport | null) {
  override = transport;
}

/**
 * The transport in use: a test's, the development double (VITE_SEARCH_DOUBLE=1 in `vite dev` only),
 * else Tauri's. The double is loaded lazily so a production bundle never includes it.
 */
export async function transport(): Promise<SearchTransport> {
  if (override) return override;
  // Written out in full so Vite replaces it, and a production build drops the branch.
  if ((import.meta as unknown as { env: Record<string, unknown> }).env.DEV && (import.meta as unknown as { env: Record<string, unknown> }).env.VITE_SEARCH_DOUBLE === "1") {
    developmentDouble ??= import("./double").then((m) => m.createDouble());
    return developmentDouble;
  }
  return tauriTransport;
}
