/*
 * Brief 06 (Request 36): one quote for every loan screen. The header, the category's loan card,
 * the planner, the plan form, the payment form and the comparison all read the engine's loan
 * reads (loan_reads.rs, loan_views.rs) for the same day, and save through its typed writes
 * (loan_writes.rs) with brief 01's review. Nothing here works a figure out itself.
 */
import { api } from "./bridge";
import { useMeanwhile, usePageData } from "./ui";
import { formatDate, money, monthName } from "./format";
import { today, type Budget, type LoanProjection, type LoanTerms, type Transaction } from "./types";
import { msg, t, tc } from "./i18n";

export type PlanMode = "required" | "monthly" | "deadline";
/** `loans[].payoffPlan` (loan_records.rs). Unknown keys are kept by the engine. */
export type PayoffPlan = {
  version: 1;
  effectiveMonth: string;
  firstDueDate: string;
  dueDay: number;
  mode: PlanMode;
  acceptedMonthly: number;
  fundFromCategory: boolean;
  payoffBy?: string;
  sourceAccountId?: string;
  linkedScheduleId?: string;
  firstScheduleDate?: string;
  monthlyEscrow?: number;
  [key: string]: unknown;
};
export type Unavailable =
  | "noLoan" | "noPlan" | "needsRepair" | "newerVersion" | "invalidDate" | "notAmortizing" | "infeasible" | "paidOff" | "incomplete";
export type Estimate = {
  regularMonthly: number;
  firstDueDate: string;
  firstRemaining: number;
  payoffDate: string;
  paymentsLeft: number;
  lastAmount: number;
  remainingInterest: number;
  remainingFees: number;
  solvedMonthly?: number;
};
export type Installment = {
  index: number;
  dueDate: string;
  required: number;
  waived: number;
  plannedExtra: number;
  creditedRequired: number;
  creditedExtra: number;
  chargePosted: number;
  chargeEstimated: number;
  occurrence?: { scheduleId: string; scheduledDate: string; amount: number; covered: number; remaining: number; posted: boolean; skipped: boolean };
  status: "open" | "partial" | "covered" | "skipped" | "review";
  overdue: boolean;
  /** What of the minimum is still due (loan_timeline.rs): `required` less what's credited to it, never below zero. */
  requiredRemaining: number;
};
export type Review =
  | { kind: "nextInstallment"; transactionId: string; dueDate: string }
  | { kind: "lateScheduledExtra"; transactionId: string; dueDate: string }
  | { kind: "openOccurrence"; dueDate: string; scheduleId: string; scheduledDate: string }
  | { kind: "unknownCharge"; transactionId: string };
export type Repair =
  | { kind: "missingCharge"; dueDate: string; estimate: number }
  | { kind: "chargeOverlap"; dueDate: string; component: string; transactionIds: string[] }
  | { kind: "unneededCharge"; dueDate: string; transactionId: string }
  | { kind: "competingCoverage"; scheduleId: string; scheduledDate: string; transactionIds: string[] };
export type Payoff = { payoffDate: string; paymentsLeft: number; regularMonthly: number; remainingInterest: number };
export type LoanRead = {
  loanAccountId: string;
  asOfDate: string;
  basis: "plan" | "terms" | "preview";
  state: "ready" | "repair" | "unsupported";
  /** The register's balance: what the saved rows leave owed. */
  balance: number;
  /** What every screen calls "Owed": `balance` plus `estimatedCharges` (A6-F8). */
  owed: number;
  /** Of `owed`: interest and fees of paid installments with no saved charge yet (what Needs a look asks about). */
  estimatedCharges: number;
  estimate?: Estimate;
  unavailable?: Unavailable;
  firstOpen?: Installment;
  suggestedPayment?: number;
  /** Brief 07: what the category has set aside for the loan; null until 07 reads it. */
  funded: number | null;
  remaining: number | null;
  /** With both: what the category is asked to hold for the loan, `funded + remaining` (the "of" in "200.00 of 450.00"). */
  fundingTotal: number | null;
  current?: Payoff;
  projected?: Payoff;
  reviews: Review[];
  /** Left out when there's nothing to repair (`loan_reads.rs` skips an empty list). */
  repairs?: Repair[];
  ids: { loanAccountId: string; categoryId?: string; linkedScheduleId?: string; sourceAccountId?: string };
  /** With saved terms: the annual rate in effect on the as-of day, in thousandths of a percent (5250 is 5.25%). */
  rate?: number;
  /** "Use this payment as target" is offered for the loan's category (`setTarget` with `loanPayment`). */
  offersPaymentTarget: boolean;
  payment?: {
    transactionId: string;
    date: string;
    amount: number;
    applied: { installments: Record<string, [number, number]>; principal: number };
    /** The interest and fees that come with it, saved with it: `owed` is the quote's, less `amount`, plus these. */
    charges: number;
    reviews: Review[];
  };
  incomplete: boolean;
  previewKey: string;
  /** loanSummary's: the account a payment form starts on, ranked as a card payment's; left out
   * when no open budget cash account can pay. */
  defaultSource?: string;
};
/**
 * `loanSchedule` (loan_views.rs): the quote, the saved plan's payments (`current`) and the
 * scenario's (`projected`), and with both what the scenario saves on the plan, in interest and in
 * monthly payments (below zero when it costs more or takes longer).
 */
export type ScheduleRead = { quote: LoanRead; current?: LoanProjection; projected?: LoanProjection; interestSaved?: number; monthsSaved?: number };
export type Member = { accountId: string; name: string };
export type FundingChange = {
  categoryId: string;
  categoryName: string;
  before: string[];
  after: string[];
  members: Member[];
  replacesTarget?: number;
  replacesGoal?: string;
};
export type PlanSetup = {
  accountId: string;
  asOfDate: string;
  state: LoanRead["state"] | null;
  monthlyPayment?: number;
  monthlyFees?: number;
  plan?: PayoffPlan;
  suggestion?: { firstDueDate: string; dueDay: number; basis: "plan" | "schedule" | "lastPayment" | "nextMonth"; approximate: boolean };
  category?: { id: string; name: string; target: number; goalType?: string; members: Member[] };
  funding: FundingChange[];
  schedules: { id: string; nextDate?: string; anchorDate: string; amount: number; accountId: string; paused: boolean; linked: boolean; linkedElsewhere: boolean }[];
  sources: Member[];
};
export type Strategy = "highestRate" | "smallestBalance";
export type Comparison = {
  asOfDate: string;
  start: string;
  strategy: Strategy;
  limit: number;
  required: number;
  extra: number;
  order: string[];
  debts: { accountId: string; name: string; owed: number; rate: number; minimum: number; rank: number; payoffDate?: string; payments: number; interest: number; fees: number }[];
  excluded: { accountId: string; name: string; owed: number; reason: "noTerms" | "needsRepair" | "newerVersion" | "paidOff" }[];
  total?: { payoffDate?: string; months: number; interest: number; fees: number };
  minimumsOnly?: { payoffDate?: string; months: number; interest: number; fees: number };
  /** With both: the interest the strategy saves on paying only the minimums. */
  interestSaved?: number;
  leftover: number;
  unavailable?: "short" | "never" | "tooLong" | "noDebts";
};
export type Scenario = { acceptedMonthly?: number; payoffBy?: string; lump?: number; firstDueDate?: string };

/** A loan's saved terms with its plan, as the engine keeps them. */
export const loanEntry = (b: Pick<Budget, "loans">, accountId: string) =>
  b.loans?.find((l) => l.accountId === accountId) as (LoanTerms & { payoffPlan?: PayoffPlan }) | undefined;
/** The saved plan, when the loan has one. */
export const planOf = (b: Pick<Budget, "loans">, accountId: string) => loanEntry(b, accountId)?.payoffPlan;

/**
 * The loan's quote for today, from the draft: the same for every screen that shows it. `scenario`
 * tries changes without saving them; `plan` previews a plan being set up. Kept per loan and
 * question (ui/page.tsx), and read again whenever the budget changes. `typed`, what's typed for
 * the scenario or plan, makes a changed one wait for typing to pause; `shown` is the last one read
 * meanwhile, so its figures change where they stand rather than come and go at every key.
 */
export function useLoanSchedule(budget: Budget, accountId: string, on: boolean, ask: { scenario?: Scenario; plan?: PayoffPlan | null } = {}, typed?: string) {
  const asOfDate = today();
  const key = JSON.stringify(ask);
  const page = usePageData<ScheduleRead>(
    "loanSchedule",
    [accountId, key],
    on ? (signal) => api.engineRead<ScheduleRead>(budget, "loanSchedule", { accountId, asOfDate, ...ask }, signal) : null,
    [budget, asOfDate],
    { typed },
  );
  const shown = useMeanwhile(page, `${accountId}:${on}`);
  return { read: page.current && !page.error ? page.data : undefined, shown: on && !page.error ? shown : undefined, error: on ? (page.error ?? "") : "", stale: page.data };
}

/**
 * The loan's quote alone (loanSummary), for the header and the category's loan card. `stale` is
 * the last one read, shown while it's read again after an edit: what's owed is always the engine's.
 */
export function useLoanQuote(budget: Budget, accountId: string, on: boolean) {
  const asOfDate = today();
  const page = usePageData<LoanRead>(
    "loanQuote",
    accountId,
    on ? (signal) => api.engineRead<LoanRead>(budget, "loanSummary", { accountId, asOfDate }, signal) : null,
    [budget, asOfDate],
  );
  return { quote: page.current && !page.error ? page.data : undefined, error: on ? (page.error ?? "") : "", stale: page.data };
}

/** "Paid off" only for a confirmed payoff today; else the estimate's month, "—" when there's none. */
export function payoffText(q: LoanRead | undefined) {
  if (!q) return "";
  if (q.unavailable === "paidOff") return tc("status", "Paid off");
  return q.estimate ? monthName(q.estimate.payoffDate.slice(0, 7), "short") : "—";
}

/** Brief 07's funding reservations (funding.rs), for one loan: its installments and linked transfers. */
export type Reservation = {
  key: { kind: "loan"; loanAccountId: string; dueDate: string } | { kind: "schedule"; scheduleId: string; dueDate: string };
  source: string;
  categoryId?: string;
  dueDate: string;
  remaining: number;
  reserved: number;
  status: "funded" | "short" | "unknown";
  shortfall?: number;
  overdue: boolean;
};
/** Installments (or their transfer's occurrences) due before today and still open, funded as one
 * (funding.rs `ArrearsReservation`): `total` is what's left of them. */
export type ArrearsReservation = {
  loanAccountId?: string;
  scheduleId?: string;
  earliest: string;
  total: number;
  reserved: number;
  status: Reservation["status"];
  shortfall?: number;
};
type Reservations = { items: Reservation[]; arrears: ArrearsReservation[] };
export function useLoanReservations(budget: Budget, accountId: string, plan: PayoffPlan | undefined) {
  const asOfDate = today();
  const [y, m] = asOfDate.split("-").map(Number);
  const through = new Date(Date.UTC(y, m + 2, 0)).toISOString().slice(0, 10);
  const on = !!plan?.fundFromCategory;
  const page = usePageData<Reservations>(
    "fundingReservations",
    [accountId, through],
    on ? (signal) => api.engineRead<Reservations>(budget, "fundingReservations", { asOfDate, through }, signal) : null,
    [budget, asOfDate],
  );
  const linked = (scheduleId: string | undefined) => !!plan?.linkedScheduleId && scheduleId === plan.linkedScheduleId;
  const mine = (r: Reservation) => (r.key.kind === "loan" ? r.key.loanAccountId === accountId : linked(r.key.scheduleId));
  if (!on || !page.current || page.error) return { items: [], late: null };
  // What's late, the loan's part and its transfer's together, as one line from the earliest (A6-F44).
  const arrears = (page.data?.arrears ?? []).filter((a) => a.loanAccountId === accountId || linked(a.scheduleId));
  const late: ArrearsReservation | null = arrears.length
    ? {
        earliest: arrears.map((a) => a.earliest).sort()[0],
        total: arrears.reduce((n, a) => n + Math.abs(a.total), 0),
        reserved: arrears.reduce((n, a) => n + a.reserved, 0),
        status: arrears.some((a) => a.status === "short") ? "short" : arrears.some((a) => a.status === "unknown") ? "unknown" : "funded",
        shortfall: arrears.reduce((n, a) => n + (a.shortfall ?? 0), 0),
      }
    : null;
  return { items: (page.data?.items ?? []).filter(mine), late };
}
/** The late installments' line, in the set-aside list's words. */
export function arrearsText(a: ArrearsReservation) {
  const since = formatDate(a.earliest);
  const amount = money(a.total);
  if (a.status === "funded") return t("Late since {date}: {amount} set aside", { date: since, amount });
  if (a.status === "short")
    // The engine says what each short line lacks (funding.rs `verdict`); the lines' sum is this one's.
    return t("Late since {date}: {short} short of {amount}", { date: since, short: money(a.shortfall ?? 0), amount });
  return t("Late since {date}: {amount}, not known yet", { date: since, amount });
}
export function reservationText(r: Reservation) {
  const due = formatDate(r.dueDate);
  if (r.status === "funded") return t("{date}: {amount} set aside", { date: due, amount: money(r.remaining) });
  if (r.status === "short") return t("{date}: {short} short of {amount}", { date: due, short: money(r.shortfall ?? 0), amount: money(r.remaining) });
  return t("{date}: {amount}, not known yet", { date: due, amount: money(r.remaining) });
}

/** Why a loan has no estimate, as a sentence. */
const UNAVAILABLE: Record<Unavailable, string> = {
  noLoan: msg("Add the loan's details to see when it's paid off."),
  noPlan: msg("This loan has no payoff plan."),
  needsRepair: msg("This loan's details need repair before anything is worked out from them."),
  newerVersion: msg("This loan was set up in a newer version of UrBudget. Update the app to see its plan."),
  invalidDate: msg("Check the loan's dates: one of them isn't valid."),
  notAmortizing: msg("This payment doesn't cover the interest, so the loan is never paid off."),
  infeasible: msg("No payment pays it off by that date."),
  paidOff: msg("Paid off."),
  incomplete: msg("Some of this loan's history couldn't be read, so these figures may be off."),
};
export const unavailableText = (code: Unavailable) => t(UNAVAILABLE[code]);

/**
 * Why "Owed" is more than the register's balance (A6-F8): the estimated interest and fees of
 * paid installments that have no saved charge yet. Empty when there are none.
 */
export function owedIncludesText(q: LoanRead | undefined) {
  return q && q.estimatedCharges > 0 ? t("Includes {amount} of estimated interest and fees.", { amount: money(q.estimatedCharges) }) : "";
}

/** A charge or match that needs a look, in words. */
export function repairText(r: Repair) {
  switch (r.kind) {
    case "missingCharge":
      return t("The {date} payment came without its interest and fees: about {amount}.", { date: formatDate(r.dueDate), amount: money(r.estimate) });
    case "chargeOverlap":
      return t("The {date} installment has its charges recorded more than once.", { date: formatDate(r.dueDate) });
    case "unneededCharge":
      return t("An estimated charge for {date} isn't needed any more.", { date: formatDate(r.dueDate) });
    case "competingCoverage":
      return t("More than one payment covers the transfer due {date}.", { date: formatDate(r.scheduledDate) });
  }
}
export function reviewText(r: Review) {
  switch (r.kind) {
    case "nextInstallment":
      return t("A payment may be for the next installment, due {date}. It counts as extra principal until you choose.", { date: formatDate(r.dueDate) });
    case "openOccurrence":
      return t("The transfer due {date} hasn't been recorded yet.", { date: formatDate(r.scheduledDate) });
    case "unknownCharge":
      return t("A charge on this loan doesn't say which month it's for.");
    case "lateScheduledExtra":
      return t("A scheduled transfer for the installment due {date} came after it, with more than it needed.", { date: formatDate(r.dueDate) });
  }
}
/** The next installment's state, as a sentence: upcoming, part paid, paid, late or waived. */
export function installmentText(i: Installment) {
  const due = formatDate(i.dueDate);
  // The minimum (less any waiver) still due (loan_timeline.rs).
  const left = i.requiredRemaining;
  if (i.status === "covered") return t("The installment due {date} is paid.", { date: due });
  if (i.status === "skipped") return t("The installment due {date} is waived.", { date: due });
  if (i.overdue) return t("Late: {amount} was due {date}.", { amount: money(left), date: due });
  if (i.creditedRequired > 0) return t("{amount} still to pay by {date}.", { amount: money(left), date: due });
  return t("Next: {amount} due {date}.", { amount: money(left), date: due });
}

/** The first due date's month, as the plan's effective month. */
export const effectiveMonth = (firstDueDate: string) => firstDueDate.slice(0, 7);
/** The plan to save from the form's choices. */
export function draftPlan(
  base: PayoffPlan | undefined,
  choice: { firstDueDate: string; dueDay?: number; mode: PlanMode; acceptedMonthly: number; payoffBy?: string; fundFromCategory: boolean; sourceAccountId?: string; linkedScheduleId?: string; firstScheduleDate?: string },
): PayoffPlan {
  const day = Number(choice.firstDueDate.slice(8, 10));
  const plan: PayoffPlan = {
    ...(base ?? {}),
    version: 1,
    effectiveMonth: base && base.effectiveMonth <= choice.firstDueDate.slice(0, 7) ? base.effectiveMonth : effectiveMonth(choice.firstDueDate),
    firstDueDate: choice.firstDueDate,
    dueDay: choice.dueDay && choice.dueDay >= day ? choice.dueDay : day,
    mode: choice.mode,
    acceptedMonthly: choice.acceptedMonthly,
    fundFromCategory: choice.fundFromCategory,
  };
  for (const key of ["payoffBy", "sourceAccountId", "linkedScheduleId", "firstScheduleDate"] as const) {
    const value = choice[key];
    if (value) plan[key] = value;
    else delete plan[key];
  }
  if (choice.mode !== "deadline") delete plan.payoffBy;
  return plan;
}

/** The planned loan a saved transaction pays, whole or as a split's transfer line: the payments
 * whose lines the review sheet (LoanReshape.tsx) can change. */
export function plannedLoanPaid(b: Pick<Budget, "loans">, tx: Transaction): string | undefined {
  const planned = (id?: string | null) => (id && planOf(b, id) ? id : undefined);
  if (tx.transferAccountId) return tx.amount < 0 && tx.splits.length <= 1 ? planned(tx.transferAccountId) : undefined;
  const legs = tx.splits.filter((s) => s.transferAccountId);
  return legs.length === 1 ? planned(legs[0].transferAccountId) : undefined;
}

/**
 * Whether a row is a planned loan's generated estimate (loan_charges.rs contract IDs on a loan with
 * a plan). The engine still decides what removing it takes (loanRepairChoices' `estimate`).
 */
export const isLoanEstimate = (b: Pick<Budget, "loans">, tx: Transaction) => tx.id.startsWith("loan-charge:") && !!planOf(b, tx.accountId);

/** A new waiver's ID: made before its preview and kept on retry. */
export const adjustmentId = () => `adj-${crypto.randomUUID()}`;

/** One typed write an answer makes (loan_views.rs `Write`); `needsId` takes a fresh `adj-` ID. */
export type LoanWrite = { method: string; params: Record<string, unknown>; needsId?: string };
/** A charge's part (loan_records.rs `ChargeComponent`): what a missing charge, an overlap and an estimate name. */
export type ChargeComponent = "interest" | "fees" | "escrow" | "unclassified";
/** What a waiver can cover (loan_records.rs `AdjustmentComponent`): a charge's part or the whole installment. */
export type ChargePart = ChargeComponent | "installment";
/** `loanRepairChoices`: what each repair and review can be answered with, as typed writes. */
export type RepairChoices = {
  loanAccountId: string;
  asOfDate: string;
  waivers: { id: string; dueDate: string; component: ChargePart; amount: number; restore: LoanWrite }[];
  missing: { dueDate: string; components: { component: ChargeComponent; amount: number; waive: LoanWrite[] }[]; waiveAll?: LoanWrite[] }[];
  overlaps: {
    dueDate: string;
    component: ChargeComponent;
    charges: { transactionId: string; date: string; amount: number; source: "generated" | "statement" | "sibling"; remove?: LoanWrite; reassign: boolean }[];
  }[];
  coverage: { scheduleId: string; scheduledDate: string; amount: number; payments: { transactionId: string; date: string; amount: number; keep: LoanWrite }[] }[];
  lateExtras: { transactionId: string; dueDate: string; extra: number; principal: LoanWrite; nextDueDate?: string; next?: LoanWrite }[];
  estimate?: { transactionId: string; dueDate: string; component: ChargeComponent; amount: number; required: boolean; remove: LoanWrite };
};

/** The answers to a planned loan's repairs and reviews, and its waivers (loanRepairChoices). */
export function useRepairChoices(budget: Budget, accountId: string, on: boolean, transactionId?: string) {
  const asOfDate = today();
  const page = usePageData<RepairChoices>(
    "loanRepairChoices",
    [accountId, transactionId ?? ""],
    on ? (signal) => api.engineRead<RepairChoices>(budget, "loanRepairChoices", { loanAccountId: accountId, asOfDate, ...(transactionId ? { transactionId } : {}) }, signal) : null,
    [budget, asOfDate],
  );
  return { choices: page.current && !page.error ? page.data : undefined, error: on ? (page.error ?? "") : "" };
}

/** The writes with the fresh `adj-` IDs they ask for, made once for this attempt. */
export const withIds = (writes: LoanWrite[]) =>
  writes.map((w) => (w.needsId ? { method: w.method, params: { ...w.params, [w.needsId]: adjustmentId() } } : { method: w.method, params: w.params }));

/*
 * The answers' words, one whole sentence for each charge part (Requests 35, 36): a part's name
 * placed into a sentence can't agree with it in languages with case and gender. The same
 * sentences are on the phones (LoanPayoffViews.swift, LoanPayoff.kt).
 */

/** A saved waiver, by its part and installment. */
export function waivedText(part: ChargePart, values: { amount: string; date: string }) {
  switch (part) {
    case "interest":
      return t("Waived: {amount} of interest for the installment due {date}.", values);
    case "fees":
      return t("Waived: {amount} of fees for the installment due {date}.", values);
    case "escrow":
      return t("Waived: {amount} of escrow for the installment due {date}.", values);
    case "unclassified":
      return t("Waived: {amount} of other charges for the installment due {date}.", values);
    case "installment":
      return t("Waived: {amount} of the installment due {date}.", values);
  }
}

/** After a waiver is restored. */
export function restoredText(part: ChargePart, values: { date: string }) {
  switch (part) {
    case "interest":
      return t("Restored the interest for {date}.", values);
    case "fees":
      return t("Restored the fees for {date}.", values);
    case "escrow":
      return t("Restored the escrow for {date}.", values);
    case "unclassified":
      return t("Restored the other charges for {date}.", values);
    case "installment":
      return t("Restored the installment due {date}.", values);
  }
}

/** The button that waives one part of a missing charge. */
export function waivePartText(part: ChargeComponent, values: { amount: string }) {
  switch (part) {
    case "interest":
      return t("Waive the interest ({amount})", values);
    case "fees":
      return t("Waive the fees ({amount})", values);
    case "escrow":
      return t("Waive the escrow ({amount})", values);
    case "unclassified":
      return t("Waive the other charges ({amount})", values);
  }
}

/** After one part of a missing charge is waived. */
export function waivedPartText(part: ChargeComponent, values: { date: string }) {
  switch (part) {
    case "interest":
      return t("Waived the interest for {date}.", values);
    case "fees":
      return t("Waived the fees for {date}.", values);
    case "escrow":
      return t("Waived the escrow for {date}.", values);
    case "unclassified":
      return t("Waived the other charges for {date}.", values);
  }
}

/** One of the charges recorded twice for an installment: the estimate, or the lender's. */
export function overlapText(part: ChargeComponent, generated: boolean, values: { amount: string; date: string }) {
  switch (part) {
    case "interest":
      return generated ? t("Estimated interest of {amount} on {date}", values) : t("Lender's interest of {amount} on {date}", values);
    case "fees":
      return generated ? t("Estimated fees of {amount} on {date}", values) : t("Lender's fees of {amount} on {date}", values);
    case "escrow":
      return generated ? t("Estimated escrow of {amount} on {date}", values) : t("Lender's escrow of {amount} on {date}", values);
    case "unclassified":
      return generated ? t("Estimated other charges of {amount} on {date}", values) : t("Lender's other charges of {amount} on {date}", values);
  }
}

/** The estimate being removed, by its part and installment. */
export function estimateText(part: ChargeComponent, values: { amount: string; date: string }) {
  switch (part) {
    case "interest":
      return t("The estimated interest of {amount} for the installment due {date}.", values);
    case "fees":
      return t("The estimated fees of {amount} for the installment due {date}.", values);
    case "escrow":
      return t("The estimated escrow of {amount} for the installment due {date}.", values);
    case "unclassified":
      return t("The estimated other charges of {amount} for the installment due {date}.", values);
  }
}

/** Why removing a paid installment's estimate waives its part. */
export function estimateWaivesText(part: ChargeComponent) {
  switch (part) {
    case "interest":
      return t("That installment is paid, so removing its estimate waives the interest: the loan won't count it. Undo brings it back.");
    case "fees":
      return t("That installment is paid, so removing its estimate waives the fees: the loan won't count them. Undo brings them back.");
    case "escrow":
      return t("That installment is paid, so removing its estimate waives the escrow: the loan won't count it. Undo brings it back.");
    case "unclassified":
      return t("That installment is paid, so removing its estimate waives the other charges: the loan won't count them. Undo brings them back.");
  }
}

/** After an estimate is removed and its part waived. */
export function removedWaivedText(part: ChargeComponent, values: { date: string }) {
  switch (part) {
    case "interest":
      return t("Removed the estimate and waived the interest for {date}.", values);
    case "fees":
      return t("Removed the estimate and waived the fees for {date}.", values);
    case "escrow":
      return t("Removed the estimate and waived the escrow for {date}.", values);
    case "unclassified":
      return t("Removed the estimate and waived the other charges for {date}.", values);
  }
}
