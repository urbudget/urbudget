import { useState, type ReactNode } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { formatDate, money, monthName, percent } from "../format";
import { Modal } from "../forms";
import { ownAmount, whatItIs } from "../holdings";
import { ltr, t } from "../i18n";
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

export function PointControls({ point, children, daily = false, links }: {
  point: PointSelection & { keys: string[]; index: number }; children?: ReactNode; daily?: boolean;
  /** Ways from here to a page of what the chart shows (Net worth's "View performance"), at the row's end. */
  links?: ReactNode;
}) {
  const { keys, selected, index, onSelect } = point;
  if (!keys.length) return null;
  return (
    <div
      className="report-points"
      onKeyDown={(e) => {
        // Escape lets go of the point first; a second one reaches the dialog or page around it.
        if (e.key !== "Escape" || !selected) return;
        onSelect(null);
        e.stopPropagation();
      }}
    >
      <div className="period-step">
        <button className="secondary" disabled={index === 0} aria-label={t("Previous")} onClick={() => onSelect(keys[index < 0 ? keys.length - 1 : index - 1])}>
          <ChevronLeft size={15} />
        </button>
        <select aria-label={daily ? t("Date") : t("Month")} value={selected ?? ""} onChange={(e) => onSelect(e.target.value || null)}>
          <option value="">{t("Whole range")}</option>
          {keys.map((key) => <option key={key} value={key}>{daily ? formatDate(key) : monthName(key)}</option>)}
        </select>
        <button className="secondary" disabled={index === keys.length - 1} aria-label={t("Next")} onClick={() => onSelect(keys[index + 1])}>
          <ChevronRight size={15} />
        </button>
      </div>
      {/* Read out once for each point chosen; keyed, so each one's figures fade in. */}
      <span role="status" key={selected ?? ""} className="point-readout">{selected && children}</span>
      {selected && <button className="link-button" onClick={() => onSelect(null)}>{t("Whole range")}</button>}
      {links && <span className="point-links">{links}</span>}
    </div>
  );
}

export function positionIn(h: PortfolioHolding, accountId: string, total: number): PortfolioHolding | null {
  const rows = h.byAccount?.filter(x => x.accountId === accountId);
  if (!rows?.length) return h.accounts.length === 1 && h.accounts[0] === accountId ? h : null;
  const value = rows.reduce((v,r) => v + r.value, 0);
  const cost = rows.every(r => r.cost != null) ? rows.reduce((v,r) => v + r.cost!, 0) : null;
  const gain = cost != null && rows.every(r => r.gain != null) ? rows.reduce((v,r) => v + r.gain!, 0) : null;
  return { ...h, value, cost, gain, byAccount: rows, accounts: [accountId], amount: rows.length === 1 ? rows[0].amount : null,
    currency: rows[0].currency, rate: cost && gain != null ? gain / Math.abs(cost) : null, share: total > 0 && value > 0 ? value / total : 0 };
}

export function HoldingDetails({ h, budget, portfolio, basis, denominator, close, onOpenAccount, month }: {
  h: PortfolioHolding; budget: Budget; portfolio?: Portfolio; basis: string; denominator: number;
  close: () => void; onOpenAccount?: (id: string, back?: string) => void; month?: string | null;
}) {
  const name = (id: string) => budget.accounts.find(a => a.id === id)?.name ?? id;
  const payments = portfolio?.income.byHolding.find(x => x.key === h.key)?.payments?.filter(x => h.accounts.includes(x.accountId) && (!month || x.month === month)) ?? [];
  // Its own amount only where it isn't in the budget's currency: "10,400.00 EUR" under "$11,440.00".
  const own = (r: Pick<PortfolioHolding, "amount" | "currency">) => ownAmount(r.amount, r.currency, budget.currency);
  const tone = (n: number) => (n < 0 ? "negative" : n > 0 ? "positive" : undefined);
  const figures = [
    { label: t("Value"), value: money(h.value), note: own(h) },
    // Its share, and of what: "Share 5.9%" over "Total assets $153,670.00".
    ...(denominator > 0 && h.value > 0 ? [{ label: t("Share"), value: share(h.value, denominator), note: `${basis} ${money(denominator)}` }] : []),
    ...(h.cost != null ? [{ label: t("Cost"), value: money(h.cost) }] : []),
    ...(h.cost != null && h.gain != null ? [{ label: t("Unrealised gain"), value: signed(h.gain), tone: tone(h.gain) }] : []),
    ...(h.cost != null && h.rate != null ? [{ label: t("Return on cost"), value: ltr(percent(h.rate, true)), tone: tone(h.rate) }] : []),
  ];
  const accounts = h.byAccount ?? [];
  return (
    <Modal title={h.name || h.symbol} close={close} wide>
      <div className="holding-inspector">
        <p className="holding-what"><bdi>{h.symbol}</bdi>{whatItIs(h) && <> · {whatItIs(h)}</>}</p>
        <dl className="holding-figures">
          {figures.map((f) => (
            <div key={f.label}>
              <dt>{f.label}</dt>
              <dd className={f.tone}>{f.value}</dd>
              {f.note && <dd className="holding-note"><bdi>{f.note}</bdi></dd>}
            </div>
          ))}
        </dl>
        {h.cost == null && <p className="muted">{accounts.length > 1 ? t("Not every account gives a cost and gain, so they aren't added up here.") : t("Cost unavailable")}</p>}
        {accounts.length > 0 && (
          <section>
            {/* One account's figures are the ones above: only where it is held, and its prices' date. */}
            <h3>{accounts.length > 1 ? t("By account") : t("Account")}</h3>
            <table className="holding-table">
              <tbody>
                {accounts.map((row, i) => (
                  <tr key={row.accountId + i}>
                    <td>
                      {/* Back from the account comes to this dialog, as it was. */}
                      {onOpenAccount ? <button className="link-button" onClick={() => onOpenAccount(row.accountId, h.name || h.symbol)}>{name(row.accountId)}</button> : name(row.accountId)}
                      <small>{[`${t("Prices from")} ${formatDate(row.asOf)}`, own(row)].filter(Boolean).join(" · ")}</small>
                    </td>
                    {accounts.length > 1 && (
                      <td className="num">
                        {money(row.value)}
                        {row.cost != null && (
                          <small>{[`${t("Cost")} ${money(row.cost)}`, row.gain != null && `${t("Unrealised gain")} ${signed(row.gain)}`].filter(Boolean).join(" · ")}</small>
                        )}
                      </td>
                    )}
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        )}
        {payments.length > 0 && (
          <section>
            <h3>{t("Dividends")}</h3>
            <table className="holding-table">
              <tbody>
                {payments.map((r) => (
                  <tr key={`${r.accountId}:${r.month}`}>
                    <td>
                      {name(r.accountId)}
                      <small>{monthName(r.month)}</small>
                    </td>
                    <td className="num">
                      {money(r.dividends)}
                      {r.tax !== 0 && <small>{t("Tax withheld")} {money(r.tax)}</small>}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        )}
      </div>
    </Modal>
  );
}
