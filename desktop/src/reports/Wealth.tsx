import { useRef, useState } from "react";
import { ChevronRight, Download } from "lucide-react";
import { Modal } from "../forms";
import { api } from "../bridge";
import { Performance } from "./Investing";
import { PointControls, usePoint, positionIn, HoldingDetails } from "./Inspection";
import { BarList, ColumnChart, Legend, LineChart, LinesChart } from "../charts/Charts";
import { errorText, formatDate, money, monthName } from "../format";
import { cashByCurrency, holdingLine as aboutHolding } from "../holdings";
import { accountType, inNetWorth, isLoanType } from "../accounts";
import { today, type Account, type Portfolio } from "../types";
import { formatCount, list, ltr, t, tn } from "../i18n";
import { textWidth } from "../ui/columns";
import { Tabs, Held, PageProgress, Placeholder } from "../ui";
import { ASSET_SECTIONS, DEBT_SECTIONS, LIQUID, balanceSheet, heldLines, sectionTotal, type HeldLine, type SheetLine } from "./balanceSheet";
import { holdingAccounts, usePortfolio } from "./portfolio";
import {
  FigureRows,
  Panel,
  ReportTable,
  SERIES,
  SectionRow,
  Tiles,
  firstDay,
  fmt,
  lastDay,
  share,
  signed,
  sum,
  toned,
  useReportColumns,
  type ReportData,
  type Scope,
  type Tile,
} from "./shared";

/** Net worth before the range starts, from the balances just before it. */
export function openingNetWorth(data: ReportData, accounts: Account[]) {
  const opening = data.openingAccounts;
  if (!opening) return data.months[0].netWorth;
  return sum(accounts.filter((a) => inNetWorth(a) && a.id in opening).map((a) => opening[a.id]));
}

/**
 * Each month's change in net worth, and where it came from: what markets did to the investment
 * accounts, and everything else (saving, debt paid down, revalued assets). The two add up to the change.
 */
export function netWorthChanges(data: ReportData, opening: number) {
  return data.months.map((m, i) => {
    const change = m.netWorth - (i ? data.months[i - 1].netWorth : opening);
    const market = m.market ?? 0;
    return { change, market, rest: change - market };
  });
}

// Temporary report scopes live inside the dialog. The original page remains
// mounted underneath it, including its scroll position and all disclosures.
function PerformanceLink({ scope, month, origin }: { scope: Scope; month?: string; origin: string }) {
  const [open, setOpen] = useState(false);
  const [error, setError] = useState("");
  const [exported, setExported] = useState<string | null>(null);
  const [exporting, setExporting] = useState(false);
  const [useSettings, setUseSettings] = useState(false);
  const selected = holdingAccounts(scope.budget).filter(a => !scope.accounts.size || scope.accounts.has(a.id));
  const ids = selected.filter(inNetWorth).map(a => a.id);
  // The override never touches the saved account exclusions, period or remembered view.
  const accountIds = useSettings ? selected.map(a => a.id) : ids;
  const filter = { from: scope.from, to: scope.to, accountIds, categoryIds: [] };
  const page = usePortfolio(scope.budget, filter, open && ids.length > 0);
  const exportCsv = async () => {
    setExporting(true);
    setError("");
    setExported(null);
    try {
      setExported(await api.exportInvestments(scope.budget, filter));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setExporting(false);
    }
  };
  if (!ids.length) return null;
  // Accounts with holdings that are left out of net worth are only in the report's own settings.
  const outside = selected.length > ids.length;
  return <>
    <button className="link-button" onClick={() => { setUseSettings(false); setError(""); setExported(null); setOpen(true); }}>{t("View performance")}</button>
    {open && <Modal title={t("Performance")} close={() => setOpen(false)} wide className="report-dialog">
      {/* Where it was opened from and the months it covers, as a dialog of a figure's transactions says its dates. */}
      <p className="muted txn-dialog-range">
        {useSettings ? t("Investments") : origin} · {monthName(scope.from)} – {monthName(scope.to)}
        {outside && !useSettings && (
          <button className="link-button" onClick={() => { setError(""); setExported(null); setUseSettings(true); }}>{t("Use report settings")}</button>
        )}
      </p>
      {exported && <p role="status">{t("Report exported.")} <button className="link-button"
        onClick={() => void api.reveal(exported).catch(e => setError(errorText(e)))}>{t("Show in folder")}</button></p>}
      {error && <p className="form-error" role="alert">{error}</p>}
      {page.error && <p className="form-error" role="alert">{page.error} <button className="link-button" onClick={page.retry}>{t("Retry report")}</button></p>}
      {page.data ? <Held when={!page.current}><div className="report-body"><Performance key={JSON.stringify([useSettings, accountIds])} budget={scope.budget} portfolio={page.data} initialMonth={useSettings ? undefined : month}
        // Back from an account comes to this dialog, as it was.
        onOpenAccount={scope.onOpenAccount && ((id) => scope.onOpenAccount!(id, t("Performance")))} /></div></Held> : !page.error && <Placeholder />}
      <div className="modal-actions">
        <button className="secondary" disabled={!page.current || exporting} onClick={() => void exportCsv()}>
          <Download size={15} /> {t("Export CSV")}
        </button>
        <button className="primary" onClick={() => setOpen(false)}>{t("Done")}</button>
      </div>
    </Modal>}
  </>;
}

export function NetWorth({ scope }: { scope: Scope }) {
  const { data, budget, accounts } = scope;
  const months = data.months.map((m) => m.month);
  const first = data.months[0],
    last = data.months[data.months.length - 1];
  const opening = openingNetWorth(
    data,
    budget.accounts.filter((a) => !accounts.size || accounts.has(a.id)),
  );
  const change = last.netWorth - opening;
  const changes = netWorthChanges(data, opening);
  const point = usePoint(months);
  const [statement, setStatement] = useState(false);
  const month = data.months[point.index];
  const prior = data.months[point.index - 1];
  const startWorth = prior?.netWorth ?? opening;
  const monthScope = month && { ...scope, from: month.month, to: month.month, data: {
    ...data, months: [month], spending: month.spending, openingAccounts: prior?.accounts ?? data.openingAccounts,
    openingMargin: prior?.margin ?? (prior ? {} : data.openingMargin),
  } };
  const monthly = changes.map((c) => c.change);
  // Only a budget whose investments moved has two sources to tell apart.
  const split = changes.some((c) => c.market !== 0);
  const fromMarkets = sum(changes.map((c) => c.market));
  const shownAccounts = budget.accounts.filter((a) => !accounts.size || accounts.has(a.id));
  const table = useReportColumns("networth", 3);
  const marketTile: Tile = {
    label: t("From markets"),
    value: signed(fromMarkets),
    tone: fromMarkets < 0 ? "negative" : fromMarkets > 0 ? "positive" : undefined,
    // A share only where markets and the whole change went the same way.
    note: fromMarkets * change > 0 ? t("{share} of the change", { share: share(Math.abs(fromMarkets), Math.abs(change)) }) : undefined,
  };
  return (
    <>
      <Tiles
        items={[
          { label: t("Net worth"), value: fmt(last.netWorth), note: t("end of {month}", { month: monthName(last.month) }) },
          {
            label: t("Change"),
            value: signed(change),
            tone: change < 0 ? "negative" : "positive",
            note: `${t("since {month} began", { month: monthName(first.month) })}${opening > 0 ? ` · ${ltr(`${change >= 0 ? "+" : ""}${((change / opening) * 100).toFixed(1)}%`)}` : ""}`,
          },
          { label: t("Assets"), value: fmt(last.assets) },
          {
            label: t("Debts"),
            value: fmt(last.debt),
            note: last.assets > 0 ? t("{share} of assets", { share: share(last.debt, last.assets) }) : undefined,
          },
          ...(split ? [marketTile] : []),
        ]}
      />
      <Panel title={t("Assets, debts and net worth")}>
        {/* The pages for the month chosen (or the whole range), at the end of the row that chooses it. */}
        <PointControls point={point} links={<>
          <PerformanceLink scope={scope} month={month?.month} origin={t("From {report}", { report: t("Net worth") })} />
          {month && <button className="link-button" onClick={() => setStatement(true)}>{t("View balance sheet")}</button>}
        </>}>{month && <>
          {t("Start")} {money(startWorth)} · {t("From markets")} {signed(changes[point.index].market)} · {t("Everything else")} {signed(changes[point.index].rest)} · {t("End")} {money(month.netWorth)}
        </>}</PointControls>
        {statement && monthScope && <Modal title={t("Balance sheet")} close={() => setStatement(false)} wide className="report-dialog">
          <p className="muted txn-dialog-range">{t("From {report}", { report: t("Net worth") })} · {monthName(monthScope.from)}</p>
          <div className="report-body"><BalanceSheet scope={monthScope} /></div>
          <div className="modal-actions">
            <button className="primary" onClick={() => setStatement(false)}>{t("Done")}</button>
          </div>
        </Modal>}
        <ColumnChart selection={point}
          months={months}
          series={[
            { key: "assets", label: t("Assets"), color: SERIES(0), values: data.months.map((m) => m.assets) },
            { key: "debts", label: t("Debts"), color: SERIES(1), values: data.months.map((m) => -m.debt) },
          ]}
          line={{ label: t("Net worth"), color: "var(--text)", values: data.months.map((m) => m.netWorth) }}
          label={t("Assets and debts by month with net worth")}
          format={fmt}
        />
        <Legend
          items={[
            { label: t("Assets"), color: SERIES(0) },
            { label: t("Debts"), color: SERIES(1) },
            { label: t("Net worth"), color: "var(--text)", line: true },
          ]}
        />
      </Panel>
      <Panel title={t("Change each month")}>
        {split ? (
          <>
            <ColumnChart selection={point}
              months={months}
              series={[
                { key: "markets", label: t("Markets"), color: SERIES(6), values: changes.map((c) => c.market) },
                { key: "rest", label: t("Everything else"), color: SERIES(0), values: changes.map((c) => c.rest) },
              ]}
              label={t("How much net worth grew or shrank each month")}
              format={fmt}
              height={200}
            />
            <Legend
              items={[
                { label: t("Markets"), color: SERIES(6) },
                { label: t("Everything else"), color: SERIES(0) },
              ]}
            />
          </>
        ) : (
          <>
            <ColumnChart selection={point}
              months={months}
              series={[
                {
                  key: "up",
                  label: t("Grew"),
                  color: "var(--diverging-positive)",
                  values: monthly.map((v) => Math.max(0, v)),
                },
                {
                  key: "down",
                  label: t("Shrank"),
                  color: "var(--diverging-negative)",
                  values: monthly.map((v) => Math.min(0, v)),
                },
              ]}
              label={t("How much net worth grew or shrank each month")}
              format={fmt}
              height={200}
            />
            <Legend
              items={[
                { label: t("Grew"), color: "var(--diverging-positive)" },
                { label: t("Shrank"), color: "var(--diverging-negative)" },
              ]}
            />
          </>
        )}
      </Panel>
      <Panel title={t("By account")}>
        <ReportTable>
          <table className="fixed" style={table.style}>
            {table.cols}
            <thead>
              <tr>
                <th>{t("Account")}{table.grip("label", "Account")}</th>
                <th className="num">
                  {formatDate(firstDay(month?.month ?? first.month))}
                  {table.grip("value", "amount")}
                </th>
                <th className="num">
                  {formatDate(lastDay(month?.month ?? last.month))}
                  {table.grip("value", "amount")}
                </th>
                <th className="num">{t("Change")}{table.grip("value", "amount")}</th>
                <th aria-hidden />
              </tr>
            </thead>
            <tbody>
              {shownAccounts.map((a) => {
                const start = (month ? prior?.accounts ?? data.openingAccounts : data.openingAccounts)?.[a.id] ?? first.accounts[a.id] ?? 0,
                  end = (month ?? last).accounts[a.id] ?? 0;
                return (
                  <tr key={a.id}>
                    <td>
                      {a.name}
                      {a.archived && <span className="muted">{` · ${t("closed")}`}</span>}
                      {!inNetWorth(a) && <span className="muted">{` · ${t("not in net worth")}`}</span>}
                    </td>
                    <td className="num">{money(start)}</td>
                    <td className="num">{money(end)}</td>
                    <td className={`num ${end - start < 0 ? "negative" : ""}`}>{money(end - start)}</td>
                    <td aria-hidden />
                  </tr>
                );
              })}
            </tbody>
            <tfoot>
              <tr>
                <th>{t("Net worth")}</th>
                <th className="num">{money(month ? startWorth : opening)}</th>
                <th className="num">{money((month ?? last).netWorth)}</th>
                <th className="num">{money(month ? month.netWorth - startWorth : change)}</th>
                <th aria-hidden />
              </tr>
            </tfoot>
          </table>
        </ReportTable>
      </Panel>
    </>
  );
}

/**
 * What you own and owe at the start and end of the range, with the ratios that matter: assets by
 * what the money is in, debts by account type and shown as amounts owed. An account with holdings
 * is spread over the kinds it holds, its cash and its accrued income, read with the report; what
 * it has borrowed from its broker is among the debts.
 * Accounts left out of net worth are listed apart, not in the totals.
 */
export function BalanceSheet({ scope }: { scope: Scope }) {
  const { budget, accounts } = scope;
  const included = budget.accounts.filter(a => inNetWorth(a) && (!accounts.size || accounts.has(a.id)));
  const includedIds = new Set(included.map(a => a.id));
  const holds = holdingAccounts(budget).some(a => includedIds.has(a.id));
  const accountIds = accounts.size ? [...accounts].filter(id => includedIds.has(id)) :
    included.length === budget.accounts.length ? [] : included.map(a => a.id);
  const portfolio = usePortfolio(budget, { from: scope.from, to: scope.to, accountIds }, holds);
  // While the holdings are read again after an edit, the last report and holdings that belong
  // together stay on the page (held), rather than every holding row folding into its account
  // and coming back. Only for the same months and accounts.
  const filterKey = JSON.stringify([scope.from, scope.to, accountIds]);
  const pair = useRef<{ key: string; data: Scope["data"]; portfolio: Portfolio } | null>(null);
  if (holds && portfolio.current && portfolio.data) pair.current = { key: filterKey, data: scope.data, portfolio: portfolio.data };
  const kept = holds && !portfolio.current && pair.current?.key === filterKey ? pair.current : null;
  if (holds && !kept && !portfolio.data && !portfolio.error) return <Placeholder height={320} />;
  return (
    <>
      <PageProgress active={holds && portfolio.slow} />
      {/* Reading them again failed: the last holdings stay, held, and it says so over them. */}
      {portfolio.error && (
        <p className="form-error" role="alert">
          {portfolio.error}{" "}
          <button className="link-button" onClick={portfolio.retry}>
            {t("Retry report")}
          </button>
        </p>
      )}
      {/* Holdings of the budget before an edit can't be used until they're read again. */}
      <Held when={!!kept || (holds && !portfolio.current && !portfolio.error)}>
        <BalanceStatement scope={kept ? { ...scope, data: kept.data } : scope}
          portfolio={kept ? kept.portfolio : holds && portfolio.current ? portfolio.data ?? null : null} refreshing={!!kept} />
      </Held>
    </>
  );
}

/** The balance sheet itself; without a `portfolio` every account is one row. */
/** A section lists this many holdings or more folded, with only the first few shown. */
const FOLD_AT = 9,
  FOLDED = 6;

export function BalanceStatement({ scope, portfolio, refreshing = false }: { scope: Scope; portfolio: Portfolio | null; refreshing?: boolean }) {
  const { data, budget, accounts } = scope;
  const first = data.months[0],
    last = data.months[data.months.length - 1];
  const sheet = balanceSheet(data, budget.accounts, accounts, portfolio);
  const holds = holdingAccounts(budget).length > 0;
  // A range that ends this month ends with what is held today: the holdings themselves are
  // listed in their sections, and cash at a broker by currency. Earlier ranges keep the accounts.
  const now = last.month === today().slice(0, 7);
  const held = now && portfolio ? heldLines(sheet, portfolio) : new Map<string, HeldLine[]>();
  const [unfolded, setUnfolded] = useState<Set<string>>(() => new Set());
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [groupBy, setGroupBy] = useState<"kind" | "account">("kind");
  const [picked, setPicked] = useState<string | null>(null);
  const [inspection, setInspection] = useState<{ key: string; id?: string } | null>(null);
  const toggleGroup = (section: string) => {
    const next = new Set(expanded);
    if (next.has(section)) next.delete(section); else next.add(section);
    setExpanded(next);
    setPicked(next.has(section) ? section : null);
  };
  const accountName = (id: string) => budget.accounts.find((a) => a.id === id)?.name ?? "";
  // Which account holds it is said only where there is more than one to tell apart.
  const several = (portfolio?.accounts.length ?? 0) > 1;
  const holdingTitle = (r: HeldLine) => r.holding.name || r.holding.symbol;
  const holdingLine = (r: HeldLine) =>
    [...aboutHolding(r.holding, budget.currency), several ? list(r.holding.accounts.map(accountName)) : ""].filter(Boolean).join(" · ");
  const cashOf = new Map((portfolio?.accounts ?? []).map((a) => [a.accountId, a.cash]));
  const subLine = (l: SheetLine) => (now && (l.part === "cash" || l.part === "margin") ? cashByCurrency(cashOf.get(l.a.id), budget.currency) : null);
  // What a row is called: an account, or the part of an investment account it is.
  const rowName = (l: SheetLine) =>
    l.part === "cash"
      ? t("Cash at {name}", { name: l.a.name })
      : l.part === "margin"
        ? t("Margin loan at {name}", { name: l.a.name })
        : l.part === "accrued"
          ? t("Accrued income at {name}", { name: l.a.name })
          : l.part === "rest"
            ? t("Since prices from {date}", { date: formatDate(l.asOf!) })
            : l.a.name;
  const about = (l: SheetLine) => `${l.part === "rest" ? ` · ${l.a.name}` : ""}${l.a.archived ? ` · ${t("closed")}` : ""}`;
  // The first column starts wide enough for its longest row, indent and padding included, so
  // two accounts' rows of one kind can be told apart; it can still be dragged to any width.
  const longest = Math.max(
    0,
    ...[...sheet.assets, ...sheet.debts].map((l) => textWidth(rowName(l) + about(l), 13)),
    ...[...held.values()].flat().map((r) => textWidth(holdingTitle(r), 13)),
  );
  const table = useReportColumns("balance", 4, Math.min(380, Math.max(170, Math.ceil(longest) + 56)));
  const totals = { assets: sheet.totals.assets.end, debts: sheet.totals.debts.end };
  const net = { start: sheet.totals.assets.start - sheet.totals.debts.start, end: totals.assets - totals.debts };
  const inSection = (ls: SheetLine[], section: string) => ls.filter((l) => l.section === section);
  const liquid = sectionTotal(inSection(sheet.assets, LIQUID)).end;
  const budgetCash = sum(sheet.assets.filter(l => l.section === LIQUID && l.a.kind === "cash" && l.part === "whole" && l.end > 0).map(l => l.end));
  const brokerCash = sum(sheet.assets.filter(l => l.part === "cash").map(l => l.end));
  const monthlySpending = data.spending / Math.max(1, data.months.length);
  const tracked = portfolio?.accounts.filter(x => budget.accounts.some(a => a.id === x.accountId && inNetWorth(a) && (!accounts.size || accounts.has(a.id)))) ?? [];
  const trackedPut = sum(tracked.map(x => x.put));
  const trackedGain = sum(tracked.map(x => x.gain));
  const trackedChange = trackedPut + trackedGain;
  const mixed = tracked.some(x => x.startParts && x.endParts && !!x.startParts.funds !== !!x.endParts.funds && x.startParts.byKind.some(k => ["Stocks", "Funds"].includes(k.key)));
  const equityChange = sum(tracked.map(x => {
    const amount = (parts: typeof x.startParts) => sum((parts?.byKind ?? []).filter(k => ["Stocks","Funds"].includes(k.key)).map(k => k.value));
    return amount(x.endParts) - amount(x.startParts);
  }));
  // The investments' change has a card where an account the Performance report follows is in net worth.
  const changed = !!sheet.investments && tracked.length > 0;
  // Under the investment change's rows: accounts first valued in the range (their value then
  // counts as money put in), and how far the statement's balances moved apart from it.
  const firstValued = tracked.filter((a) => a.joined >= firstDay(scope.from) && a.joined <= lastDay(scope.to));
  const investmentNote = [
    ...(firstValued.length
      ? [t("First valued in this period, with that value counted as money put in: {accounts}.", {
          accounts: list(firstValued.map((a) => `${accountName(a.accountId)} (${formatDate(a.joined)})`)),
        })]
      : []),
    ...(sheet.investments && sheet.investments.change !== trackedChange
      ? [t("In the statement their balances changed by {change}, a difference of {difference}.", {
          change: signed(sheet.investments.change),
          difference: signed(sheet.investments.change - trackedChange),
        })]
      : []),
  ];
  // Cash on hand, by where it is, and how many months of the budget's spending its own cash would cover.
  const otherCash = liquid - budgetCash - brokerCash;
  const months = monthlySpending > 0 && !scope.someCategories ? budgetCash / monthlySpending : 0;
  // One decimal under ten months ("2.4"), whole months up to ten years.
  const covered = months < 10 ? Math.round(months * 10) / 10 : Math.round(months);
  const cash = {
    rows: [
      { label: t("Budget cash"), value: money(budgetCash) },
      ...(holds || brokerCash !== 0 ? [{ label: t("Broker cash"), value: money(brokerCash) }] : []),
      ...(otherCash !== 0 ? [{ label: t("Other cash"), value: money(otherCash) }] : []),
    ],
    covers:
      budgetCash <= 0 || covered <= 0
        ? null
        : months > 120
          ? t("Budget cash covers more than 10 years of budget spending.")
          : tn(covered, "Budget cash covers {count} month of budget spending.", "Budget cash covers {count} months of budget spending.", {
              count: formatCount(covered),
            }),
  };
  const detail = portfolio?.holdings.find(h => h.key === inspection?.key);
  const position = detail && inspection?.id ? positionIn(detail, inspection.id, totals.assets) : detail;
  const assetLines = groupBy === "kind" ? sheet.assets : sheet.assets.map(l => ({...l,section:"account:" + l.a.id}));
  const order = groupBy === "kind" ? ASSET_SECTIONS : [...new Set(assetLines.map(l => l.section))];
  const groupName = (s: string) => s.startsWith("account:") ? accountName(s.slice(8)) : t(s);
  const sections = (order: string[], ls: SheetLine[]) =>
    order
      .map((section) => ({ key: section, label: groupName(section), value: sectionTotal(inSection(ls, section)).end, onSelect: () => toggleGroup(section) }))
      .filter((s) => s.value !== 0);
  const bars = sections(order, assetLines);
  const debtBars = sections(DEBT_SECTIONS, sheet.debts);
  const compact = !bars.length || !debtBars.length;
  const signedBars = bars.some(r => r.value < 0);
  const negative = Math.max(0, ...bars.map(r => -r.value));
  const scale = Math.max(1, Math.max(0, ...bars.map(r => r.value)) + negative);
  const debtScale = Math.max(1, ...debtBars.map(r => r.value));
  // A start that isn't known, and the change from it, are left empty: the row's share says what it is.
  const amount = (v: number | null) => (v === null ? "" : money(v));
  const cells = (start: number | null, end: number, of: number | null) => (
    <>
      <td className="num">{amount(start)}</td>
      <td className="num">{money(end)}</td>
      <td className={`num ${start !== null && end - start < 0 ? "negative" : ""}`}>{amount(start === null ? null : end - start)}</td>
      <td className="num">{of === null || of <= 0 ? "" : share(end, of)}</td>
      <td aria-hidden />
    </>
  );
  const row = (label: string, start: number, end: number, className: string) => (
    <tr className={className}>
      <td>{label}</td>
      {cells(start, end, null)}
    </tr>
  );
  const part = (title: string, order: string[], ls: SheetLine[], totalLabel: string, sums: { start: number; end: number }) => (
    <>
      <SectionRow title={title} columns={6} />
      {order
        .filter((section) => ls.some((l) => l.section === section))
        .map((section) => {
          const lines = inSection(ls, section);
          const total = sectionTotal(lines);
          const visible = expanded.has(section);
          const accountId = section.startsWith("account:") ? lines[0].a.id : undefined;
          if (accountId) total.start = (data.openingAccounts?.[accountId] ?? 0) + (data.openingMargin?.[accountId] ?? 0);
          // Today's holdings stand in for the accounts' lines of their kind; the rest stay.
          const holdings = accountId ? [...held.values()].flat().flatMap(r => {
            const holding = positionIn(r.holding, accountId, totals.assets);
            return holding ? [{...r,holding}] : [];
          }) : held.get(section) ?? [];
          const folds = holdings.length >= FOLD_AT;
          const open = !folds || unfolded.has(section);
          const toggle = () =>
            setUnfolded((was) => {
              const next = new Set(was);
              if (next.has(section)) next.delete(section);
              else next.add(section);
              return next;
            });
          return [
            <tr key={section} className="group-line" data-picked={picked === section}>
              <td><button className="link-button sheet-section" aria-expanded={visible} onClick={() => toggleGroup(section)}><ChevronRight size={14} aria-hidden />{groupName(section)}</button>
              <span className={compact ? "section-bar" : "section-bar narrow"} aria-hidden="true">
                {ls !== sheet.debts && signedBars && <span className="report-zero-axis" style={{left: negative / scale * 100 + "%"}} />}
                <i style={{marginLeft:ls === sheet.debts ? 0 : (negative + Math.min(0,total.end)) / scale * 100 + "%", width:Math.abs(total.end) / (ls === sheet.debts ? debtScale : scale) * 100 + "%", background:total.end < 0 ? "var(--negative)" : ls === sheet.debts ? SERIES(1) : SERIES(0)}} />
              </span></td>
              {cells(total.start, total.end, sums.end)}
            </tr>,
            ...(!visible ? [] : open ? holdings : holdings.slice(0, FOLDED)).map((r) => (
              <tr key={r.key} className="child-line sheet-child">
                <td title={[holdingTitle(r), holdingLine(r)].filter(Boolean).join(" · ")}>
                  <button className="link-button cell-link" onClick={() => setInspection({key:r.holding.key,id:accountId})}>{holdingTitle(r)}</button>
                  {holdingLine(r) && <small className="sub-line">{holdingLine(r)}</small>}
                </td>
                {cells(null, r.holding.value, sums.end)}
              </tr>
            )),
            ...(visible && folds
              ? [
                  <tr key={`${section}:fold`} className="child-line fold-line">
                    <td colSpan={6}>
                      <button className="link-button" onClick={toggle}>
                        {open ? t("Show fewer") : t("Show all {count}", { count: holdings.length })}
                      </button>
                    </td>
                  </tr>,
                ]
              : []),
            ...lines
              .filter((l) => visible && (!holdings.length || l.part !== "kind" || (accountId && !held.has(sheet.assets.find(x => x.key === l.key)!.section))))
              .map((l) => (
                <tr key={l.key} className="child-line sheet-child">
                  <td title={rowName(l) + about(l)}>
                    {/* A loan's own row opens its register; group headings, totals, margin and parts of an account don't. */}
                    {ls === sheet.debts && l.part === "whole" && scope.onOpenAccount && isLoanType(accountType(l.a, -1)) ? (
                      <button className="link-button cell-link" title={t("Open in register")} onClick={() => scope.onOpenAccount!(l.a.id)}>{rowName(l)}</button>
                    ) : accountId && l.part === "kind" ? t(sheet.assets.find(x => x.key === l.key)!.section) : rowName(l)}
                    {about(l) && <span className="muted">{about(l)}</span>}
                    {subLine(l) && <small className="sub-line">{subLine(l)}</small>}
                  </td>
                  {cells(l.start, l.end, sums.end)}
                </tr>
              )),
          ];
        })}
      {!ls.length && (
        <tr>
          <td className="muted" colSpan={6}>
            {t("None")}
          </td>
        </tr>
      )}
      {row(totalLabel, sums.start, sums.end, "total-row")}
    </>
  );
  const named = (some: Account[]) => list(some.map((a) => a.name));
  return (
    <>
      {/* Net worth leads; what is owed says what share of what is owned it is, as on Net worth. */}
      <Tiles
        items={[
          {
            label: t("Net worth"),
            value: fmt(net.end),
            tone: net.end < 0 ? "negative" : undefined,
            note: t("{amount} in this period", { amount: signed(net.end - net.start) }),
          },
          { label: t("Total assets"), value: fmt(totals.assets) },
          {
            label: t("Total liabilities"),
            value: fmt(totals.debts),
            note: totals.assets > 0 ? t("{share} of assets", { share: share(totals.debts, totals.assets) }) : undefined,
          },
        ]}
      />
      {position && <HoldingDetails h={position} budget={budget} portfolio={portfolio ?? undefined} denominator={totals.assets} basis={t("Total assets")} close={() => setInspection(null)} onOpenAccount={scope.onOpenAccount} />}
      {inspection && !position && !refreshing && (
        <p role="status" className="help">
          {t("Not among current holdings")}{" "}
          <button className="link-button" onClick={() => setInspection(null)}>{t("Close")}</button>
        </p>
      )}
      <div className="report-points">
        <Tabs<"kind" | "account"> label={t("What you own")} value={groupBy} onChange={v => {setGroupBy(v);setPicked(null);}}
          tabs={[{id:"kind",label:t("Asset class")},{id:"account",label:t("Account")}]} />
        {picked && <button className="link-button" onClick={e => e.currentTarget.closest(".report-body")?.querySelector<HTMLButtonElement>('tr[data-picked="true"] button')?.focus()}>{t("View rows")}</button>}
      </div>
      {!compact && <div className="report-pair sheet-charts">
        <Panel title={t("What you own")} aside={<strong>{fmt(totals.assets)}</strong>}>
          {bars.length > 0 ? (
            <BarList
              selected={picked} signed={signedBars} rows={bars.map((s) => ({ ...s, detail: signedBars ? "" : share(s.value, totals.assets) }))}
              color={SERIES(0)}
              format={fmt}
              label={t("Assets by type")}
            />
          ) : (
            <p className="empty-state compact">{t("No assets.")}</p>
          )}
        </Panel>
        <Panel title={t("What you owe")} aside={<strong>{fmt(totals.debts)}</strong>}>
          {totals.debts > 0 ? (
            <BarList
              selected={picked} rows={debtBars.map((s) => ({ ...s, detail: share(s.value, totals.debts) }))}
              color={SERIES(1)}
              format={fmt}
              label={t("Liabilities by type")}
            />
          ) : (
            <p className="empty-state compact">{t("Nothing owed.")}</p>
          )}
        </Panel>
      </div>}
      <Panel
        title={t("Statement")}
        aside={
          <span className="muted">
            {t("Net worth on {date}: {amount}", { date: formatDate(lastDay(last.month)), amount: fmt(net.end) })}
          </span>
        }
      >
        <ReportTable wide>
          <table className="fixed" style={table.style}>
            {table.cols}
            <thead>
              <tr>
                <th>{t("Account")}{table.grip("label", "Account")}</th>
                <th className="num">
                  {formatDate(firstDay(first.month))}
                  {table.grip("value", "amount")}
                </th>
                <th className="num">
                  {formatDate(lastDay(last.month))}
                  {table.grip("value", "amount")}
                </th>
                <th className="num">{t("Change")}{table.grip("value", "amount")}</th>
                <th className="num">{t("Share")}{table.grip("value", "amount")}</th>
                <th aria-hidden />
              </tr>
            </thead>
            <tbody>
              {part(t("Assets"), order, assetLines, t("Total assets"), sheet.totals.assets)}
              {part(t("Liabilities (owed)"), DEBT_SECTIONS, sheet.debts, t("Total liabilities"), sheet.totals.debts)}
              {row(t("Net worth"), net.start, net.end, "net-row")}
              {sheet.apart.length > 0 && (
                <>
                  <SectionRow title={t("Not counted in net worth")} columns={6} />
                  {/* Under their own heading, not a group's: rows of their own. */}
                  {sheet.apart.map((l) => (
                    <tr key={l.a.id}>
                      <td>
                        {l.a.name} <span className="muted">· {t(l.section).toLowerCase()}</span>
                      </td>
                      <td className="num">{money(l.start)}</td>
                      <td className="num">{money(l.end)}</td>
                      <td className="num">{money(l.end - l.start)}</td>
                      <td className="num" />
                      <td aria-hidden />
                    </tr>
                  ))}
                </>
              )}
            </tbody>
          </table>
        </ReportTable>
        <p className="help">
          {t("Balances at the start of {start} and the end of {end}. Set an account's type, or leave it out of net worth, in its settings.", {
            start: monthName(first.month),
            end: monthName(last.month),
          })}
          {sheet.crossed &&
            ` ${t("Accounts below zero count as owed and loans or cards above zero as owned, whatever their type.")}`}
        </p>
        {sheet.startUnknown.length > 0 && (
          <p className="help">
            {t("Start and change not shown by type, because what was held then isn't kept: {names}.", { names: named(sheet.startUnknown) })}
          </p>
        )}
        {sheet.unsplit.length > 0 && (
          <p className="help">
            {t("Not broken down, because what was held then isn't kept: {names}.", { names: named(sheet.unsplit) })}
          </p>
        )}
        {/* Where an account's holdings are split by kind at one end only, what stocks and funds did together. */}
        {mixed && !sheet.startUnknown.length && !sheet.unsplit.length && (
          <p className="help">
            {equityChange < 0
              ? t("Stocks and funds together fell {amount}", { amount: money(-equityChange) })
              : equityChange > 0
                ? t("Stocks and funds together rose {amount}", { amount: money(equityChange) })
                : [t("Stocks"), t("Funds"), money(0)].join(" · ")}
          </p>
        )}
      </Panel>
      {(changed || cash.rows.length > 0) && (
        <div className="report-pair">
          {changed && (
            <Panel title={t("Investment change")} aside={<strong className={toned(trackedChange)}>{signed(trackedChange)}</strong>}>
              {/* In the Performance report's words, which "View performance" opens on. */}
              <FigureRows
                label={t("Investment change")}
                rows={[
                  { label: t("Start"), value: money(sum(tracked.map((x) => x.start))) },
                  { label: t("Money put in"), value: signed(trackedPut) },
                  { label: t("Gain"), value: signed(trackedGain), tone: toned(trackedGain) },
                ]}
                total={{ label: t("End"), value: money(sum(tracked.map((x) => x.end))) }}
              />
              {investmentNote.length > 0 && <p className="help report-note">{investmentNote.join(" ")}</p>}
              <p className="report-note">
                <PerformanceLink scope={scope} origin={t("From Balance sheet")} />
              </p>
            </Panel>
          )}
          {cash.rows.length > 0 && (
            <Panel title={t("Cash")} aside={<strong>{fmt(liquid)}</strong>}>
              <FigureRows label={t("Cash")} rows={cash.rows} />
              {cash.covers && <p className="help report-note">{cash.covers}</p>}
            </Panel>
          )}
        </div>
      )}
    </>
  );
}

/** Each account's balance at the end of every month, a few at a time. */
export function Balances({ scope }: { scope: Scope }) {
  const { data, budget, accounts } = scope;
  const months = data.months.map((m) => m.month);
  const last = data.months[data.months.length - 1];
  const eligible = budget.accounts.filter(
    (a) =>
      (!accounts.size || accounts.has(a.id)) &&
      a.id in last.accounts &&
      (!a.archived || data.months.some((m) => m.accounts[a.id])),
  );
  // Colours follow the account: each one keeps the colour it got when it was added to the chart.
  const [chosen, setChosen] = useState<Map<string, number>>(() => {
    const biggest = [...eligible]
      .sort((a, b) => Math.abs(last.accounts[b.id] ?? 0) - Math.abs(last.accounts[a.id] ?? 0))
      .slice(0, 5);
    return new Map(eligible.filter((a) => biggest.includes(a)).map((a, i) => [a.id, i]));
  });
  const shown = eligible.filter((a) => chosen.has(a.id));
  const toggle = (id: string) =>
    setChosen((c) => {
      const next = new Map(c);
      if (next.has(id)) next.delete(id);
      else {
        const used = new Set(shown.map((a) => next.get(a.id)));
        const slot = [0, 1, 2, 3, 4, 5, 6, 7].find((s) => !used.has(s));
        if (slot === undefined) return c;
        next.set(id, slot);
      }
      return next;
    });
  const values = (id: string) => data.months.map((m) => m.accounts[id] ?? 0);
  const stats = eligible.map((a) => {
    const v = values(a.id);
    const start = data.openingAccounts?.[a.id] ?? v[0];
    return { a, start, end: v[v.length - 1], low: Math.min(...v), high: Math.max(...v) };
  });
  const mover = [...stats].sort((x, y) => Math.abs(y.end - y.start) - Math.abs(x.end - x.start))[0];
  const table = useReportColumns("balances", 5);
  return (
    <>
      <Tiles
        items={[
          {
            label: t("On the chart"),
            value: t("{count} of {total}", { count: shown.length, total: eligible.length }),
            note: t("up to {count} at a time", { count: 8 }),
          },
          { label: t("Their balance now"), value: fmt(sum(shown.map((a) => last.accounts[a.id] ?? 0))) },
          {
            label: t("Biggest change"),
            value: mover ? mover.a.name : "—",
            note: mover
              ? t("{amount} since {month} began", { amount: signed(mover.end - mover.start), month: monthName(months[0]) })
              : undefined,
          },
        ]}
      />
      <Panel title={t("Balances at the end of each month")}>
        <div className="account-chips" role="group" aria-label={t("Accounts on the chart")}>
          {eligible.map((a) => {
            const on = chosen.has(a.id);
            return (
              <button
                key={a.id}
                className={`chip-toggle${on ? " on" : ""}`}
                aria-pressed={on}
                disabled={!on && shown.length >= 8}
                onClick={() => toggle(a.id)}
              >
                <i className="key-box" style={{ background: on ? SERIES(chosen.get(a.id)!) : "transparent" }} />
                {a.name}
              </button>
            );
          })}
        </div>
        {shown.length ? (
          <>
            <LinesChart
              keys={months}
              series={shown.map((a) => ({
                key: a.id,
                label: a.name,
                color: SERIES(chosen.get(a.id)!),
                values: values(a.id),
              }))}
              label={t("Balance of each chosen account at the end of each month")}
              format={fmt}
              height={280}
            />
            <Legend items={shown.map((a) => ({ label: a.name, color: SERIES(chosen.get(a.id)!), line: true }))} />
          </>
        ) : (
          <p className="empty-state compact">{t("Choose accounts above to chart them.")}</p>
        )}
      </Panel>
      <Panel title={t("All accounts")}>
        <ReportTable>
          <table className="fixed" style={table.style}>
            {table.cols}
            <thead>
              <tr>
                <th>{t("Account")}{table.grip("label", "Account")}</th>
                <th className="num">{t("Start")}{table.grip("value", "amount")}</th>
                <th className="num">{t("End")}{table.grip("value", "amount")}</th>
                <th className="num">{t("Change")}{table.grip("value", "amount")}</th>
                <th className="num">{t("Lowest")}{table.grip("value", "amount")}</th>
                <th className="num">{t("Highest")}{table.grip("value", "amount")}</th>
                <th aria-hidden />
              </tr>
            </thead>
            <tbody>
              {stats.map((s) => (
                <tr key={s.a.id}>
                  <td>
                    {s.a.name}
                    {s.a.archived && <span className="muted">{` · ${t("closed")}`}</span>}
                  </td>
                  <td className="num">{money(s.start)}</td>
                  <td className="num">{money(s.end)}</td>
                  <td className={`num${s.end - s.start < 0 ? " negative" : ""}`}>{money(s.end - s.start)}</td>
                  <td className="num">{money(s.low)}</td>
                  <td className="num">{money(s.high)}</td>
                  <td aria-hidden />
                </tr>
              ))}
            </tbody>
          </table>
        </ReportTable>
        <p className="help">{t("Month-end balances; lowest and highest are among those.")}</p>
      </Panel>
    </>
  );
}

export function AgeOfMoney({ scope }: { scope: Scope }) {
  const { data } = scope;
  const months = data.months.map((m) => m.month);
  const values = months.map((m) => data.ageOfMoneyByMonth?.[m] ?? null);
  const point = usePoint(months);
  const known = values.filter((v): v is number => v !== null);
  const firstKnown = known[0];
  const table = useReportColumns("age", 1);
  const days = (v: number | null | undefined) =>
    v === null || v === undefined ? "—" : tn(v, "{count} day", "{count} days");
  const change = known.length > 1 ? known[known.length - 1] - firstKnown : 0;
  return (
    <>
      <Tiles
        items={[
          { label: t("Cash age"), value: days(data.ageOfMoney) },
          {
            label: t("Change"),
            value:
              known.length > 1
                ? tn(Math.abs(change), "{change} days", "{change} days", { change: `${change >= 0 ? "+" : ""}${change}` })
                : "—",
            tone: known.length > 1 ? (known[known.length - 1] >= firstKnown ? "positive" : "negative") : undefined,
            note: known.length > 1 ? t("over these months") : undefined,
          },
          { label: t("Highest"), value: known.length ? days(Math.max(...known)) : "—" },
          { label: t("Lowest"), value: known.length ? days(Math.min(...known)) : "—" },
        ]}
      />
      <Panel title={t("Cash age at the end of each month")}>
        <PointControls point={point}>{days(values[point.index])}{(() => {
          // The change from the month before, as the tile above writes its own: "+3 days".
          const now = values[point.index], before = values[point.index - 1];
          if (now == null || before == null) return null;
          const step = now - before;
          return ` · ${t("Change")} ${tn(Math.abs(step), "{change} days", "{change} days", { change: `${step >= 0 ? "+" : ""}${step}` })}`;
        })()}</PointControls>
        <LineChart selection={point}
          months={months}
          values={values}
          color={SERIES(0)}
          label={t("Cash age at the end of each month, in days")}
          seriesLabel={t("Cash age")}
          format={(v) => tn(v, "{count} days", "{count} days")}
          axisFormat={(v) => t("{count}d", { count: v })}
        />
        <p className="help">
          {t("How long money sits in your cash accounts before you spend it: the average age of the last ten cash outflows, first in, first out, to the nearest day. Until there are ten, the missing ones count as zero days. It is an estimate when opening balances have no known dates.")}
        </p>
        <ReportTable>
          <table className="fixed" style={table.style}>
            {table.cols}
            <thead>
              <tr>
                <th>{t("Month")}{table.grip("label", "Month")}</th>
                <th className="num">{t("Days")}{table.grip("value", "Days")}</th>
                <th aria-hidden />
              </tr>
            </thead>
            <tbody>
              {months.map((m, i) => (
                <tr key={m} data-picked={point.selected === m}>
                  <td><button className="link-button" onClick={() => point.onSelect(m)}>{monthName(m, "short")}</button></td>
                  <td className="num">{values[i] ?? "—"}</td>
                  <td aria-hidden />
                </tr>
              ))}
            </tbody>
          </table>
        </ReportTable>
      </Panel>
    </>
  );
}
