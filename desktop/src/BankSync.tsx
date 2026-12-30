import { useEffect, useRef, useState } from "react";
import { Check, Landmark, MessageSquareText, RefreshCw } from "lucide-react";
import { clearDrafts } from "./bankDrafts";
import { CategorizeOffer, ImportReview, uncategorizedImports, type ImportChoice, type Uncategorized } from "./BankImport";
import { simplefin, type BankPreview, type AccountReview, type SimpleFinAccount, type SimpleFinStatus, type Synced } from "./simplefin";
import { errorText, formatDate, money } from "./format";
import { id, today, type Account, type Budget, type Summary } from "./types";
import { step, workflow, type Step } from "./steps";
import type { Edit, Saved, Transform } from "./useBudget";
import { BusyLabel, BusySpinner, DateInput, Reveal, SlowSpinner, usePageData, useToast } from "./ui";
import { useAmountsHidden } from "./ui/privacy";
import { Modal } from "./forms";
import { getLanguage, t, tn } from "./i18n";
import "./import.css";

/** A first sync brings in this many days unless the user picks another start. */
const FIRST_DAYS = 30;
export const daysAgo = (n: number, from = today()) => {
  const [y, m, d] = from.split("-").map(Number);
  const day = new Date(y, m - 1, d - n);
  return `${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, "0")}-${String(day.getDate()).padStart(2, "0")}`;
};

/**
 * Links `sf` to the account `target`, or to none: the engine's `setBankLink`, which unlinks any other
 * account it filled (one budget account per SimpleFIN account), or `unlinkBank`.
 */
export const linkStep = (sf: SimpleFinAccount, target: string | null, from = daysAgo(FIRST_DAYS)): Step =>
  target
    ? workflow({ type: "setBankLink", accountId: target, bankId: sf.id, from, name: sf.name, org: sf.org })
    : workflow({ type: "unlinkBank", bankId: sf.id });
/** Every budget account linked to the SimpleFIN account `bankId` unlinked (the engine's `unlinkBank`). */
const unlinkStep = (bankId: string): Step => workflow({ type: "unlinkBank", bankId });

/** Every SimpleFIN account to show: the ones SimpleFIN listed, then any linked ones it hasn't listed yet. */
export function listedAccounts(budget: Budget, listed: SimpleFinAccount[]): SimpleFinAccount[] {
  const extra = budget.accounts
    .filter((a) => a.simplefin && !listed.some((s) => s.id === a.simplefin!.id))
    .map((a) => ({
      id: a.simplefin!.id,
      name: a.simplefin!.name ?? a.name,
      org: a.simplefin!.org ?? "",
      currency: budget.currency,
      balance: null,
      balanceDate: null,
    }));
  return [...listed, ...extra];
}

/** What the assistant is asked about an account's bank sync: ready to send, not sent. */
export function syncHelpText(account: string, problem = "") {
  return [
    t("Help me with bank sync for {account}.", { account }),
    problem && t("The sync said: {problem}", { problem }),
    t("Check how it's linked, when it last synced, and whether its balance and signs look right."),
  ]
    .filter(Boolean)
    .join(" ");
}

/** A synced account whose last sync is over a week old, or that hasn't synced yet. */
export const staleSync = (a: Account, now = today()) => !a.simplefin?.lastSync || a.simplefin.lastSync < daysAgo(7, now);

/**
 * The SimpleFIN connection's state on this computer, kept (ui/page.tsx): Settings and an account's
 * sync details open on the last one at once and read it again, as a sync anywhere changes it.
 * Null until it's first read; one that can't be read again keeps the last, with `error`.
 */
function useConnection() {
  const connection = usePageData<SimpleFinStatus>("simplefinStatus", "", () => simplefin.status(), [], { service: true });
  return { status: connection.data ?? null, error: connection.error, set: connection.set, reload: connection.reload };
}

/** Whether SimpleFIN's part of Settings › Import can show: its connection is read, or can't be. */
export function useBankSyncReady(on: boolean) {
  const { data, error } = usePageData<SimpleFinStatus>("simplefinStatus", "", on ? () => simplefin.status() : null, [], { service: true });
  return !on || !!data || !!error;
}

/** Settings › Import: connect SimpleFIN Bridge and choose which accounts it fills. */
export function BankSyncSettings({
  budget,
  edit,
  transform,
  onSync,
}: {
  budget: Budget;
  edit: Edit;
  transform: Transform;
  onSync: () => void;
}) {
  const connection = useConnection();
  const status = connection.status;
  const [token, setToken] = useState("");
  const [busy, setBusy] = useState("");
  const [message, setMessage] = useState("");
  const [removing, setRemoving] = useState(false);
  const [setup, setSetup] = useState<{ sf: SimpleFinAccount; into?: Account }>();
  const [unlink, setUnlink] = useState<string>();
  const run = async (what: string, work: () => Promise<SimpleFinStatus>) => {
    setBusy(what);
    setMessage("");
    try {
      connection.set(await work());
      return true;
    } catch (e) {
      setMessage(errorText(e));
      return false;
    } finally {
      setBusy("");
    }
  };
  const save = (steps: Step[]) => void transform(steps).catch((e) => setMessage(errorText(e)));
  // The first time, it opens once the connection's state is read, rather than popping in and
  // pushing the panels below it down; after that the state is kept, and it's simply there.
  if (!status) return <Reveal open={false}>{null}</Reveal>;
  const linked = budget.accounts.filter((a) => a.simplefin && !a.archived);
  const open = budget.accounts.filter((a) => !a.archived);
  const accounts = listedAccounts(budget, status.accounts);
  return (
    <Reveal open>
      <section className="panel bank-sync">
        <h2>{t("Bank sync")}</h2>
        {/* Reading the connection again failed: what it last said stays, and this says so. */}
        {connection.error && (
          <p className="form-error" role="alert">
            {connection.error}{" "}
            <button className="link-button" onClick={connection.reload}>
              {t("Try again")}
            </button>
          </p>
        )}
        {!status.store ? (
          <p className="import-lead">
            {t("Bank sync keeps its connection in the system's credential store, which this computer doesn't have.")}
          </p>
        ) : !status.connected ? (
          <>
            <p className="import-lead">
              {t("Bring in transactions from US and Canadian banks through SimpleFIN Bridge, a subscription you pay SimpleFIN for. Your bank login stays with SimpleFIN, and the transactions come straight to this computer. You review every one before it's added.")}
            </p>
            <ol className="bank-sync-steps">
              <li>
                {t("At SimpleFIN Bridge, add your bank and make a setup token for UrBudget.")}{" "}
                <button type="button" className="link-button" onClick={() => void simplefin.openBridge().catch((e) => setMessage(errorText(e)))}>
                  {t("Open SimpleFIN Bridge")}
                </button>
              </li>
              <li>{t("Paste the setup token here. It works once.")}</li>
            </ol>
            <label className="bank-sync-token">
              {t("Setup token")}
              <textarea
                rows={3}
                value={token}
                spellCheck={false}
                autoComplete="off"
                onChange={(e) => setToken(e.target.value)}
              />
            </label>
            <div className="form-actions">
              <span className="help">
                {t("UrBudget keeps the connection in {store}, never in the budget file.", { store: status.store })}
              </span>
              <button
                className="primary"
                disabled={!token.trim() || !!busy}
                onClick={async () => {
                  const pasted = token;
                  setToken("");
                  if (!(await run("connect", () => simplefin.connect(pasted)))) connection.reload();
                }}
              >
                <BusyLabel busy={busy === "connect"} idle={t("Connect")} working={t("Connecting…")} />
              </button>
            </div>
          </>
        ) : (
          <>
            <p className="import-lead">
              {t("Connected to SimpleFIN Bridge. Choose the account each bank account syncs into, then press Sync on the account or here. You review every transaction before it's added.")}
            </p>
            {status.messages.map((m) => (
              <p key={m} className="notice">
                {m}
              </p>
            ))}
            {setup && (
              <BankSetup key={setup.sf.id} sf={setup.sf} into={setup.into} budget={budget} transform={transform} close={() => setSetup(undefined)} />
            )}
            {accounts.length ? (
              <div className="table-scroll">
                <table className="bank-sync-accounts">
                  <thead>
                    <tr>
                      <th>{t("At the bank")}</th>
                      <th className="num">{t("Balance")}</th>
                      <th>{t("Syncs into")}</th>
                      <th>{t("Since")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {accounts.map((sf) => {
                      const into = budget.accounts.find((a) => !a.archived && a.simplefin?.id === sf.id);
                      const foreign = sf.currency !== budget.currency;
                      // The one account of the bank account's own name, offered while it isn't linked.
                      const alike = into || foreign ? [] : open.filter((a) => !a.simplefin && a.name.trim().toLocaleLowerCase(getLanguage()) === sf.name.trim().toLocaleLowerCase(getLanguage()));
                      const suggested = alike.length === 1 ? alike[0] : undefined;
                      return (
                        <tr key={sf.id}>
                          <td>
                            {sf.name}
                            {sf.org && <small className="bank-text">{sf.org}</small>}
                          </td>
                          <td className="num">{sf.balance === null ? "" : money(sf.balance, { currency: sf.currency })}</td>
                          <td>
                            {foreign && !into ? (
                              <span className="help">
                                {sf.currency
                                  ? t("In {currency}; this budget uses {budget}", { currency: sf.currency, budget: budget.currency })
                                  : t("In a currency of its own; this budget uses {budget}", { budget: budget.currency })}
                              </span>
                            ) : (
                              <>
                                <select
                                  aria-label={t("Account for {name}", { name: sf.name })}
                                  value={into?.id ?? ""}
                                  onChange={(e) => {
                                    const target = e.target.value;
                                    setUnlink(undefined);
                                    if (target === "#new") setSetup({ sf });
                                    else if (!target && into) setUnlink(sf.id);
                                    else if (target) save([linkStep(sf, target)]);
                                  }}
                                >
                                  <option value="">{t("Don't sync")}</option>
                                  {!into && <option value="#new">{t("New account…")}</option>}
                                  {open.map((a) => (
                                    <option key={a.id} value={a.id}>
                                      {a.simplefin && a.simplefin.id !== sf.id ? t("{name} (linked to another)", { name: a.name }) : a.name}
                                    </option>
                                  ))}
                                </select>
                                {suggested && (
                                  <span className="filing-why">
                                    <button type="button" className="filing-take" onClick={() => save([linkStep(sf, suggested.id)])}>
                                      <Check size={12} aria-hidden />
                                      <span>{suggested.name}</span>
                                    </button>
                                    <small>{t("Suggested account")}</small>
                                  </span>
                                )}
                              </>
                            )}
                          </td>
                          <td>
                            {unlink === sf.id ? (
                              <div className="bank-sync-since">
                                <span>{t("Unlink {name}?", { name: sf.name })}</span>
                                <button type="button" className="secondary small" onClick={() => setUnlink(undefined)}>
                                  {t("Keep it")}
                                </button>
                                <button
                                  type="button"
                                  className="primary small"
                                  onClick={() => {
                                    save([unlinkStep(sf.id)]);
                                    setUnlink(undefined);
                                  }}
                                >
                                  {t("Unlink")}
                                </button>
                              </div>
                            ) : into?.simplefin && (
                              <div className="bank-sync-since">
                                {into.simplefin.lastSync ? (
                                  <>
                                    <span>{t("Synced {date}", { date: formatDate(into.simplefin.lastSync) })}</span>
                                    {!foreign && (
                                      <button type="button" className="link-button" onClick={() => setSetup({ sf, into })}>
                                        {t("Check older activity")}
                                      </button>
                                    )}
                                  </>
                                ) : (
                                  <DateInput
                                    label={t("First day to bring in for {name}", { name: sf.name })}
                                    value={into.simplefin.from}
                                    onChange={(typed) => {
                                      const from = typed > today() ? today() : typed < daysAgo(365) ? daysAgo(365) : typed;
                                      // The same link again keeps the rest of it (setBankLink).
                                      edit(
                                        (d) => void (d.accounts.find((a) => a.id === into.id)!.simplefin!.from = from),
                                        [workflow({ type: "setBankLink", accountId: into.id, bankId: sf.id, from })],
                                      );
                                    }}
                                  />
                                )}
                                {into.kind === "credit" && (
                                  <label className="checkbox-label">
                                    <input
                                      type="checkbox"
                                      checked={!!into.simplefin.flipSigns}
                                      onChange={(e) => {
                                        const flipSigns = e.target.checked;
                                        edit(
                                          (d) => void (d.accounts.find((a) => a.id === into.id)!.simplefin!.flipSigns = flipSigns),
                                          [workflow({ type: "setBankLink", accountId: into.id, bankId: sf.id, from: into.simplefin!.from, flipSigns })],
                                        );
                                      }}
                                    />
                                    {t("Purchases arrive as money in")}
                                  </label>
                                )}
                              </div>
                            )}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            ) : (
              <p className="help">{t("SimpleFIN hasn't listed your accounts yet.")}</p>
            )}
            <p className="help">
              {t("SimpleFIN allows about 24 requests a day. A sync is one request for every account; a first sync that reaches further back takes one per 45 days. Used today: {used} of {limit}.", {
                used: status.requestsToday,
                limit: status.dailyLimit,
              })}
            </p>
            {removing ? (
              <div className="notice bank-sync-remove">
                <span>
                  {t("Account links and imported transactions stay in your budget. Remove the bank at SimpleFIN Bridge to stop its access.")}
                </span>
                <button className="secondary small" onClick={() => setRemoving(false)}>
                  {t("Keep it")}
                </button>
                <button
                  className="primary small"
                  disabled={!!busy}
                  onClick={async () => {
                    if (await run("remove", simplefin.disconnect)) {
                      setRemoving(false);
                      setSetup(undefined);
                      setUnlink(undefined);
                      clearDrafts();
                    }
                  }}
                >
                  {t("Disconnect this device")}
                </button>
              </div>
            ) : (
              <div className="form-actions">
                <button className="text-button" onClick={() => setRemoving(true)}>
                  {t("Disconnect this device")}
                </button>
                <button className="secondary" disabled={!!busy} onClick={() => void run("refresh", simplefin.refresh)}>
                  <BusySpinner busy={busy === "refresh"} icon={RefreshCw} />{" "}
                  {accounts.length ? t("Refresh the list") : t("List my accounts")}
                </button>
                <button className="primary" disabled={!linked.length || !!busy} onClick={onSync}>
                  {t("Sync now")}
                </button>
              </div>
            )}
          </>
        )}
        {message && (
          <p role="status" className="import-result">
            {message}
          </p>
        )}
      </section>
    </Reveal>
  );
}

/**
 * A sync: one download for every linked account, then each account's review in turn, starting
 * with `first`. Accounts with nothing new are marked synced; nothing else changes until the user
 * imports an account's rows.
 */
export function BankSync({
  budget,
  balances,
  available,
  first,
  transform,
  saved,
  close,
  onAsk,
  onCategorize,
}: {
  budget: Budget;
  balances: Map<string, Summary["accounts"][number]>;
  /** This month's available amounts, beside categories in the review. */
  available?: Map<string, number>;
  /** The account whose Sync was pressed, reviewed first. */
  first?: string;
  transform: Transform;
  /** The bank's review and holdings, of the saved budget (useBudget). */
  saved: Saved;
  close: () => void;
  /** Opens the assistant about an account's sync, with what went wrong. */
  onAsk?: (account: Account, problem: string) => void;
  /** Offers the assistant the new transactions that came in without a category. */
  onCategorize?: (uncategorized: Uncategorized) => void;
}) {
  const toast = useToast();
  const [synced, setSynced] = useState<Synced | null>(null);
  // The budget the rows were checked against.
  const [base, setBase] = useState<Budget | null>(null);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(true);
  const [skipped, setSkipped] = useState<string[]>([]);
  const [imported, setImported] = useState(0);
  const [left, setLeft] = useState<Uncategorized>({ ids: [], accounts: [] });
  const latest = useRef(budget);
  latest.current = budget;
  const nothingNew = (r: AccountReview) => !r.error && r.rows.every((row) => row.duplicate);
  // Saves the steps as one edit, then checks the rows against the budget saved. Its reply can be
  // a different object from the preview, even for the same financial edit. Advance the account
  // list only after the save succeeds.
  const commit = async (work: (b: Budget) => Step[] | Promise<Step[]>, count = 0) => {
    let before: Budget | undefined;
    const made = await transform(async (b) => {
      before = b;
      return work(b);
    });
    if (!before) return;
    const after = made ?? before;
    const refreshed = await simplefin.sync(saved, false);
    const fresh = await uncategorizedImports(before, after);
    setSynced(refreshed);
    setBase(after);
    setImported((n) => n + count);
    setLeft((l) => ({ ids: [...l.ids, ...fresh.ids], accounts: [...new Set([...l.accounts, ...fresh.accounts])] }));
  };
  // One download per dialog, even when React runs the effect twice: each one counts against
  // SimpleFIN's daily requests.
  const started = useRef(false);
  useEffect(() => {
    if (started.current) return;
    started.current = true;
    void (async () => {
      try {
        let s = await simplefin.sync(saved, true);
        let shown = budget;
        // What a brokerage sends of its holdings goes in with the sync, with nothing to review: an
        // edit of its own, and the rows are checked again against the budget it saved.
        if (s.reviews.some((r) => r.holdings)) {
          const after = await simplefin.holdings(saved);
          if (after !== shown) [shown, s] = [after, await simplefin.sync(saved, false)];
        }
        // Accounts with nothing new are synced through today; ones already marked are left alone,
        // so a quiet sync adds no empty undo step.
        const quiet = s.reviews.filter(
          (r) => nothingNew(r) && shown.accounts.find((a) => a.id === r.accountId)?.simplefin?.lastSync !== s.through,
        );
        if (quiet.length) await commit(() => quiet.map((r) => simplefin.importStep(r.accountId, [], s.through)));
        else {
          setSynced(s);
          setBase(shown);
        }
      } catch (e) {
        setError(errorText(e));
      } finally {
        setBusy(false);
      }
    })();
  }, []);
  const name = (id: string) => budget.accounts.find((a) => a.id === id)?.name ?? "";
  const reviews = synced ? [...synced.reviews].sort((a, b) => +(b.accountId === first) - +(a.accountId === first)) : [];
  const pending = reviews.filter((r) => !nothingNew(r) && !r.error && !skipped.includes(r.accountId));
  const current = pending[0];
  const save = async (r: AccountReview, choices: ImportChoice[], count: number) => {
    setBusy(true);
    setMessage("");
    try {
      if (latest.current !== base) {
        // Something else changed the budget (a schedule posting): check the rows again first.
        setSynced(await simplefin.sync(saved, false));
        setBase(latest.current);
        setMessage(t("Your budget changed, so these rows were checked again. Look them over, then import."));
        return;
      }
      await commit((b) => {
        if (b !== base) throw Error(t("Your budget changed. Sync again before importing."));
        return [simplefin.importStep(r.accountId, choices, synced!.through)];
      }, count);
      if (r.draftKey) clearDrafts(r.draftKey);
    } catch (e) {
      setMessage(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  const done = synced && !current;
  const quietOnly = done && !busy && !synced.messages.length && reviews.every((r) => !r.error) && !skipped.length;
  useEffect(() => {
    if (quietOnly && imported) {
      close();
      toast({
        message: tn(
          imported,
          "Imported {count} transaction from your bank for review.",
          "Imported {count} transactions from your bank for review.",
        ),
        offer:
          onCategorize && left.ids.length
            ? { label: t("Categorize with the assistant"), onClick: () => onCategorize(left) }
            : undefined,
      });
    }
  }, [quietOnly]);
  const account = current && budget.accounts.find((a) => a.id === current.accountId);
  // A card whose every new row is money in: its bank probably sends purchases as deposits.
  const fresh = current?.rows.filter((r) => !r.duplicate) ?? [];
  const allIn = account?.kind === "credit" && fresh.length >= 3 && fresh.every((r) => r.amount > 0);
  const failed = done ? reviews.find((r) => r.error) : undefined;
  const about = account ?? budget.accounts.find((a) => a.id === (failed ?? reviews[0])?.accountId);
  const problem = allIn
    ? t("Every new row from the card came in as money in.")
    : (failed?.error ?? (done || account ? synced?.messages[0] : undefined));
  return (
    <div className="bank-import bank-sync-review">
      {synced?.messages.map((m) => (
        <p key={m} className="notice">
          {m}
        </p>
      ))}
      {error ? (
        <>
          <p className="notice error">{error}</p>
          <div className="form-actions">
            <button className="primary" onClick={close}>
              {t("Close")}
            </button>
          </div>
        </>
      ) : !synced ? (
        <p className="bank-sync-wait">
          <SlowSpinner>{t("Getting your transactions from SimpleFIN…")}</SlowSpinner>
        </p>
      ) : current && account ? (
        <>
          <ImportReview
            key={current.draftKey ?? current.accountId}
            draftKey={current.draftKey ?? undefined}
            budget={budget}
            available={available}
            rows={current.rows}
            busy={busy}
            icon={<Landmark size={18} aria-hidden />}
            title={t("{source} into {account}", {
              source: <strong>{current.name || "SimpleFIN"}</strong>,
              account: account.name,
            })}
            action={
              pending.length > 1 ? (
                <span className="help">{tn(pending.length - 1, "{count} more after this", "{count} more after this")}</span>
              ) : undefined
            }
            cancelLabel={t("Skip this account")}
            onCancel={() => setSkipped([...skipped, current.accountId])}
            onImport={(choices, count) => void save(current, choices, count)}
          />
          {current.balance !== null && (
            <p className="help">
              {current.balanceDate
                ? t("The bank's balance: {bank} on {date}. UrBudget's, before this import: {ours}.", {
                    bank: money(current.balance, { symbol: true }),
                    date: formatDate(current.balanceDate),
                    ours: money(balances.get(account.id)?.balance ?? account.openingBalance, { symbol: true }),
                  })
                : t("The bank's balance: {bank}. UrBudget's, before this import: {ours}.", {
                    bank: money(current.balance, { symbol: true }),
                    ours: money(balances.get(account.id)?.balance ?? account.openingBalance, { symbol: true }),
                  })}
            </p>
          )}
        </>
      ) : (
        <>
          <p className="import-lead">
            {imported
              ? tn(
                  imported,
                  "Imported {count} transaction. It's waiting for your approval.",
                  "Imported {count} transactions. They're waiting for your approval.",
                )
              : t("Nothing new to import.")}
          </p>
          {onCategorize && left.ids.length > 0 && (
            <CategorizeOffer
              uncategorized={left}
              onCategorize={() => {
                close();
                onCategorize(left);
              }}
            />
          )}
          <ul className="bank-sync-summary">
            {reviews.map((r) => (
              <li key={r.accountId}>
                <strong>{name(r.accountId)}</strong>{" "}
                {r.error ?? (skipped.includes(r.accountId) ? t("Skipped for now.") : t("Up to date."))}
              </li>
            ))}
          </ul>
          <div className="form-actions">
            <button className="primary" onClick={close}>
              {t("Done")}
            </button>
          </div>
        </>
      )}
      {message && (
        <p role="status" className="import-result">
          {message}
        </p>
      )}
      {onAsk && about && problem && (
        <div className="import-assist needed">
          <MessageSquareText size={16} aria-hidden />
          <p>
            {allIn
              ? t("Every new row from this card came in as money in. If these are purchases, the bank sends signs the other way round, and the assistant can check it with you.")
              : t("The assistant can look at this sync with you and say what to try.")}
            <small>{t("Opens the assistant with a question ready. Nothing is sent until you press Send.")}</small>
          </p>
          <button type="button" className="secondary small" onClick={() => onAsk(about, problem)}>
            {t("Ask the assistant")}
          </button>
        </div>
      )}
      {synced && (
        <p className="help">
          {t("Requests to SimpleFIN today: {used} of {limit}.", { used: synced.requestsToday, limit: synced.dailyLimit })}
        </p>
      )}
    </div>
  );
}


/** An account's bank sync at a glance: where it syncs from, when, the bank's balance beside the budget's. */
export function BankSyncDetails({
  budget,
  account,
  balances,
  transform,
  undo,
  onSync,
  onSettings,
  onAsk,
  close,
}: {
  budget: Budget;
  account: Account;
  balances: Map<string, Summary["accounts"][number]>;
  transform: Transform;
  undo: () => void;
  onSync: () => void;
  onSettings: () => void;
  onAsk?: () => void;
  close: () => void;
}) {
  const toast = useToast();
  const { status } = useConnection();
  const link = account.simplefin;
  if (!link) return null;
  const listed = status?.accounts.find((a) => a.id === link.id);
  const balance = balances.get(account.id)?.balance ?? account.openingBalance;
  const next = link.lastSync ? daysAgo(7, link.lastSync) : link.from;
  const org = listed?.org || link.org;
  const reversed =
    account.kind === "credit" && !!listed?.balance && !!balance && Math.sign(listed.balance) !== Math.sign(balance);
  // Every account linked to this bank account stops syncing with it, and Undo brings the link
  // back as it was, its last sync included.
  const unlink = () => {
    close();
    transform([unlinkStep(link.id)]).then(
      () => toast({ message: t("{name} no longer syncs with its bank.", { name: account.name }), action: { label: t("Undo"), onClick: undo } }),
      (e) => toast({ message: errorText(e), tone: "error" }),
    );
  };
  return (
    <div className="bank-sync-details">
      <dl>
        <dt>{t("At the bank")}</dt>
        <dd>
          {listed?.name ?? link.name ?? t("Bank account")}
          {org && <small className="bank-text">{org}</small>}
        </dd>
        <dt>{t("Last synced")}</dt>
        <dd>{link.lastSync ? formatDate(link.lastSync) : t("Not yet")}</dd>
        <dt>{t("Next sync")}</dt>
        <dd>{t("Brings in what posted from {date} on", { date: formatDate(next) })}</dd>
        <dt>{t("The bank's balance")}</dt>
        <dd>
          {listed?.balance != null
            ? listed.balanceDate
              ? t("{amount} on {date}", {
                  amount: money(listed.balance, { currency: listed.currency }),
                  date: formatDate(listed.balanceDate),
                })
              : money(listed.balance, { currency: listed.currency })
            : t("Shown after a sync")}
        </dd>
        <dt>{t("UrBudget's balance")}</dt>
        <dd>{money(balance, { symbol: true })}</dd>
        {account.kind === "credit" && (
          <>
            <dt>{t("Card amounts")}</dt>
            <dd>{link.flipSigns ? t("Reversed: purchases arrive as money in") : t("As the bank sends them")}</dd>
          </>
        )}
        <dt>{t("Connection")}</dt>
        <dd>
          {!status
            ? <SlowSpinner size={13} label={t("Connection")} />
            : status.connected
              ? t("SimpleFIN Bridge · {used} of {limit} requests today", { used: status.requestsToday, limit: status.dailyLimit })
              : t("Not connected on this computer. Connect in Settings & data › Import.")}
        </dd>
      </dl>
      {/* What the bank's answer brings (it's read as this opens) eases in, rather than the
          dialog jumping taller. */}
      <Reveal open={reversed || (!!listed && listed.currency !== budget.currency) || !!status?.messages.length} className="bank-sync-notices">
        <div className="bank-sync-notices-list">
          {reversed && (
            <p className="notice">
              {t("The bank's balance and UrBudget's have opposite signs. If the card's purchases came in as money in, turn on Purchases arrive as money in, in Bank sync settings.")}
            </p>
          )}
          {listed && listed.currency !== budget.currency && (
            <p className="notice error">
              {listed.currency
                ? t("This bank account is in {currency}, but this budget uses {budget}.", { currency: listed.currency, budget: budget.currency })
                : t("This bank account is in a currency of its own, but this budget uses {budget}.", { budget: budget.currency })}
            </p>
          )}
          {status?.messages.map((m) => (
            <p key={m} className="notice">
              {m}
            </p>
          ))}
        </div>
      </Reveal>
      <div className="form-actions">
        <button className="text-button" onClick={unlink}>
          {t("Unlink")}
        </button>
        <button className="secondary" onClick={onSettings}>
          {t("Bank sync settings")}
        </button>
        {onAsk && (
          <button className="secondary" onClick={onAsk}>
            <MessageSquareText size={14} /> {t("Ask the assistant")}
          </button>
        )}
        <button className="primary" disabled={!status?.connected} onClick={onSync}>
          <RefreshCw size={14} /> {t("Sync now")}
        </button>
      </div>
    </div>
  );
}

/**
 * Links a bank account to a new account, which starts at the balance the bank's own balance and
 * activity give it: seen first, and added together with its link, or neither is saved. With `into`,
 * the account it fills already: how much further back the next sync goes.
 */
function BankSetup({ sf, budget, transform, close, into }: {
  sf: SimpleFinAccount;
  budget: Budget;
  transform: Transform;
  close: () => void;
  into?: Account;
}) {
  const [from, setFrom] = useState(() => {
    const first = into?.simplefin?.from;
    if (!first) return daysAgo(FIRST_DAYS);
    const before = daysAgo(FIRST_DAYS, first);
    return before < daysAgo(365) ? daysAgo(365) : before;
  });
  const [type, setType] = useState("checking");
  const [flipSigns, setFlip] = useState(!!into?.simplefin?.flipSigns);
  // What was seen no longer holds once what it was asked with changes.
  const [preview, setPreview] = useState<BankPreview>();
  const [busy, setBusy] = useState<"" | "preview" | "save">("");
  const [error, setError] = useState("");
  const hidden = useAmountsHidden();
  // Each 45 days of history is a request of its own.
  const requests = 1 + Array.from({ length: 8 }, (_, i) => daysAgo((i + 1) * 45)).filter((d) => d >= from).length;
  const opening = preview?.openingBalance ?? null;
  const run = async (what: "preview" | "save", work: () => Promise<void>) => {
    setBusy(what);
    setError("");
    try {
      await work();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy("");
    }
  };
  const look = () => run("preview", async () => setPreview(await simplefin.preview(sf.id, from, flipSigns)));
  const save = () =>
    run("save", async () => {
      const accountId = into?.id ?? id();
      const link = workflow({
        type: "setBankLink", accountId, bankId: sf.id, name: sf.name, org: sf.org, from, flipSigns, backfill: !!into, requireUnlinked: !into,
      });
      const steps = into ? [link] : [step("accountCreate", { id: accountId, name: sf.name, accountType: type, balance: opening }), link];
      await transform((current) => {
        if (current !== budget) throw Error(t("Your budget changed. Sync again before importing."));
        return steps;
      });
      close();
    });
  return (
    <Modal title={into ? t("Check older activity") : t("New account")} close={close} className="bank-setup">
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (!busy && (into || opening !== null)) void save();
        }}
      >
        <p className="bank-setup-source">
          <strong>{sf.name}</strong>
          {sf.org && <small>{sf.org}</small>}
        </p>
        <div className={into ? undefined : "form-grid"}>
          {!into && (
            <label>
              {t("Account type")}
              <select value={type} disabled={!!busy} onChange={(e) => setType(e.target.value)}>
                <option value="checking">{t("Checking")}</option>
                <option value="savings">{t("Savings")}</option>
                <option value="creditCard">{t("Credit card")}</option>
              </select>
            </label>
          )}
          <label>
            {t("First import from")}
            <DateInput
              label={t("First day to bring in for {name}", { name: sf.name })}
              value={from}
              onChange={(day) => {
                setFrom(day > today() ? today() : day < daysAgo(365) ? daysAgo(365) : day);
                setPreview(undefined);
              }}
            />
          </label>
        </div>
        {into ? (
          <p className="help">{t("The next sync goes back to this day. Transactions already in your budget are skipped.")}</p>
        ) : (
          <>
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={flipSigns}
                disabled={!!busy}
                onChange={(e) => {
                  setFlip(e.target.checked);
                  setPreview(undefined);
                }}
              />
              {t("Purchases arrive as money in")}
            </label>
            <div className="bank-setup-preview" role="status">
              <div>
                {!preview ? (
                  <span>{t("See the opening balance before anything is added.")}</span>
                ) : opening === null ? (
                  <span>{t("Balance unavailable. Create the account manually or try again.")}</span>
                ) : (
                  <>
                    <small>{t("Estimated opening balance")}</small>
                    <strong className={`num ${opening < 0 && !hidden ? "negative" : ""}`}>{money(opening, { symbol: true })}</strong>
                  </>
                )}
                {preview && preview.amount !== null ? (
                  <small>
                    {t("Latest: {payee}", { payee: preview.example ?? "" })} · <span className="num">{money(preview.amount, { symbol: true })}</span>
                  </small>
                ) : !preview ? (
                  <small>{tn(requests, "Uses {count} request to SimpleFIN.", "Uses {count} requests to SimpleFIN.")}</small>
                ) : null}
              </div>
              {opening === null && (
                <button type="button" className="secondary" disabled={!!busy} onClick={() => void look()}>
                  <BusyLabel busy={busy === "preview"} idle={preview ? t("Try again") : t("Preview")} working={t("Checking…")} />
                </button>
              )}
            </div>
          </>
        )}
        {error && (
          <p className="form-error" role="alert">
            {error}
          </p>
        )}
        <div className="form-actions">
          <button type="button" className="secondary" onClick={close}>
            {t("Cancel")}
          </button>
          <button className="primary" disabled={!!busy || (!into && opening === null)}>
            <BusyLabel busy={busy === "save"} idle={into ? t("Save") : t("Add account")} working={t("Saving…")} />
          </button>
        </div>
      </form>
    </Modal>
  );
}
