// Search UrBudget's wire contract on the desktop (Request 57). These types mirror
// crates/urbudget-core/src/search/contract.rs field for field (every key camelCase); the prose
// contract is docs/plans/2026-12-17-search-review/contract.md. The Rust types are the source of
// truth: change them there first.
//
// Rules the window keeps with them:
// - A result opens through its registered `DestinationKey` and typed `args`, never a label, raw
//   text or list position (routes.ts).
// - Amounts are integer hundredths; this window formats and masks them (answers.tsx, Hide amounts).
// - A page is shown only if its session, request, contextKey and languageEpoch are the latest
//   request's (session.ts).
import type { HandoffChip } from "../registerHandoff";

export const CONTRACT_VERSION = 2;
/** Rows per group in All before the group is expanded. */
export const ALL_GROUP_ROWS = 3;

export type Platform = "desktop" | "ios" | "android";
export type Access = "open" | "practice" | "updateRequired" | "noBudget";

export type BudgetIdentity = { id: string; token: string; draftGeneration: number };
export type Formatting = { dateFormat?: string; decimal?: string };
export type Privacy = { hideAmounts: boolean };
export type HandlerInfo = { key: string; title?: string; breadcrumb?: string[] };
export type PageContext = { page: string; accountId?: string; categoryId?: string };
export type CalculationContext = { viewMonth: string; asOfMonth: string; asOfDate: string };

export type SearchContext = {
  scene: string;
  profile: string;
  budget?: BudgetIdentity;
  access: Access;
  platform: Platform;
  capabilities: string[];
  handlers: HandlerInfo[];
  language: string;
  attentionRevision?: string;
  formatting: Formatting;
  privacy: Privacy;
  calculation: CalculationContext;
  page: PageContext;
};

export type SavedViewRef = { id: string; name: string; account: string; broken: boolean };
export type Availability = "complete" | "partial" | "unavailable" | "unsupported";
/** What an attention group is about (`AttentionKind`). A client reports only its own four. */
export type AttentionKind =
  | "overspent"
  | "underfunded"
  | "overdueBills"
  | "needsCategory"
  | "unapproved"
  | "flagged"
  | "loanRepairs"
  | "fundingReview"
  | "incompleteForecast"
  | "syncReview"
  | "importReview"
  | "savedViewRepair"
  | "bankMessages";
/** One of this client's own attention groups: a typed summary with an opaque local handle (at most
 * 128 characters). The engine refuses unknown fields, so nothing else goes in. */
export type ClientAttentionGroup = {
  kind: "syncReview" | "importReview" | "savedViewRepair" | "bankMessages";
  availability: Availability;
  count?: number;
  /** A registered destination key; "" for the kind's default. */
  destination: string;
  handle: string;
};
/** The client's attention summary (contract 2): its own groups only; the budget's are Rust's. */
export type ClientAttentionState = {
  profileId: string;
  budgetId: string;
  sourceRevision: string;
  /** RFC 3339 instant. */
  asOf: string;
  groups: ClientAttentionGroup[];
};
export type ClientSources = { savedViews: SavedViewRef[]; attention?: ClientAttentionState };

export type Scope = "all" | "transactions" | "budget" | "goTo" | "learn";
export const SCOPES: Scope[] = ["all", "transactions", "budget", "goTo", "learn"];
export type GroupKind =
  | "payees"
  | "transactions"
  | "savedViews"
  | "categories"
  | "accounts"
  | "bills"
  | "loans"
  | "holdings"
  | "attention"
  | "goTo"
  | "learn";

/** The engine's FilterChip: the same tagged shape the register's handoff takes. */
export type FilterChip = HandoffChip;

export type IntentKey =
  | "spending"
  | "available"
  | "explain"
  | "define"
  | "howTo"
  | "open"
  | "payeeCategory"
  | "refunds"
  | "cardPayment"
  | "billsDue"
  | "shortBills"
  | "billPaid"
  | "loanPayoff"
  | "loanOwed"
  | "extraPayment"
  | "holding"
  | "attention"
  | "balance";

export type SubjectRef =
  | { kind: "category"; categoryId: string }
  | { kind: "subcategory"; categoryId: string; subcategoryId: string }
  | { kind: "group"; group: string }
  | { kind: "account"; accountId: string }
  | { kind: "payee"; payee: string }
  | { kind: "schedule"; scheduleId: string }
  | { kind: "loan"; accountId: string }
  | { kind: "holding"; accountId: string; symbol: string }
  | { kind: "term"; termId: string }
  | { kind: "lesson"; lessonId: string };

export type Period = { from: string; to: string; rule: string; wholeMonths: boolean };
export type QueryLink = { intent: IntentKey; subject?: SubjectRef; period?: Period };

export type SearchRequest = {
  session: string;
  request: number;
  text: string;
  link?: QueryLink;
  scope: Scope;
  filters?: FilterChip[];
  pageSize?: number;
  group?: GroupKind;
  cursor?: string;
};

export type Interpretation = {
  intent?: IntentKey;
  subject?: SubjectRef;
  period?: Period;
  filters?: FilterChip[];
  terms?: string[];
  catalogVersion: number;
};

export type SourceState = "loading" | "complete" | "partial" | "unavailable";
export type SourceKind = "app" | "learn" | "budget" | "savedViews" | "attention";
export type SourceStatus = { source: SourceKind; state: SourceState };
export type MatchReason = "intent" | "filter" | "exact" | "prefix" | "words" | "alias";
export type HitKind =
  | "answer"
  | "choices"
  | "transaction"
  | "payee"
  | "savedView"
  | "category"
  | "subcategory"
  | "group"
  | "account"
  | "schedule"
  | "loan"
  | "holding"
  | "moneyMove"
  | "note"
  | "attentionGroup"
  | "destination"
  | "lesson"
  | "term"
  | "tour"
  | "formTour"
  | "task";
export type MatchedField = "name" | "payee" | "memo" | "category" | "account" | "amount" | "date" | "note" | "text";
export type LineRef = { lineKey: string; categoryId?: string; subcategoryId?: string; amount: number };

export type HitFields = {
  date?: string;
  accountId?: string;
  categoryId?: string;
  subcategoryId?: string;
  path?: string[];
  ordinal?: number;
  amount?: number;
  available?: number;
  month?: string;
  count?: number;
  lines?: LineRef[];
  matched?: MatchedField;
  excerpt?: string;
  inactive?: boolean;
  labels?: Record<string, string>;
};

/** The contract's DestinationArgs. */
export type DestinationArgs = {
  accountId?: string;
  categoryId?: string;
  subcategoryId?: string;
  group?: string;
  month?: string;
  from?: string;
  to?: string;
  transactionId?: string;
  lineKeys?: string[];
  /** Authoritative when present: `[]` is an empty view, never the whole register. */
  transactionIds?: string[];
  payee?: string;
  scheduleId?: string;
  dueDate?: string;
  symbol?: string;
  savedViewId?: string;
  learnKind?: string;
  learnId?: string;
  anchor?: string;
  /** A client attention group's opaque member handle. */
  handle?: string;
  filters?: FilterChip[];
  text?: string;
  revision?: string;
};
export type SearchDestination = { key: string; args: DestinationArgs };

export type Related = { role: string; destination?: SearchDestination; link?: QueryLink; title?: string };
export type Figure = { role: string; amount?: number; count?: number; date?: string; subject?: SubjectRef; detail?: string };
export type Answer = {
  intent: IntentKey;
  subject?: SubjectRef;
  period?: Period;
  asOf: string;
  figures: Figure[];
  summary: string;
  transactions?: string[];
  lines?: LineRef[];
  partial?: boolean;
};

export type SearchHit = {
  key: string;
  kind: HitKind;
  reason: MatchReason;
  title: string;
  fields: HitFields;
  answer?: Answer;
  choices?: SearchHit[];
  destination?: SearchDestination;
  related?: Related[];
};

export type Group = {
  kind: GroupKind;
  hits: SearchHit[];
  total?: number;
  more: boolean;
  state: SourceState;
  seeAll?: SearchDestination;
};

export type Suggestion =
  | { kind: "correction"; text: string; replaces: string }
  | { kind: "period"; period: Period; phrase: string }
  | { kind: "date"; day: number; month: number; year?: number; phrase: string; dateFormat: string }
  | { kind: "filter"; chip: FilterChip; phrase: string };

export type SearchPage = {
  contract: number;
  session: string;
  request: number;
  contextKey: string;
  languageEpoch: number;
  interpretation: Interpretation;
  best?: SearchHit;
  groups: Group[];
  sources: SourceStatus[];
  suggestions?: Suggestion[];
  nextCursor?: string;
  superseded?: boolean;
};

export type Opened = { session: string; contextKey: string; languageEpoch: number; budget: SourceState };
export type ResolveReason = "access" | "budget" | "missing" | "capability" | "stale";
export type Resolved = { valid: boolean; destination: SearchDestination; reason?: ResolveReason };

/** The registry as `search_registry` and shared/fixtures/search-destinations.json give it. */
export type RegistrySpec = {
  id: string;
  group: GroupKind;
  area: string;
  kind: "page" | "setting" | "action" | "filter" | "record" | "learn";
  platforms: Platform[];
  capabilities: string[];
  required: string[];
  optional: string[];
  title: string;
  aliases: string[];
  /** What it needs on a platform beyond `required` (registry::NEEDS_ON): there it is never
   * offered by name alone, and resolving it bare is refused with `capability`. */
  requiredOn?: Partial<Record<Platform, string[]>>;
  /** Where it opens with no budget open (registry::WITHOUT_BUDGET). Absent: it needs a budget on
   * every platform, and `access: noBudget` never offers it. */
  withoutBudget?: Platform[];
};
export type RegistryExport = { contract: number; catalogVersion: number; capabilities: string[]; destinations: RegistrySpec[] };

/** The codes of the commands' refusals, as the envelope gives them (engineCall.ts `codeOf`). */
export const ERRORS = {
  staleRequest: "SEARCH_STALE_REQUEST",
  noSession: "SEARCH_NO_SESSION",
  staleContext: "SEARCH_STALE_CONTEXT",
  version: "SEARCH_VERSION",
  badDestination: "SEARCH_BAD_DESTINATION",
} as const;

/** The patch the desktop's bridge sends with a draft read (patch.ts). */
export type DraftPatch = unknown;
