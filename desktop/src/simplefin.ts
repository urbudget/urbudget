import { engineCall as bank } from "./engineCall";
import { expand, type BankRow, type CompactReview } from "./bridge";
import type { ImportChoice } from "./BankImport";
import { bankImportStep, step, type Step } from "./steps";
import type { Saved } from "./useBudget";

/** An account at SimpleFIN Bridge, for choosing which budget account it fills. */
export type SimpleFinAccount = {
  id: string;
  name: string;
  /** The bank. */
  org: string;
  /** Its ISO code, or null for a currency of its own. */
  currency: string | null;
  balance: number | null;
  balanceDate: string | null;
};
export type SimpleFinStatus = {
  /** What protects the connection (Keychain, Windows encrypted storage), or null where bank sync isn't offered. */
  store: string | null;
  connected: boolean;
  /** As SimpleFIN last listed them this session; empty until it has. */
  accounts: SimpleFinAccount[];
  messages: string[];
  requestsToday: number;
  dailyLimit: number;
};
/** One linked account's part of a sync. */
export type AccountReview = {
  draftKey?: string | null;
  from?: string;
  accountId: string;
  /** The SimpleFIN account's name. */
  name: string;
  rows: BankRow[];
  balance: number | null;
  balanceDate: string | null;
  /** Why this account can't be reviewed. */
  error: string | null;
  /** How many holdings the bank sent for an investment account: with any, `holdings` brings them in. */
  holdings?: number;
};
export type Synced<Review = AccountReview> = {
  reviews: Review[];
  messages: string[];
  /** The day of the download; an imported account is synced through it. */
  through: string;
  requestsToday: number;
  dailyLimit: number;
};

/** An account's review as the runtime sends it: each list of possible matches once (`expand`). */
type CompactAccountReview = Omit<AccountReview, "rows"> & { rows: CompactReview["items"]; candidateSets?: CompactReview["candidateSets"] };

/** Bank sync through SimpleFIN Bridge (see ../crates/urbudget-services/src/simplefin.rs). */
export type BankPreview = { openingBalance:number|null; amount:number|null; example:string|null; from:string; count:number; requests:number };
export const simplefin = {
  preview: (id:string, from:string, flipSigns:boolean) => bank<BankPreview>("simplefin_preview", {id,from,flipSigns}),
  status: () => bank<SimpleFinStatus>("simplefin_status"),
  /** Claims a setup token (it works once) and lists the accounts. */
  connect: (token: string) => bank<SimpleFinStatus>("simplefin_connect", { token }),
  /** Lists the accounts again: one request. */
  refresh: () => bank<SimpleFinStatus>("simplefin_accounts"),
  disconnect: () => bank<SimpleFinStatus>("simplefin_disconnect"),
  /** Opens SimpleFIN Bridge's page for making a setup token. */
  openBridge: () => bank<void>("simplefin_open"),
  /**
   * Every linked account's review rows, checked against the saved budget, once the window's edits
   * are saved (`saved.read`). `refresh` downloads (one request, more for a long first sync); without
   * it the last download is checked again.
   */
  sync: async (saved: Saved, refresh: boolean): Promise<Synced> => {
    const synced = await saved.read<Synced<CompactAccountReview>>("simplefin_sync", { refresh });
    return {
      ...synced,
      reviews: synced.reviews.map(({ rows, candidateSets, ...review }) => ({ ...review, rows: expand({ items: rows, candidateSets: candidateSets ?? [] }) })),
    };
  },
  /** The edit step that imports the reviewed rows into `account`, as a bank file's are, and
   * records it as synced through `through` (the engine's `bankApply`). */
  importStep: (account: string, choices: ImportChoice[], through: string): Step =>
    step("bankApply", { ...(bankImportStep(account, choices) as { params: Record<string, unknown> }).params, through }),
  /**
   * Brings what the linked investment accounts hold into the budget, from the last download, as
   * one edit (`saved.commit`): the budget saved. A download that says what the last one did saves
   * nothing, and gives the budget back as it was.
   */
  holdings: async (saved: Saved) => (await saved.commit("simplefin_holdings")).budget,
};
