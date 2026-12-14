import { useState, type ReactNode } from "react";
import { formatDate, money, monthName, percent } from "../format";
import { Modal } from "../forms";
import { inCurrency, whatItIs } from "../holdings";
import { t } from "../i18n";
import type { Budget, Portfolio, PortfolioHolding } from "../types";
import { share, signed } from "./shared";
import type { PointSelection } from "../charts/Charts";

/** A key inside the result never changes the requested period. */
export function usePoint(keys: string[], initial?: string, scope = "") {
  const signature = JSON.stringify([scope, keys]);
  const [pin, set] = useState({ signature, key: initial ?? null as string | null });
  const selected = pin.signature === signature && pin.key && keys.includes(pin.key) ? pin.key : null;
  const onSelect = (key: string | null) => set({ signature, key });
  return { selected, onSelect, keys, index: selected ? keys.indexOf(selected) : -1 };
}

export function PointControls({ point, children, daily = false }: {
  point: PointSelection & { keys: string[]; index: number }; children?: ReactNode; daily?: boolean;
}) {
  const { keys, selected, index, onSelect } = point;
  if (!keys.length) return null;
  return <div className="report-points" onKeyDown={(e) => { if (e.key === "Escape") onSelect(null); }}>
    <button className="secondary" disabled={index === 0} aria-label={t("Previous")} onClick={() => onSelect(keys[index < 0 ? keys.length - 1 : index - 1])}>‹</button>
    <select aria-label={daily ? t("Date") : t("Month")} value={selected ?? ""} onChange={e => onSelect(e.target.value || null)}>
      <option value="">{t("Whole range")}</option>
      {keys.map(key => <option key={key} value={key}>{daily ? formatDate(key) : monthName(key)}</option>)}
    </select>
    <button className="secondary" disabled={index === keys.length - 1} aria-label={t("Next")} onClick={() => onSelect(keys[index + 1])}>›</button>
    <span role="status">{selected && children}</span>
    {selected && <button className="link-button" onClick={() => onSelect(null)}>{t("Whole range")}</button>}
  </div>;
}

export function positionIn(h: PortfolioHolding, accountId: string, total: number): PortfolioHolding | null {
  const rows = h.byAccount?.filter(x => x.accountId === accountId);
  if (!rows?.length) return h.accounts.length === 1 && h.accounts[0] === accountId ? h : null;
  const value = rows.reduce((v,r) => v + r.value, 0);
  const cost = rows.every(r => r.cost != null) ? rows.reduce((v,r) => v + r.cost!, 0) : null;
  const gain = cost != null && rows.every(r => r.gain != null) ? rows.reduce((v,r) => v + r.gain!, 0) : null;
  return { ...h, value, cost, gain, byAccount: rows, accounts: [accountId], amount: rows.length === 1 ? rows[0].amount : null,
    currency: rows[0].currency, rate: cost && gain != null ? gain / Math.abs(cost) : null, share: total > 0 ? value / total : 0 };
}

export function HoldingDetails({ h, budget, portfolio, basis, denominator, close, onOpenAccount, month }: {
  h: PortfolioHolding; budget: Budget; portfolio?: Portfolio; basis: string; denominator: number;
  close: () => void; onOpenAccount?: (id: string) => void; month?: string | null;
}) {
  const name = (id: string) => budget.accounts.find(a => a.id === id)?.name ?? id;
  const payments = portfolio?.income.byHolding.find(x => x.key === h.key)?.payments?.filter(x => h.accounts.includes(x.accountId) && (!month || x.month === month));
  const figures = (r: Pick<PortfolioHolding, "value" | "cost" | "gain" | "amount" | "currency">) => <>
    <strong dir="ltr">{money(r.value)}</strong>
    {r.amount && <bdi>{inCurrency(r.amount, r.currency)}</bdi>}
    {r.cost != null && <span>{t("Cost")} <bdi>{money(r.cost)}</bdi></span>}
    {r.gain != null && <span>{t("Unrealised gain")} <bdi>{signed(r.gain)}</bdi></span>}
  </>;
  return <Modal title={h.name || h.symbol} close={close} wide>
    <div className="holding-inspector">
      <p><bdi>{h.symbol}</bdi> · {whatItIs(h)}</p>
      <div>{figures(h)}</div>
      <p>{denominator > 0 && <>{basis} · {share(h.value, denominator)} </>}
        {h.rate != null && <>{t("Return on cost")} <bdi>{percent(h.rate, true)}</bdi></>}</p>
      {h.cost == null && <p className="muted">{t("Cost unavailable")}</p>}
      {h.byAccount?.map((row,i) => <div key={row.accountId + i}>
        {onOpenAccount ? <button className="link-button" onClick={() => onOpenAccount(row.accountId)}>{name(row.accountId)}</button> : <b>{name(row.accountId)}</b>}
        <span>{t("Prices from")} {formatDate(row.asOf)}</span>{figures(row)}
      </div>)}
      {payments?.map((r,i) => <div key={i}><b>{name(r.accountId)}</b> {monthName(r.month)}
        <span>{t("Dividends")} {money(r.dividends)}</span><span>{t("Tax withheld")} {money(r.tax)}</span>
      </div>)}
    </div>
  </Modal>;
}
