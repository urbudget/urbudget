import { useRef, useState, type ReactNode } from "react";
import { ChevronDown, CircleAlert, Ellipsis, Landmark, Percent, PiggyBank, Plus, Target } from "lucide-react";
import { ColumnChart } from "./charts/Charts";
import { useDepositForm } from "./DepositForm";
import {
  accountName, certificateStanding, daysText, frequencyText, outcomeText, savingsRate, unlinked, useDepositAccount, useSavingsAccount, yieldText,
  type Certificate, type DepositMode, type DepositReport, type FormRequest, type SavingsGoal, type SavingsMode, type SavingsReport,
} from "./deposits";
import { formatDate, money, plusMoney, tone } from "./format";
import { formatCount, t, tc } from "./i18n";
import type { Budget } from "./types";
import type { Transform } from "./useBudget";
import { Bar, CardRoom, Held, Menu, Steady, type MenuItem, type PageData } from "./ui";
import { useAmountsHidden } from "./ui/privacy";
import "./term-deposits.css";

type AccountProps = { budget: Budget; accountId: string; transform?: Transform; views?: ReactNode };

/** A savings or term deposit account's own page, under its balances: `views` switches it with its transactions. */
export function DepositAccount({ savings, ...props }: AccountProps & { savings: boolean }) {
  return savings ? <SavingsAccountPage {...props} /> : <CertificatesPage {...props} />;
}

/** A button that opens a list of actions under it. */
function ActionsMenu({ label, items, disabled, children }: { label: string; items: MenuItem[]; disabled?: boolean; children?: ReactNode }) {
  const button = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  if (!items.length) return null;
  return (
    <>
      <button ref={button} type="button" className={children ? "deposit-chip" : "icon-button bordered"} aria-label={label} title={children ? undefined : label}
        aria-haspopup="menu" aria-expanded={open} disabled={disabled} onClick={() => setOpen(true)}>
        {children ?? <Ellipsis size={15} aria-hidden />}
      </button>
      <Menu open={open} onClose={() => setOpen(false)} anchor={button} items={items} label={label} placement={children ? "bottom-start" : "bottom-end"} />
    </>
  );
}

/** The bar over the page, and the page once it's read. */
function Shell<T>({ page, views, actions, bare = false, children }: { page: PageData<T>; bare?: boolean; views?: ReactNode; actions: ReactNode; children: (data: T) => ReactNode }) {
  return (
    <>
      <div className="holdings-bar">
        {views}
        <div className="loan-actions">{actions}</div>
      </div>
      {page.error && (
        <p className="form-error" role="alert">
          {page.error} <button className="link-button" onClick={page.reload}>{t("Try again")}</button>
        </p>
      )}
      <Steady waiting={!page.data && !page.error} room={<AccountRoom bare={bare} />}>
        {page.data && <Held when={!page.current}><div className="holdings-view with-side deposits-page">{children(page.data)}</div></Held>}
      </Steady>
    </>
  );
}
/**
 * The page before it's read, laid out as it opens: its facts, and its cards under and beside each
 * other. A savings account with no rate opens on what to add instead.
 */
function AccountRoom({ bare }: { bare: boolean }) {
  const prompt = <div className="loan-header loan-prompt"><p><strong><Bar width={210} /></strong><span><Bar width={330} /></span></p></div>;
  if (bare) return <div className="holdings-view with-side deposits-page" aria-hidden>{prompt}<div className="holdings-holds deposit-main">{prompt}</div></div>;
  return (
    <div className="holdings-view with-side deposits-page" aria-hidden>
      <section className="loan-header deposit-facts">
        <dl className="loan-facts">
          {[56, 92, 78, 104].map((width) => (
            <div key={width}>
              <dt><Bar width={width} /></dt>
              <dd><Bar width={84} /></dd>
              <dd className="deposit-note"><Bar width={width} /></dd>
            </div>
          ))}
        </dl>
      </section>
      <div className="holdings-holds deposit-main"><CardRoom height={234} /><CardRoom height={242} /></div>
      <div className="holdings-side"><CardRoom height={212} /></div>
    </div>
  );
}
const Facts = ({ label, children }: { label: string; children: ReactNode }) => (
  <section className="loan-header deposit-facts" aria-label={label}>{children}</section>
);
const Fact = ({ label, note, children }: { label: string; note?: ReactNode; children: ReactNode }) => (
  <div>
    <dt>{label}</dt>
    <dd>{children}</dd>
    {note && <dd className="deposit-note">{note}</dd>}
  </div>
);
function Card({ title, aside, className = "", children }: { title: string; aside?: ReactNode; className?: string; children: ReactNode }) {
  return (
    <section className={`holdings-card ${className}`}>
      <div className="deposit-title"><h3>{title}</h3>{aside}</div>
      {children}
    </section>
  );
}
function Prompt({ icon, title, detail, children }: { icon: ReactNode; title: string; detail: string; children?: ReactNode }) {
  return (
    <div className="loan-header loan-prompt">
      {icon}
      <p><strong>{title}</strong><span>{detail}</span></p>
      {children}
    </div>
  );
}
/** A list that starts short: the rest is one button away. */
function Rows<T>({ items, first = 5, children }: { items: T[]; first?: number; children: (item: T, i: number) => ReactNode }) {
  const [all, setAll] = useState(false);
  return (
    <>
      <ul className="deposit-rows">{(all ? items : items.slice(0, first)).map(children)}</ul>
      {items.length > first && (
        <button type="button" className="link-button deposit-more" onClick={() => setAll(!all)}>
          {all ? t("Show less") : t("Show all {count}", { count: formatCount(items.length) })}
        </button>
      )}
    </>
  );
}
const Row = ({ title, detail, amount, tone, menu }: { title: ReactNode; detail?: ReactNode; amount?: ReactNode; tone?: string; menu?: ReactNode }) => (
  <li>
    <span className="deposit-row-text"><span>{title}</span>{detail && <small>{detail}</small>}</span>
    {amount !== undefined && <strong className={`num ${tone ?? ""}`}>{amount}</strong>}
    {menu}
  </li>
);

/* ---------- Certificates ---------- */

function CertificatesPage({ budget, accountId, transform, views }: AccountProps) {
  const page = useDepositAccount(budget, accountId);
  const { begin, busy, dialog } = useDepositForm(budget, transform);
  const report = page.data;
  const account = report?.allocation[0];
  const act = (mode: DepositMode, more: Partial<FormRequest> = {}) => begin({ command: "termDeposit", mode, accountId, ...more } as FormRequest);
  const active = report?.certificates.filter((c) => !c.closed) ?? [];
  const ready = !!transform && page.current && !busy;
  const open = !!transform && !!account && !account.archived;
  return (
    <>
      <Shell page={page} views={views} actions={open && <>
        {active.length > 1 && <button className="secondary" disabled={!ready} onClick={() => act("batch")}>{t("One payment for several")}</button>}
        <button className={active.length || !account.balance ? "primary" : "secondary"} disabled={!ready} onClick={() => act("open")}><Plus size={14} aria-hidden /> {t("Open certificate")}</button>
        <ActionsMenu label={t("More actions")} disabled={!ready} items={[
          ...(account.difference > 0 ? [{ label: t("Add one already in this balance"), onSelect: () => act("existing") }] : []),
          account.onBudget
            ? { label: t("Exclude from budget"), onSelect: () => act("excludeBudget") }
            : { label: t("Include in budget"), onSelect: () => act("includeBudget") },
        ]} />
      </>}>
        {(data) => <Certificates budget={budget} data={data} act={transform ? act : undefined} ready={ready} />}
      </Shell>
      {dialog}
    </>
  );
}

type Act = (mode: DepositMode, more?: Partial<FormRequest>) => void;
/** The words on a button that records a step. */
const actionText = (mode: DepositMode) =>
  mode === "redeem" ? t("Cash out") : mode === "payout" ? t("Record profit") : mode === "open" ? t("Open certificate") : t("Renew");

function Certificates({ budget, data, act, ready }: { budget: Budget; data: DepositReport; act?: Act; ready: boolean }) {
  const { totals, matches } = data;
  const active = data.certificates.filter((c) => !c.closed);
  const past = data.certificates.filter((c) => c.closed).sort((a, b) => b.closed!.localeCompare(a.closed!));
  const nextDue = active.flatMap((c) => (c.daysLeft >= 0 ? [c] : [])).sort((a, b) => a.maturity.localeCompare(b.maturity))[0];
  const onBudget = data.allocation[0]?.onBudget;
  const expected = active.reduce((n, c) => n + (c.estimatedProfit ?? 0), 0);
  const free = active.reduce((n, c) => n + unlinked(c), 0);
  // A due certificate whose bank entry is already in is asked about once, by the entry.
  const answered = new Set(matches.flatMap((m) => m.actions.map((a) => a.id)));
  const due = active.filter((c) => c.next?.due && !answered.has(c.id));
  // Each certificate says when it ends: what's worth a list is what's paid before then.
  const ahead = data.upcoming.filter((u) => !u.due);
  const upcoming = ahead.some((u) => !u.maturity) ? ahead : [];
  const flows = ([
    [t("New certificates"), totals.placed], [t("Principal Returned"), totals.returned], [t("Profit paid out"), totals.distributed],
    [t("Profit kept in"), totals.retained], [t("Fees"), -totals.fees],
  ] as const).filter(([, amount]) => amount);
  return (
    <>
      <Facts label={t("Certificates")}>
        <dl className="loan-facts">
          <Fact label={tc("money", "Locked")} note={[onBudget ? t("On budget") : t("Off budget"), onBudget && free > 0 && active.length > 1 && t("{amount} not in a category", { amount: money(free) })].filter(Boolean).join(" · ")}>{money(totals.principal)}</Fact>
          <Fact label={t("Next Maturity")} note={nextDue && daysText(nextDue.daysLeft)}>{nextDue ? formatDate(nextDue.maturity) : "—"}</Fact>
          <Fact label={t("Expected Profit")}>{active.some((c) => c.estimatedProfit !== null) ? money(expected) : "—"}</Fact>
        </dl>
        {/* A certificate asks in its own row; what isn't about one asks over them all. */}
        {(matches.length > 0 || totals.difference !== 0) && (
          <ul className="deposit-issues" aria-label={t("Needs a look")}>
            {matches.map((m) => (
              <Issue key={m.transactionId} text={m.actions[0].id
                ? t("{amount} from {payee} came in on {date}.", { amount: money(m.amount), payee: m.payee, date: formatDate(m.date) })
                : t("{amount} moved here on {date} isn't in a certificate yet.", { amount: money(-m.amount), date: formatDate(m.date) })}>
                {act && m.actions.map((a, i) => (
                  <button key={a.mode + a.id} className={i ? "secondary" : "primary"} disabled={!ready} onClick={() => act(a.mode, { id: a.id, match: m.transactionId })}>
                    {a.reference ? `${actionText(a.mode)} ${a.reference}` : actionText(a.mode)}
                  </button>
                ))}
              </Issue>
            ))}
            {totals.difference !== 0 && (
              <Issue text={totals.difference > 0
                ? t("{amount} in this account isn't in a certificate yet.", { amount: money(totals.difference) })
                : t("The certificates come to {amount} more than this account holds.", { amount: money(-totals.difference) })}>
                {act && totals.difference > 0 && !data.allocation[0]?.archived && <button className="secondary" disabled={!ready} onClick={() => act("existing")}>{t("Add one already in this balance")}</button>}
              </Issue>
            )}
          </ul>
        )}
      </Facts>
      <div className="holdings-holds deposit-main">
        {active.length ? (
          <Card title={t("Certificates")} aside={<span className="muted">{formatCount(active.length)}</span>}>
            <ul className="certificates">{active.map((c) => <CertificateRow key={c.id} budget={budget} c={c} asks={due.includes(c)} act={act} ready={ready} />)}</ul>
          </Card>
        ) : (
          <Prompt icon={<Landmark size={18} aria-hidden />} title={t("No certificates open")} detail={t("Add each deposit your bank is holding to see when it matures and what it earns.")} />
        )}
        {past.length > 0 && (
          <Card title={t("Past Certificates")}>
            <Rows items={past}>
              {(c) => <Row key={c.id} title={c.name} detail={`${money(c.principal)} · ${formatDate(c.start)} – ${formatDate(c.closed!)}`} amount={plusMoney(c.earned)} tone={tone(c.earned)} />}
            </Rows>
          </Card>
        )}
      </div>
      <div className="holdings-side">
        {upcoming.length > 0 && (
          <Card title={t("Coming Up")}>
            <Rows items={upcoming}>
              {(u, i) => (
                <Row key={i} title={formatDate(u.date)}
                  detail={[u.name, u.maturity ? u.plan === "review" ? t("Decide at maturity") : u.renewing ? t("Renews") : t("Matures") : t("Profit")].join(" · ")}
                  amount={u.maturity && !u.cash ? money(u.principal) : money(u.cash)} tone={u.cash ? "positive" : "muted"} />
              )}
            </Rows>
          </Card>
        )}
        {(flows.length > 0 || totals.gain !== 0) && (
          <Card title={t("Last 12 months")}>
            <ul className="deposit-rows figures">
              {flows.map(([label, amount]) => <Row key={label} title={label} amount={money(amount)} />)}
              <Row title={<strong>{t("Net Earnings")}</strong>} amount={money(totals.gain)} tone={tone(totals.gain)} />
            </ul>
          </Card>
        )}
      </div>
    </>
  );
}

/** Something that needs an answer, and the buttons that give it. */
const Issue = ({ text, children }: { text: string; children?: ReactNode }) => (
  <li>
    <CircleAlert size={15} aria-hidden />
    <span>{text}</span>
    <span className="loan-actions">{children}</span>
  </li>
);

/** One certificate; `asks` when its day has come and nothing else asks about it. */
function CertificateRow({ budget, c, asks, act, ready }: { budget: Budget; c: Certificate; asks: boolean; act?: Act; ready: boolean }) {
  const next = c.next;
  const badge = next?.due || (next?.soon && next.maturity) ? "pending" : "";
  const free = unlinked(c);
  const id = { id: c.id };
  const rate = c.ratePpm !== null && c.ratePpm > 0 && savingsRate(c.ratePpm);
  const outcome = outcomeText(c, accountName(budget, c.destination));
  return (
    <li>
      <div className="certificate-head">
        <span className="certificate-name">{c.name}</span>
        {rate && <span className="muted">{rate}</span>}
        <span className={badge ? `status-badge ${badge}` : "muted"}>{certificateStanding(c)}</span>
        <strong className="num">{money(c.outstanding)}</strong>
      </div>
      <div className="certificate-term">
        <span>{formatDate(c.start)}</span>
        <div className={`certificate-bar ${next?.due ? "due" : ""}`} role="progressbar" aria-label={t("Through its term")} aria-valuenow={c.progress} aria-valuemin={0} aria-valuemax={100}>
          <i style={{ width: `${c.progress}%` }} />
        </div>
        <span>{formatDate(c.maturity)}</span>
      </div>
      <div className="certificate-foot">
        {asks && next ? (
          <p className="certificate-asks">
            <CircleAlert size={15} aria-hidden />
            <span>{next.maturity ? t("What did the bank do with the money?") : t("About {amount} was due on {date}.", { amount: money(next.profit), date: formatDate(next.date) })}</span>
          </p>
        ) : (
          <dl className="certificate-facts">
            <div><dt>{t("When it matures")}</dt><dd>{outcome.what}{outcome.note && <small>{outcome.note}</small>}</dd></div>
            {c.estimatedProfit !== null && (
              <div>
                <dt>{t("Expected Profit")}</dt>
                <dd>{money(c.estimatedProfit)}{next && !next.maturity && !next.due && <small>{t("Next payment {date}: about {amount}", { date: formatDate(next.date), amount: money(next.profit) })}</small>}</dd>
              </div>
            )}
          </dl>
        )}
        {act && (
          <span className="loan-actions">
            {asks && next?.actions.map((mode, i) => (
              <button key={mode} className={i ? "secondary" : "primary"} disabled={!ready} onClick={() => act(mode, id)}>{actionText(mode)}</button>
            ))}
            {c.interval > 0 && !next?.due && <button className="secondary" disabled={!ready} onClick={() => act("payout", id)}>{t("Record profit")}</button>}
            <ActionsMenu label={t("Actions for {name}", { name: c.name })} disabled={!ready} items={[
              { label: t("Cash out"), onSelect: () => act("redeem", id) },
              { label: t("Renew"), onSelect: () => act(c.plan === "renewPrincipal" ? "renewPrincipal" : "renewAll", id) },
              { label: t("Record profit"), onSelect: () => act("payout", id) },
              { label: t("Partial withdrawal"), onSelect: () => act("partial", id) },
              "separator",
              { label: t("Edit terms"), onSelect: () => act("edit", id) },
            ]} />
          </span>
        )}
      </div>
      {c.onBudget && (
        <div className="certificate-links">
          {c.links?.map((l) => {
            const chip = <>{l.name} <b className="num">{money(l.amount)}</b></>;
            return act ? (
              <ActionsMenu key={l.id} label={t("Actions for {name}", { name: l.name ?? "" })} disabled={!ready} items={[
                { label: t("Edit"), onSelect: () => act("link", { ...id, categoryId: l.id }) },
                { label: t("Unlink"), onSelect: () => act("unlink", { ...id, categoryId: l.id }) },
              ]}>{chip} <ChevronDown size={12} aria-hidden /></ActionsMenu>
            ) : <span key={l.id} className="deposit-chip">{chip}</span>;
          })}
          {act && free > 0 && <button className="link-button" disabled={!ready} onClick={() => act("link", id)}><Plus size={13} aria-hidden /> {t("Link category")}</button>}
          {free > 0 && <small className="muted">{t("{amount} not in a category", { amount: money(free) })}</small>}
        </div>
      )}
    </li>
  );
}

/* ---------- Savings ---------- */

function SavingsAccountPage({ budget, accountId, transform, views }: AccountProps) {
  const page = useSavingsAccount(budget, accountId);
  const { begin, busy, dialog } = useDepositForm(budget, transform);
  const account = page.data?.accounts[0];
  const act = (mode: SavingsMode, id?: string) => begin({ command: "savings", mode, accountId, id });
  const ready = !!transform && page.current && !busy;
  const open = !!transform && !!account && !account.archived;
  return (
    <>
      <Shell page={page} views={views} bare={!budget.savingsPlans?.some((p) => p.id === accountId && p.terms?.length)} actions={open && !!account.terms.length && <>
        <button className="secondary" disabled={!ready} onClick={() => act("configure")}>{t("Interest settings")}</button>
        <button className="primary" disabled={!ready} onClick={() => act("credit")}>{t("Record interest")}</button>
      </>}>
        {(data) => <Savings budget={budget} data={data} act={open ? act : undefined} ready={ready} />}
      </Shell>
      {dialog}
    </>
  );
}

function Savings({ budget, data, act, ready }: { budget: Budget; data: SavingsReport; act?: (mode: SavingsMode, id?: string) => void; ready: boolean }) {
  const account = data.accounts[0];
  if (!account) return null;
  const { current } = account;
  const history = account.history ?? [];
  const next = data.estimates[0];
  const rates = [...account.terms].reverse();
  // Only interest paid to another account says where it goes.
  const into = current && current.destination !== account.accountId && accountName(budget, current.destination);
  return (
    <>
      {account.terms.length ? (
        <Facts label={tc("savings", "Interest")}>
          <dl className="loan-facts">
            <Fact label={tc("savings", "Rate")} note={current && [frequencyText(current.frequency), into && t("Into {account}", { account: into })].filter(Boolean).join(" · ")}>{current ? savingsRate(current.ratePpm) : "—"}</Fact>
            <Fact label={t("Next Interest")} note={next && formatDate(next.date)}>{next ? money(next.amount) : "—"}</Fact>
            <Fact label={t("Earned in 12 Months")} note={account.yieldPercent !== null && t("{rate} yield", { rate: yieldText(account.yieldPercent) })}>{money(account.earned)}</Fact>
            <Fact label={t("Next 12 months")} note={data.incomplete ? t("Forecast incomplete") : t("Estimate")}>{money(data.combined.projectedInterest)}</Fact>
          </dl>
        </Facts>
      ) : (
        <Prompt icon={<Percent size={18} aria-hidden />} title={t("How much does this account earn?")} detail={t("Add its interest rate to see the next payment and what to expect over a year.")}>
          {act && (
            <div className="loan-actions">
              <button className="text-button" disabled={!ready} onClick={() => act("credit")}>{t("Record interest")}</button>
              <button className="secondary" disabled={!ready} onClick={() => act("configure")}>{t("Add interest rate")}</button>
            </div>
          )}
        </Prompt>
      )}
      <div className="holdings-holds deposit-main">
        {data.goals.length ? (
          <Card title={t("Savings Goals")} aside={act && <button className="link-button" disabled={!ready} onClick={() => act("goal")}><Plus size={13} aria-hidden /> {t("Link goal")}</button>}>
            <ul className="savings-goals">
              {data.goals.map((g) => <Goal key={g.categoryId} g={g} act={act} ready={ready} />)}
            </ul>
          </Card>
        ) : (
          <Prompt icon={<Target size={18} aria-hidden />} title={t("What are you saving for?")} detail={t("Link a category to follow its progress here.")}>
            {act && <button className="secondary" disabled={!ready} onClick={() => act("goal")}>{t("Link goal")}</button>}
          </Prompt>
        )}
        {account.earned > 0 && (
          <Card title={t("Interest by Month")}>
            <ColumnChart months={data.months.map((m) => m.month)} series={[{ key: "interest", label: tc("savings", "Interest"), color: "var(--series-1)", values: data.months.map((m) => m.interest) }]}
              label={t("Interest by Month")} format={(n) => money(n, { symbol: true })} height={180} total={false} />
          </Card>
        )}
      </div>
      <div className="holdings-side">
        {history.length > 0 && (
          <Card title={t("Interest Received")}>
            <Rows items={history}>
              {(c) => (
                <Row key={c.id} title={formatDate(c.date)} detail={c.destination !== account.accountId && t("Into {account}", { account: accountName(budget, c.destination) })} amount={plusMoney(c.amount)} tone="positive"
                  menu={act && <ActionsMenu label={t("Actions for {name}", { name: formatDate(c.date) })} disabled={!ready} items={[{ label: t("Unlink"), onSelect: () => act("unlinkCredit", c.id) }]} />} />
              )}
            </Rows>
          </Card>
        )}
        {rates.length > 0 && (
          <Card title={t("Rates")}>
            <Rows items={rates} first={3}>
              {(r) => (
                <Row key={r.id} title={savingsRate(r.ratePpm)} detail={t("From {date}", { date: formatDate(r.id) })}
                  menu={act && <ActionsMenu label={t("Actions for {name}", { name: savingsRate(r.ratePpm) })} disabled={!ready} items={[
                    { label: t("Edit"), onSelect: () => act("configure", r.id) },
                    { label: t("Remove"), danger: true, onSelect: () => act("removeRate", r.id) },
                  ]} />} />
              )}
            </Rows>
          </Card>
        )}
      </div>
    </>
  );
}

export function Goal({ g, act, ready = false }: { g: SavingsGoal; act?: (mode: SavingsMode, id?: string) => void; ready?: boolean }) {
  const hidden = useAmountsHidden();
  const reached = g.target !== null && g.remaining === 0;
  return (
    <li>
      <div className="savings-goal-head">
        <PiggyBank size={15} aria-hidden />
        <span>{g.category}</span>
        <strong className="num">{money(g.available)}</strong>
        {act && <ActionsMenu label={t("Actions for {name}", { name: g.category })} disabled={!ready} items={[
          { label: t("Edit"), onSelect: () => act("goal", g.categoryId) },
          { label: t("Unlink"), onSelect: () => act("unlinkGoal", g.categoryId) },
        ]} />}
      </div>
      {g.target !== null && (
        <>
          {!hidden && (
            <div className={`certificate-bar ${reached ? "reached" : ""}`} role="progressbar" aria-label={g.category} aria-valuenow={g.progress ?? 0} aria-valuemin={0} aria-valuemax={100}>
              <i style={{ width: `${g.progress ?? 0}%` }} />
            </div>
          )}
          <small className="muted">
            {reached ? t("Reached: {target}", { target: money(g.target) }) : t("{amount} to go of {target}", { amount: money(g.remaining ?? 0), target: money(g.target) })}
          </small>
        </>
      )}
    </li>
  );
}
