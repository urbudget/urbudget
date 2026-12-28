import { filingKey, persistDraft, readDraft } from "./bankDrafts";
import { FilingField, SuggestCategories, filingOf, reviewedFiling, useSuggestsCategories, type FilingPick } from "./BankCategories";
import { useMemo, useRef, useState, type ReactNode } from "react";
import { History, Landmark, MessageSquareText, Undo2 } from "lucide-react";
import { api, type BankRow, type MatchReason, type RefundOf, type StatementCharge } from "./bridge";
import { subcategoryIndex, subcategoryPath } from "./categories";
import { formatDate, money } from "./format";
import { today, type Budget } from "./types";
import type { NeedsCategory } from "./needsCategory";
import { BusyLabel, Combobox, useVirtualRows, type Option } from "./ui";
import { list, t, tn } from "./i18n";
import "./import.css";

/** Each review row is this tall, so a long bank file only renders the rows in view. */
const REVIEW_ROW = 41;
/** With a category and why it's that one under it. */
const FILED_ROW = 58;
/**
 * A statement's text, as the engine reads the file's bytes (`decode_statement`): the encoding its
 * byte-order mark says, UTF-16 without one, UTF-8, else the encoding its bytes fit (Windows-1250
 * or -1252 in Europe, Shift_JIS, GBK, Windows-1251…); a workbook's sheet as CSV (the one named,
 * else the one most like a statement, with the names of the others); a ZIP of statements. A PDF
 * it turns away.
 */
export async function statementFile(file: Blob, sheet: string | null = null): Promise<{ text: string; sheets: string[]; sheet?: string }> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  let binary = "";
  for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  const read = await api.decodeStatement(btoa(binary), sheet);
  return { text: read.text, sheets: read.sheets ?? [], sheet: read.sheet };
}

/**
 * A row's choice lists at most this many possible matches, the nearest in date: an account with
 * thousands of the same charge would otherwise give every row thousands of options to draw.
 */
const LISTED = 50;
/** A CSV to start from: the headers the importer reads and a few example rows. */
export function bankTemplate(dateOrder = "ymd", month = today().slice(0, 7)) {
  const [y, m] = month.split("-");
  const date = (d: string) => (dateOrder === "dmy" ? `${d}/${m}/${y}` : dateOrder === "mdy" ? `${m}/${d}/${y}` : `${y}-${m}-${d}`);
  return [
    "Date,Payee,Memo,Outflow,Inflow",
    `${date("01")},Employer,Salary,,5000.00`,
    `${date("03")},Grocery store,Weekly shop,85.40,`,
    `${date("05")},Electric company,Monthly bill,120.00,`,
    "",
  ].join("\r\n");
}

/** What the assistant is asked when someone wants help with a file: ready to send, not sent. */
export function importHelpText(account: string, problem = "") {
  return [
    t("Help me import this file into {account}.", { account }),
    problem && t("The import preview said: {problem}", { problem }),
    t("Find the transactions, ask me about anything unclear, and prepare them for the import review."),
  ]
    .filter(Boolean)
    .join(" ");
}

/** What the assistant is asked about the lines of an import that need attention: ready to send, not sent. */
export const fixImportText = () =>
  t("Fix the lines of this import that need attention. Use only what the file itself supports, and ask me about anything that isn't clear.");

/** New transactions an import left without a category, and the accounts they went into. */
export type Uncategorized = { ids: string[]; accounts: string[] };
/** The assistant reads at most this many attached transactions at a time. */
export const ATTACH_LIMIT = 200;

/**
 * The transactions in `after` that weren't in `before` and need a category, as the sidebar counts
 * them: the engine's one Needs-a-category set through today (needsCategory.ts), and the budget
 * accounts whose money they spend. Payee rules may have categorized the rest. The import is saved
 * either way: when the set can't be read, there's nothing to offer.
 */
export async function uncategorizedImports(before: Budget, after: Budget): Promise<Uncategorized> {
  const known = new Set(before.transactions.map((t) => t.id));
  let read: NeedsCategory | null = null;
  try {
    read = await api.needsCategory(after, today());
  } catch {
    // Nothing to offer.
  }
  const fresh = (read?.transactions ?? []).filter((e) => !known.has(e.transactionId));
  const names = new Map(after.accounts.map((a) => [a.id, a.name]));
  const accounts = [...new Set(fresh.flatMap((e) => e.budgetAccountIds))].map((id) => names.get(id) ?? id);
  return { ids: fresh.map((e) => e.transactionId), accounts };
}
const join = (names: string[]) =>
  names.length < 2 ? names.join("") : t("{items} and {last}", { items: list(names.slice(0, -1)), last: names[names.length - 1] });
/** What the assistant is asked about them, ready to send with them attached; never sent by itself. */
export function categorizeText({ ids, accounts }: Uncategorized) {
  const where = join(accounts);
  if (ids.length > ATTACH_LIMIT)
    return tn(
      ids.length,
      "Categorize these {limit} of the {count} new transactions in {where}.",
      "Categorize these {limit} of the {count} new transactions in {where}.",
      { limit: ATTACH_LIMIT, where },
    );
  return ids.length === 1
    ? t("Categorize the new transaction in {where}.", { where })
    : tn(ids.length, "Categorize the {count} new transactions in {where}.", "Categorize the {count} new transactions in {where}.", {
        where,
      });
}

export type ImportChoice = { row: BankRow; action: string; matchId: string | null };
/**
 * What's chosen in a review so far: each row's choice, what the review said of the row when it
 * was chosen (a choice holds only while that's unchanged), and the ID each row added separately
 * imports with.
 */
export type ReviewChoices = { categories?: Record<string, FilingPick>; picked: Record<string, string>; evidence?: Record<string, string>; separate?: Record<string, string> };

/**
 * The engine's suggestion for a row (B03): skip what's imported, add what nothing could be, match
 * only what it has evidence for, and leave the rest to the user. A row without one (an older
 * engine's) is never matched on its amount alone.
 */
export const defaultChoice = (r: BankRow) => {
  if (r.suggestedAction) {
    if (r.suggestedAction !== "match") return r.suggestedAction;
    return r.suggestedMatchId && r.candidates.includes(r.suggestedMatchId) ? `match:${r.suggestedMatchId}` : "review";
  }
  if (r.duplicate) return "skip";
  return r.possibleDuplicate || r.candidates.length ? "review" : "new";
};
/** What the review said of a row: a choice made against it holds only while it's the same. */
const evidenceOf = (r: BankRow) => [r.suggestedAction ?? "", r.suggestedMatchId ?? "", r.matchReason ?? "", r.candidates.length].join("|");

/** Why a row waits for a choice, in the choice's own words (`bank_import::reason`). */
const waitingLabel: Partial<Record<MatchReason, () => string>> = {
  noMerchantEvidence: () => t("Same amount, another payee — choose"),
  dateGap: () => t("Same amount, days apart — choose"),
  ambiguous: () => t("Several could match — choose"),
  sharedCandidate: () => t("Another row may be the same — choose"),
  previouslyMatched: () => t("Matched to another bank row — choose"),
  nearAmount: () => t("Amounts differ a little — choose"),
  structural: () => t("Matching makes it a transfer — choose"),
};
/** Why a match is suggested. */
const suggestedBecause: Partial<Record<MatchReason, () => string>> = {
  sameMerchant: () => t("Suggested: same payee"),
  payeeRule: () => t("Suggested: your payee rule"),
  scheduled: () => t("Suggested: scheduled transaction"),
  sameTransfer: () => t("Suggested: same transfer"),
};

/** What a row of money in may be: a refund of a purchase, with its category when it gives one. */
export function refundText(refund: RefundOf, budget: Budget) {
  if (refund.purchases > 1 && !refund.categoryId)
    return tn(refund.purchases, "Possible refund · {count} purchase from {payee} matches", "Possible refund · {count} purchases from {payee} match", {
      payee: refund.payee,
    });
  const category = refund.categoryId && budget.categories.find((c) => c.id === refund.categoryId)?.name;
  const child = refund.subcategoryId ? subcategoryIndex(budget).get(refund.subcategoryId) : undefined;
  const of = t("Refund of {payee} · {amount} on {date}", { payee: refund.payee, amount: money(-refund.amount), date: formatDate(refund.date) });
  // A subcategory as the app writes it elsewhere: the translated path, each name in its own direction.
  const where = category && child && child.categoryId === refund.categoryId ? subcategoryPath(category, child.name) : category;
  return `${of}${where ? ` · ${where}` : ""}`;
}

/** Adding a row as a schedule's occurrence not entered yet ("Add as the scheduled Rent due 5 Jan 2027"). */
export function scheduleLinkLabel(link: NonNullable<BankRow["scheduleLink"]>) {
  const date = formatDate(link.scheduledDate);
  return link.payee
    ? t("Add as the scheduled {payee} due {date}", { payee: link.payee, date })
    : t("Add as the scheduled transaction due {date}", { date });
}

/** What a lender's row on a planned loan's account becomes, imported as new: its installment's statement. */
export function statementChargeText(charge: StatementCharge) {
  const of = t("The lender's charge for the installment due {date}", { date: formatDate(charge.dueDate) });
  return charge.replaces.length ? `${of} · ${t("replaces the estimate of {amount}", { amount: money(charge.estimated) })}` : of;
}

/**
 * The review of transactions bound for one account, from a bank file or from bank sync: what
 * each row does (add it, match an existing transaction, or skip it), then one import.
 */
export function ImportReview({
  budget,
  available,
  rows,
  busy,
  icon,
  title,
  action,
  cancelLabel = t("Cancel"),
  onCancel,
  onImport,
  choices: given,
  draftKey,
  onChoices,
  others,
  plainLabel,
}: {
  budget: Budget;
  /** This month's available amounts, shown beside categories when choosing one. */
  available?: Map<string, number>;
  rows: BankRow[];
  busy: boolean;
  icon: ReactNode;
  /** Where the rows come from and where they go, unless the page says so already. */
  title?: ReactNode;
  /** A link beside the summary, such as one to choose another file. */
  action?: ReactNode;
  cancelLabel?: string;
  onCancel: () => void;
  /** Every row's choice, and how many rows are added or matched. */
  onImport: (choices: ImportChoice[], count: number) => void;
  /** The choices, kept by whoever shows the review when they must outlast it (a page that leaves it and comes back). */
  choices?: ReviewChoices;
  draftKey?: string;
  onChoices?: (next: ReviewChoices) => void;
  /**
   * Accounts a row can be added as a transfer with, the likeliest first: for rows that say
   * money moved without saying where from (a broker's deposits), when nothing in the budget
   * is their other side yet. One with `since` is offered only for rows on or after that day:
   * before its history starts, its opening balance already counts the money.
   */
  others?: { id: string; name: string; since?: string }[];
  /** What adding a row with no other account is called, when not "Add as a new transaction". */
  plainLabel?: string;
}) {
  // Rows checked again (bank sync does when the budget changes) keep the choices made so far.
  const [restored] = useState(() => readDraft(draftKey, rows, evidenceOf));
  const [own, setOwn] = useState<ReviewChoices>(restored ?? { picked: {} });
  const kept = given ?? own;
  const keep = (next: ReviewChoices) => {
    (onChoices ?? setOwn)(next);
    if (draftKey) persistDraft(draftKey, rows, next);
  };
  const choices = kept.picked;
  // A choice made by the user, with what the review said of each row it's for.
  const setChoices = (picked: Record<string, string>) => {
    const evidence = { ...kept.evidence };
    for (const r of rows) if (picked[r.id] !== undefined && picked[r.id] !== choices[r.id]) evidence[r.id] = evidenceOf(r);
    keep({ ...kept, picked, evidence });
  };
  // Whether the user's choice for a row was made when the review said something else of it (a
  // skip always holds): it's asked for again, never replaced by the suggestion.
  const outdated = (r: BankRow) => {
    const selected = choices[r.id];
    const seen = kept.evidence?.[r.id];
    return selected !== undefined && selected !== "skip" && seen !== undefined && seen !== evidenceOf(r);
  };
  // The accounts a row can be a transfer with: none for a row that names its other side.
  const offered = (r: BankRow) =>
    r.duplicate || r.transferAccountId ? [] : (others ?? []).filter((a) => a.since === undefined || a.since <= r.date);
  // Kept choices are checked against the rows as they are now, as any other.
  const choice = (r: BankRow) => {
    if (r.duplicate) return r.idless && choices[r.id] === "separate" ? "separate" : "skip";
    if (outdated(r)) return "review";
    const selected = choices[r.id];
    if (selected?.startsWith("match:") && !r.candidates.includes(selected.slice(6))) return "review";
    if (selected === "schedule" && !r.scheduleLink) return "review";
    // An account chosen for it that it can no longer be a transfer with.
    if (selected?.startsWith("transfer:") && !offered(r).some((a) => a.id === selected.slice(9))) return defaultChoice(r);
    return selected ?? defaultChoice(r);
  };
  const review = useRef<HTMLDivElement>(null);
  const suggests = useSuggestsCategories();
  const hasFiling = !plainLabel && rows.some((r) => r.filing);
  const filed = (r: BankRow) => filingOf({ ...r, suggestion: r.filing?.suggestion }, kept.categories?.[filingKey(r)], suggests);
  // A group edit fills gaps. It cannot replace a rule or another deliberate choice.
  const targets = new Map<string, BankRow[]>();
  if (hasFiling) {
    for (const r of rows) {
      if (!r.filing?.group || r.filing.group !== r.payee || !r.payee.trim() || r.categoryId || choice(r) !== "new" || kept.categories?.[filingKey(r)]) continue;
      const group = targets.get(r.payee);
      if (group) group.push(r);
      else targets.set(r.payee, [r]);
    }
  }
  const file = (of: BankRow[], pick: FilingPick) =>
    keep({ ...kept, categories: { ...kept.categories, ...Object.fromEntries(of.map((r) => [filingKey(r), pick])) } });
  const inView = useVirtualRows(review, rows.length, hasFiling ? FILED_ROW : REVIEW_ROW);
  const byId = useMemo(() => new Map(budget.transactions.map((t) => [t.id, t])), [budget.transactions]);
  const accountNames = useMemo(() => new Map(budget.accounts.map((a) => [a.id, a.name])), [budget.accounts]);
  // The nearest possible matches by date, worked out once for each list and day (rows share lists).
  const nearest = useMemo(() => new WeakMap<string[], Map<string, string[]>>(), [byId]);
  const listed = (r: BankRow) => {
    if (r.candidates.length <= LISTED) return r.candidates;
    let byDay = nearest.get(r.candidates);
    if (!byDay) nearest.set(r.candidates, (byDay = new Map()));
    let list = byDay.get(r.date);
    if (!list) {
      const legs = new Map(r.candidateDetails?.map((c) => [c.id, c.transactionId]));
      const day = Date.parse(r.date);
      const apart = (id: string) => {
        const t = byId.get(legs.get(id) ?? id);
        return t ? Math.abs(Date.parse(t.date) - day) : Infinity;
      };
      list = r.candidates
        .map((id) => [apart(id), id] as const)
        .sort((a, b) => a[0] - b[0])
        .slice(0, LISTED)
        .map(([, id]) => id);
      byDay.set(r.date, list);
    }
    const chosen = choice(r).startsWith("match:") ? choice(r).slice(6) : null;
    return chosen && !list.includes(chosen) ? [...list, chosen] : list;
  };
  // The suggested match first: the likeliest, as the engine judged this row.
  const ranked = (r: BankRow) => {
    const all = listed(r);
    const first = r.suggestedMatchId;
    return first && all.includes(first) ? [first, ...all.filter((id) => id !== first)] : all;
  };
  const transfer = (r: BankRow, c: string) => c !== "skip" && c !== "review" &&
    (!!r.transferAccountId || c.startsWith("transfer:") || c.startsWith("match:") && !!r.transferCandidates?.includes(c.slice(6)));
  const importing = rows.filter((r) => choice(r) !== "skip").length;
  const transfers = rows.filter((r) => transfer(r, choice(r))).length;
  // Every row still to decide, the same way.
  const decide = (to: string) =>
    setChoices({ ...choices, ...Object.fromEntries(rows.filter((r) => choice(r) === "review").map((r) => [r.id, to])) });
  // Rows still to decide whose transfer is only suggested.
  const suggested = rows.filter((r) => choice(r) === "review" && r.transferCandidates?.length);
  const undecided = rows.filter((r) => choice(r) === "review").length;
  // An import usually lands at once: the button says it's importing only if that takes a while
  // (BusyLabel), rather than its label (and the buttons beside it) changing for a moment.
  const duplicates = rows.filter((r) => r.duplicate).length;
  const renamed = rows.filter((r) => !r.duplicate && r.rename).length;
  const refunds = rows.filter((r) => !r.duplicate && r.refundOf).length;
  // A row added separately keeps its ID with the choices, so trying the import again (after a save
  // that failed once the budget had it) can't add it twice, even from a review shown again.
  const chosen = () => {
    const separate = { ...kept.separate };
    const out = rows.map((row) => {
      const c = choice(row);
      if (c === "separate") {
        const importId = (separate[row.id] ??= `bank:manual:${crypto.randomUUID()}`);
        return { row: { ...row, importId }, action: "new", matchId: null };
      }
      // The suggestion goes back only with a choice left to it, for the engine to work out again.
      const own = choices[row.id] !== undefined && row.suggestedAction ? { ...row, suggestedAction: "" as const } : row;
      if (c.startsWith("transfer:")) return { row: { ...own, transferAccountId: c.slice(9) }, action: "new", matchId: null };
      const selected = hasFiling && row.filing && c === "new" ? reviewedFiling(filed(row), kept.categories?.[filingKey(row)]) : undefined;
      return { row: selected ? { ...own, reviewedFiling: selected } : own, action: c.startsWith("match:") ? "match" : c, matchId: c.startsWith("match:") ? c.slice(6) : null };
    });
    if (Object.keys(separate).length !== Object.keys(kept.separate ?? {}).length) keep({ ...kept, separate });
    return out;
  };
  return (
    <>
      <div className="import-summary">
        {icon}
        <span>
          {title && <>{title} · </>}
          {tn(rows.length, "{count} row", "{count} rows")}
          {duplicates > 0 && ` · ${tn(duplicates, "{count} already imported", "{count} already imported")}`}
          {renamed > 0 && ` · ${tn(renamed, "{count} renamed by your payee rules", "{count} renamed by your payee rules")}`}
          {refunds > 0 && ` · ${tn(refunds, "{count} refund", "{count} refunds")}`}
          {transfers > 0 && ` · ${tn(transfers, "{count} transfer between your accounts", "{count} transfers between your accounts")}`}
        </span>
        {action}
        {hasFiling && <SuggestCategories compact />}
      </div>
      <p className="help import-note">
        {t("Matching keeps your category and memo and marks the transaction cleared. Imported transactions wait for your approval.")}
      </p>
      {rows.some((r) => r.transferCandidates?.length) && (
        <p className="help import-note">
          {t("A transfer joins a row to the uncategorized entry it mirrors in another account, so the money you moved isn't counted as spending or income. It's chosen for you when the bank's text names the other account or matches earlier transfers between them; otherwise it's suggested for you to check.")}
        </p>
      )}
      {rows.some((r) => r.possibleDuplicate || (r.idless && r.duplicate)) && <p className="help import-note">
        {t("This file has no bank transaction IDs. A row may already be imported; compare its memo and amount. Skip it if it is the same payment, or add it separately if it is a different payment.")}
      </p>}
      {restored && (
        <p className="help import-restored" role="status">
          <History size={13} aria-hidden /> {t("Your earlier choices are back.")}
        </p>
      )}
      <div className={`table-scroll import-review${hasFiling ? " with-filing" : ""}`} ref={review}>
        <table>
          <colgroup>
            <col className="import-date-col" />
            <col className="import-payee-col" />
            {hasFiling && <col className="import-category-col" />}
            <col className="import-amount-col" />
            <col className="import-action-col" />
          </colgroup>
          <thead>
            <tr>
              <th>{t("Date")}</th>
              <th>{t("Payee")}</th>
              {hasFiling && <th>{t("Category")}</th>}
              <th className="num">{t("Amount")}</th>
              <th>{t("What to do")}</th>
            </tr>
          </thead>
          <tbody>
            {inView.before > 0 && (
              <tr aria-hidden className="spacer-row" style={{ height: inView.before }}>
                <td colSpan={hasFiling ? 5 : 4} />
              </tr>
            )}
            {rows.slice(inView.start, inView.end).map((r, i) => {
              const index = inView.start + i;
              const destination = r.transferAccountId && (accountNames.get(r.transferAccountId) ?? r.transferAccountId);
              const transferLabel = destination && (r.amount < 0
                ? t("Transfer to {account}", { account: destination })
                : t("Transfer from {account}", { account: destination }));
              // What a row may be (a refund, a lender's charge): a line of its own under the payee,
              // and in the cell's tooltip, so a long note is cut at its end and can still be read.
              const refund = r.refundOf && !r.duplicate ? refundText(r.refundOf, budget) : undefined;
              const statement = r.statementCharge && !r.duplicate ? statementChargeText(r.statementCharge) : undefined;
              return (
                <tr key={`${r.id}:${index}`} className={r.duplicate ? "muted" : ""}>
                  <td>{formatDate(r.date)}</td>
                  <td title={[
                    r.rename ? t("{name}, from the bank's “{payee}”", { name: r.rename, payee: r.payee }) : transferLabel || r.payee,
                    transferLabel && r.payee,
                    r.memo,
                    refund,
                    statement,
                  ].filter(Boolean).join(" · ")}>
                    <span className="import-payee">
                      {transferLabel || r.rename || r.payee}
                      {(r.rename || transferLabel) && r.payee && <small className="bank-text">{r.payee}</small>}
                      {r.memo && <small className="bank-text" title={r.memo}>{r.memo}</small>}
                    </span>
                    {refund && (
                      <small className="import-row-note refund-note">
                        <Undo2 size={11} aria-hidden /> {refund}
                      </small>
                    )}
                    {statement && (
                      <small className="import-row-note">
                        <Landmark size={11} aria-hidden /> {statement}
                      </small>
                    )}
                  </td>
                  {hasFiling && (
                    <td>
                      {r.filing && choice(r) === "new" && (
                        <FilingField budget={budget} available={available} payee={r.rename || r.payee} filing={filed(r)} busy={busy}
                          more={targets.get(r.payee)?.length}
                          onPick={(pick) => file([r], pick)}
                          onUseForMore={() => file(targets.get(r.payee) ?? [], kept.categories![filingKey(r)])} />
                      )}
                    </td>
                  )}
                  <td className="num">{money(r.amount)}</td>
                  <td>
                    {r.duplicate && !r.idless ? (
                      t("Already imported · skipped")
                    ) : (
                      <Combobox
                        label={t("Import action {number}", { number: index + 1 })}
                        // A row waiting for a choice is marked, so "1 row needs a choice" can be
                        // found; its reason is the field's tooltip when the column cuts it (A6-F25).
                        className={choice(r) === "review" ? "needs-choice" : ""}
                        disabled={busy}
                        value={choice(r)}
                        onChange={(value) => setChoices({ ...choices, [r.id]: value })}
                        popoverClassName="import-match-popover"
                        options={[
                          ...(!r.duplicate ? [{ id: "review", label: r.possibleDuplicate
                            ? t("May already be imported — choose")
                            : r.transferCandidates?.length
                              ? t("Transfer suggested — check it and choose")
                              : (r.matchReason && waitingLabel[r.matchReason]?.()) || t("Choose a match or add it") }] : []),
                          r.duplicate
                            ? { id: "separate", label: t("Add as a separate transaction") }
                            : { id: "new", label: transferLabel ? t("Add as a transfer") : (plainLabel ?? t("Add as a new transaction")) },
                          // A schedule's occurrence not entered yet: the person says whether this is it.
                          ...(r.scheduleLink && !r.duplicate ? [{ id: "schedule", label: scheduleLinkLabel(r.scheduleLink) }] : []),
                          ...offered(r).map((a): Option => ({
                            id: `transfer:${a.id}`,
                            label: r.amount > 0
                              ? t("Add as a transfer from {account}", { account: a.name })
                              : t("Add as a transfer to {account}", { account: a.name }),
                          })),
                          { id: "skip", label: r.duplicate ? t("Already imported — skip") : t("Skip") },
                          ...(r.duplicate ? [] : ranked(r)).map((id): Option => {
                            const detail = r.candidateDetails?.find((c) => c.id === id);
                            const tx = byId.get(detail?.transactionId ?? id);
                            const part = detail && tx?.splits[detail.splitIndex];
                            const other = r.transferCandidates?.includes(id) && tx && accountNames.get(tx.accountId);
                            const memo = part?.memo || tx?.memo;
                            // The budget keeps its own figure for money that came in another currency.
                            const has = Math.abs(part?.amount ?? tx?.amount ?? r.amount);
                            const differs = !!r.near && has !== Math.abs(r.amount) && t("{amount} in your budget", { amount: money(has) });
                            const values = { date: tx ? formatDate(tx.date) : "", payee: tx?.payee || t("Transfer") };
                            const label = other
                              ? r.amount > 0
                                ? t("Transfer from {account}: {date} · {payee}", { account: other, ...values })
                                : t("Transfer to {account}: {date} · {payee}", { account: other, ...values })
                              : t("Match: {date} · {payee}", values);
                            const because = id === r.suggestedMatchId && r.matchReason && suggestedBecause[r.matchReason]?.();
                            return {
                              id: `match:${id}`,
                              label: label + (detail ? ` · ${t("Split {number}", { number: detail.splitIndex + 1 })}` : ""),
                              description: [because, r.previouslyMatchedCandidates?.includes(id) && t("Previously imported"), differs, memo].filter(Boolean).join(" · "),
                            };
                          }),
                        ]}
                        footer={!r.duplicate && r.candidates.length > listed(r).length ? (
                          <p className="import-match-note">
                            {tn(
                              r.candidates.length - listed(r).length,
                              "{count} more of the same amount within ten days isn't listed",
                              "{count} more of the same amount within ten days aren't listed",
                            )}
                          </p>
                        ) : undefined}
                      />
                    )}
                  </td>
                </tr>
              );
            })}
            {inView.after > 0 && (
              <tr aria-hidden className="spacer-row" style={{ height: inView.after }}>
                <td colSpan={hasFiling ? 5 : 4} />
              </tr>
            )}
          </tbody>
        </table>
      </div>
      <div className="form-actions">
        {undecided > 0 && (
          <span className="help">{tn(undecided, "{count} row needs a choice", "{count} rows need a choice")}</span>
        )}
        {suggested.length > 0 && (
          <button
            className="secondary"
            disabled={busy}
            onClick={() =>
              setChoices({ ...choices, ...Object.fromEntries(suggested.map((r) => [r.id, `match:${r.transferCandidates![0]}`])) })
            }
          >
            {tn(suggested.length, "Pair {count} suggested transfer", "Pair {count} suggested transfers")}
          </button>
        )}
        {undecided > 0 && (
          <>
            <button className="secondary" disabled={busy} onClick={() => decide("new")}>
              {tn(undecided, "Add it as new", "Add them as new")}
            </button>
            <button className="secondary" disabled={busy} onClick={() => decide("skip")}>
              {tn(undecided, "Skip it", "Skip them")}
            </button>
          </>
        )}
        {/* Not while the import saves: it lands all the same. */}
        <button className="secondary" disabled={busy} onClick={onCancel}>
          {cancelLabel}
        </button>
        <button className="primary import-go" disabled={busy || undecided > 0 || !importing} onClick={() => onImport(chosen(), importing)}>
          <BusyLabel busy={busy} idle={tn(importing, "Import {count} transaction", "Import {count} transactions")} working={t("Importing…")} />
        </button>
      </div>
    </>
  );
}

/** After an import: the new transactions without a category, offered to the assistant. */
export function CategorizeOffer({ uncategorized, onCategorize }: { uncategorized: Uncategorized; onCategorize: () => void }) {
  const n = uncategorized.ids.length;
  return (
    <div className="import-assist">
      <MessageSquareText size={16} aria-hidden />
      <p>
        {n === 1
          ? t("1 new transaction has no category.")
          : tn(n, "{count} new transactions have no category.", "{count} new transactions have no category.")}
        <small>{t("Opens the assistant with them attached. Nothing is sent until you press Send.")}</small>
      </p>
      <button type="button" className="secondary small" onClick={onCategorize}>
        {t("Categorize with the assistant")}
      </button>
    </div>
  );
}
