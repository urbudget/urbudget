import type { ReactNode } from "react";
import { ColumnChart, Legend } from "../charts/Charts";
import { certificateStanding, savingsRate, stepText, useDepositReport, useSavingsReport, yieldText, type DepositReport, type SavingsReport } from "../deposits";
import { formatDate, money, monthName } from "../format";
import { formatCount, t, tc } from "../i18n";
import { Goal } from "../TermDeposits";
import type { Budget, Portfolio } from "../types";
import { Held, PageProgress, Steady, type PageData } from "../ui";
import { usePoint, PointControls } from "./Inspection";
import { usePortfolio } from "./portfolio";
import { FigureRows, Panel, ReportRoom, ReportTable, SERIES, Tiles, fmt, signed, toned } from "./shared";
import "../term-deposits.css";

type Props = { budget: Budget; filter: { from: string; to: string; accountIds: string[] }; onOpenAccount?: (id: string) => void };
const range = (r: { from: string; to: string }) => (r.from === r.to ? monthName(r.from) : `${monthName(r.from, "short")} – ${monthName(r.to, "short")}`);

const AccountLink = ({ id, name, open }: { id: string; name: string; open: Props["onOpenAccount"] }) =>
  open ? <button className="link-button cell-link" onClick={() => open(id)}>{name}</button> : <>{name}</>;

function Report<T>({ page, view, children }: { page: PageData<T>; view: string; children: (data: T) => ReactNode }) {
  if (page.error) return <p className="form-error" role="alert">{page.error} <button className="link-button" onClick={page.reload}>{t("Retry report")}</button></p>;
  return (
    <Steady waiting={!page.data} room={<ReportRoom view={view} />}>
      {page.data && <><PageProgress active={page.slow && !page.current} /><Held when={!page.current}><div className="report-body">{children(page.data)}</div></Held></>}
    </Steady>
  );
}

/** Savings and certificates together: what there is today, how it grew, what it earned and what's coming. */
export function SavingsDeposits({ budget, filter, onOpenAccount }: Props) {
  const page = useSavingsReport(budget, filter);
  return <Report page={page} view="savingsDeposits">{(r) => <SavingsBody budget={budget} r={r} onOpenAccount={onOpenAccount} />}</Report>;
}

function SavingsBody({ budget, r, onOpenAccount }: { budget: Budget; r: SavingsReport; onOpenAccount: Props["onOpenAccount"] }) {
  const { combined, savings, deposits, balancesOnly } = r;
  const point = usePoint(r.months.map((m) => m.month));
  const month = r.months[point.index];
  const both = r.accounts.length > 0 && deposits.allocation.length > 0;
  // Two series take the first two colours; one alone takes the first, as every chart's does.
  const deposited = SERIES(r.accounts.length ? 1 : 0);
  const balances = [
    ...(r.accounts.length ? [{ key: "savings", label: tc("report", "Savings"), color: SERIES(0), values: r.months.map((m) => m.liquid) }] : []),
    ...(deposits.allocation.length ? [{ key: "deposits", label: t("Term deposits"), color: deposited, values: r.months.map((m) => m.locked) }] : []),
  ];
  const earnings = [
    ...(r.accounts.length ? [{ key: "interest", label: tc("savings", "Interest"), color: SERIES(0), values: r.months.map((m) => m.interest) }] : []),
    ...(deposits.allocation.length ? [{ key: "profit", label: t("Deposit profit"), color: deposited, values: r.months.map((m) => m.depositGain) }] : []),
  ];
  return (
    <>
      <Tiles items={[
        { label: t("Total Balance"), value: fmt(combined.balance), note: t("Today") },
        ...(both ? [{ label: tc("report", "Savings"), value: fmt(combined.liquid), note: t("On budget") }] : []),
        ...(deposits.allocation.length ? [{ label: t("Term deposits"), value: fmt(combined.depositBalance), note: combined.unallocated ? t("{amount} isn't in a certificate", { amount: money(combined.unallocated) })
          : combined.onBudgetPrincipal && combined.offBudgetPrincipal ? t("{amount} on budget", { amount: money(combined.onBudgetPrincipal) }) : combined.onBudgetPrincipal ? t("On budget") : t("Off budget") }] : []),
        ...(balancesOnly ? [] : [{ label: t("Net Earnings"), value: signed(combined.netEarnings), tone: toned(combined.netEarnings), note: both ? `${tc("savings", "Interest")} ${money(savings.earned)} · ${t("Deposit profit")} ${money(deposits.totals.gain)}` : range(r) }]),
        { label: t("Change"), value: signed(combined.growth), tone: toned(combined.growth), note: range(r) },
      ]} />
      <Panel title={t("Balance by Month")}>
        <PointControls point={point}>{month && <>{both && <>{tc("report", "Savings")} {money(month.liquid)} · {t("Term deposits")} {money(month.locked)} · </>}{t("Total")} {money(month.combined)}</>}</PointControls>
        <ColumnChart selection={point} months={r.months.map((m) => m.month)} series={balances} label={t("Balance by Month")} format={fmt} total={both} />
        {both && <Legend items={balances} />}
      </Panel>
      {!balancesOnly && r.months.some((m) => m.netEarnings) && (
        <Panel title={t("Earnings by Month")}>
          <ColumnChart selection={point} months={r.months.map((m) => m.month)} series={earnings} label={t("Earnings by Month")} format={fmt} height={190} total={both} />
          {both && <Legend items={earnings} />}
        </Panel>
      )}
      {r.accounts.length > 0 && (
        <Panel title={t("Savings Accounts")}>
          <ReportTable wide>
            <table>
              <thead><tr><th>{t("Account")}</th>{!balancesOnly && <th className="num">{tc("savings", "Rate")}</th>}<th className="num">{t("Balance")}</th><th className="num">{t("Average Balance")}</th>{!balancesOnly && <><th className="num">{tc("savings", "Interest")}</th><th className="num">{t("Yield")}</th></>}<th className="num">{t("Change")}</th></tr></thead>
              <tbody>
                {r.accounts.map((a) => (
                  <tr key={a.accountId}>
                    <td><AccountLink id={a.accountId} name={a.name} open={onOpenAccount} />{a.archived && <span className="muted">{` · ${t("closed")}`}</span>}</td>
                    {!balancesOnly && <td className="num">{a.current ? savingsRate(a.current.ratePpm) : "—"}</td>}
                    <td className="num">{money(a.balance)}</td>
                    <td className="num">{money(a.average)}</td>
                    {!balancesOnly && <><td className={`num ${toned(a.earned) ?? ""}`}>{money(a.earned)}</td>
                    <td className="num">{yieldText(a.yieldPercent)}</td></>}
                    <td className={`num ${toned(a.growth) ?? ""}`}>{signed(a.growth)}</td>
                  </tr>
                ))}
              </tbody>
              {r.accounts.length > 1 && (
                <tfoot>
                  <tr><th scope="row">{t("Total")}</th>{!balancesOnly && <th className="num" />}<th className="num">{money(savings.balance)}</th><th className="num">{money(savings.average)}</th>{!balancesOnly && <><th className="num">{money(savings.earned)}</th><th className="num">{yieldText(savings.yieldPercent)}</th></>}<th className="num">{signed(savings.growth)}</th></tr>
                </tfoot>
              )}
            </table>
          </ReportTable>
        </Panel>
      )}
      <CertificatesPanel r={deposits} onOpenAccount={onOpenAccount} />
      <div className="report-pair">
        {r.goals.length > 0 && <Panel title={t("Savings Goals")}><ul className="savings-goals">{r.goals.map((g) => <Goal key={g.accountId + g.categoryId} g={g} />)}</ul></Panel>}
        {r.estimates.length > 0 && (
          <Panel title={t("Expected Interest")} aside={`${t("Next 12 months")} ${fmt(combined.projectedInterest)}`}>
            <FigureRows label={t("Expected Interest")} rows={r.estimates.slice(0, 6).map((e) => ({
              label: `${formatDate(e.date)} · ${budget.accounts.find((a) => a.id === e.accountId)?.name ?? ""}`, value: money(e.amount),
            }))} />
            <p className="help">{r.incomplete ? t("Forecast incomplete") : t("An estimate from the rate and what's scheduled. Nothing is recorded until the bank pays.")}</p>
          </Panel>
        )}
      </div>
    </>
  );
}

/** Investments › Term deposits: the certificates alone. */
export function DepositsReport({ budget, filter, onOpenAccount }: Props) {
  const page = useDepositReport(budget, filter);
  return (
    <Report page={page} view="deposits">
      {(r) => <DepositsBody r={r} onOpenAccount={onOpenAccount} />}
    </Report>
  );
}

function DepositsBody({ r, onOpenAccount }: { r: DepositReport; onOpenAccount: Props["onOpenAccount"] }) {
  const { totals } = r;
  const months = r.months.map((m) => m.month);
  return (
    <>
      <Tiles items={[
        { label: t("Term deposits"), value: fmt(totals.balance), note: t("Today") },
        { label: t("Net Earnings"), value: signed(totals.gain), tone: toned(totals.gain), note: range(r) },
        { label: t("New certificates"), value: fmt(totals.placed) },
        { label: t("Principal Returned"), value: fmt(totals.returned) },
      ]} />
      <Panel title={t("Balance by Month")}>
        {r.months.some((m) => m.balance) ? (
          <ColumnChart months={months} series={[{ key: "balance", label: t("Term deposits"), color: SERIES(0), values: r.months.map((m) => m.balance) }]} label={t("Balance by Month")} format={fmt} total={false} />
        ) : (
          <p className="empty-state compact">{t("No certificates open")}</p>
        )}
      </Panel>
      <CertificatesPanel r={r} onOpenAccount={onOpenAccount} />
      {r.activity.length > 0 && (
        <Panel title={t("Activity")}>
          <ReportTable wide>
            <table>
              <thead><tr><th>{t("Date")}</th><th>{t("Certificate")}</th><th>{t("Activity")}</th><th className="num">{t("Amount")}</th><th className="num">{t("Profit")}</th><th className="num">{t("Fees")}</th></tr></thead>
              <tbody>
                {r.activity.map((x, i) => (
                  <tr key={i}>
                    <td>{formatDate(x.date)}</td><td>{x.name}</td>
                    <td>{stepText(x.mode)}{x.receivingAccount && x.mode !== "renewAll" && <span className="muted">{` · ${x.receivingAccount}`}</span>}</td>
                    <td className="num">{x.principal ? money(x.principal) : "—"}</td><td className="num">{x.profit ? money(x.profit) : "—"}</td><td className="num">{x.fee ? money(x.fee) : "—"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </ReportTable>
        </Panel>
      )}
    </>
  );
}

function CertificatesPanel({ r, onOpenAccount }: { r: DepositReport; onOpenAccount: Props["onOpenAccount"] }) {
  const active = r.certificates.filter((c) => !c.closed);
  if (!active.length) return null;
  const profit = active.reduce((n, c) => n + (c.estimatedProfit ?? 0), 0);
  return (
    <Panel title={t("Certificates")}>
      <ReportTable wide>
        <table className="certificates-table">
          <thead><tr><th>{t("Certificate")}</th><th>{t("Account")}</th><th>{t("Matures")}</th><th className="num">{tc("savings", "Rate")}</th><th className="num">{tc("money", "Locked")}</th><th className="num">{t("Expected Profit")}</th></tr></thead>
          <tbody>
            {active.map((c) => (
              <tr key={c.id}>
                <td>{c.name}</td>
                <td><AccountLink id={c.accountId} name={c.bank} open={onOpenAccount} /></td>
                <td>{formatDate(c.maturity)} <span className={c.next?.due ? "warning-text" : "muted"}>· {certificateStanding(c)}</span></td>
                <td className="num">{c.ratePpm ? savingsRate(c.ratePpm) : "—"}</td>
                <td className="num">{money(c.outstanding)}</td>
                <td className="num">{c.estimatedProfit === null ? "—" : money(c.estimatedProfit)}</td>
              </tr>
            ))}
          </tbody>
          {active.length > 1 && <tfoot><tr><th scope="row">{t("Total")}</th><th /><th /><th className="num" /><th className="num">{money(r.totals.principal)}</th><th className="num">{money(profit)}</th></tr></tfoot>}
        </table>
      </ReportTable>
    </Panel>
  );
}

/** After an investment report's own figures, which cover brokerage accounts: what each bank's certificates come to. */
export function DepositsPart({ budget, filter, view, onOpenAccount }: Props & { view: string }) {
  const { data } = usePortfolio(budget, filter);
  const deposits: Portfolio["termDeposits"] = data?.termDeposits;
  if (!deposits) return null;
  const { totals, combined, allocation } = deposits;
  // Allocation is of today; the others are of the months chosen.
  const earned = view !== "allocation";
  return (
    <div className="report-body">
      <Panel title={t("Term deposits")}>
        <ReportTable wide>
          <table>
            <thead><tr><th>{t("Account")}</th><th className="num">{t("Certificates")}</th>{earned && <th className="num">{t("Net Earnings")}</th>}<th className="num">{t("Balance")}</th></tr></thead>
            <tbody>
              {allocation.map((a) => (
                <tr key={a.accountId}>
                  <td><AccountLink id={a.accountId} name={a.name} open={onOpenAccount} /></td>
                  <td className="num">{formatCount(a.certificates)}</td>
                  {earned && <td className={`num ${toned(a.gain) ?? ""}`}>{signed(a.gain)}</td>}
                  <td className="num">{money(a.balance)}</td>
                </tr>
              ))}
            </tbody>
            {allocation.length > 1 && (
              <tfoot><tr><th scope="row">{t("Total")}</th><th className="num">{formatCount(allocation.reduce((n, a) => n + a.certificates, 0))}</th>{earned && <th className="num">{signed(totals.gain)}</th>}<th className="num">{money(totals.balance)}</th></tr></tfoot>
            )}
          </table>
        </ReportTable>
        {combined.brokerAccounts > 0 && <p className="help">{t("The rest of this report covers investment accounts only.")}</p>}
      </Panel>
    </div>
  );
}
