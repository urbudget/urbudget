import { useState } from "react";
import { engineRead } from "./bridge";
import { today, type Budget } from "./types";
import { errorText, money } from "./format";
import { t } from "./i18n";
import { Modal } from "./forms";
import { step } from "./steps";
import type { Transform } from "./useBudget";
import { Placeholder, usePageData } from "./ui";
import { PrivateAmountInput, useMasked } from "./ui/privacy";
import "./term-deposits.css";

type Values = Record<string, string>;
type Action = { label: string; params: Values };
type Row = { title: string; detail: string; amount: number; hideAmount?: boolean; barPercent?: number; actions: Action[] };
type Page = { badge?: { warning: boolean; amount: number; label: string; locked: number; lockedLabel: string }; note?: string; sections: { title: string; rows: Row[] }[] };
type Form = {
  title: string; message?: string; save: string; cancel: string; params: Values;
  review?: { label: string; before: number; after: number }[];
  fields: { name: string; label: string; value: string; kind: string;
    options: { id: string; name: string; defaults?: Values }[] }[];
};

export function TermDeposits({ budget, transform, accountId, filter, focus, savings = false, liquidity = false }: {
  liquidity?: boolean;
  savings?: boolean;
  budget: Budget; transform?: Transform; accountId?: string;
  focus?: string; filter?: { from: string; to: string; accountIds: string[] };
}) {
  const masked = useMasked();
  const command = liquidity ? "liquidity" : savings ? "savings" : "termDeposit";
  const params = { ...filter, accountId, focus, today: today() };
  const page = usePageData<Page>(command + "Page", JSON.stringify(params),
    signal => engineRead(budget, command + "Page", params, signal), [budget]);
  const [form, setForm] = useState<Form>();
  const [values, setValues] = useState<Values>({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const close = () => { if (!busy) { setForm(undefined); setError(""); } };
  async function begin(action: Action) {
    setBusy(true);
    setError("");
    try {
      const next = await engineRead<Form>(budget, command + "Form", { ...action.params, today: today() });
      setValues(Object.fromEntries(next.fields.map(f => [f.name, f.value])));
      setForm(next);
    } catch (e) { setError(errorText(e)); } finally { setBusy(false); }
  }
  async function submit() {
    if (!transform || busy || !form) return;
    setBusy(true);
    try {
      await transform([step(command, { ...form.params, ...values })]);
      setForm(undefined);
      setError("");
    } catch (e) { setError(errorText(e)); } finally { setBusy(false); }
  }
  if (page.error) return <p role="alert">{errorText(page.error)}</p>;
  if (!page.data) return <Placeholder />;
  return <div className="term-deposits">
    {error && !form && <p className="form-error" role="alert">{error}</p>}
    {page.data.sections.map(section => <section key={section.title}>
      <h3>{section.title}</h3>
      {section.rows.map((row, i) => <div className="td-row" key={i}>
        <div><strong>{row.title}</strong>{row.detail && <div className="muted">{masked ? "••••" : row.detail}</div>}</div>
        {!row.hideAmount && <strong className="td-value">{money(row.amount)}</strong>}
        {!masked && row.barPercent != null && <div className="td-bar" aria-hidden="true">
          <span style={{ width: row.barPercent + "%" }} />
        </div>}
        {transform && row.actions.length > 0 && <div className="td-actions">
          {row.actions.map(action => <button type="button" key={`${action.params.mode}-${action.params.id}`} disabled={busy || !page.current}
            className={action.params.mode === "open" ? "primary" : "secondary"} onClick={() => void begin(action)}>
            {action.label}
          </button>)}
        </div>}
      </div>)}
    </section>)}
    {page.data.note && <p className="muted">{page.data.note}</p>}
    {form && <Modal title={form.title} close={close}>
      <form onSubmit={e => { e.preventDefault(); void submit(); }}>
        {form.message && <p className="muted">{form.message}</p>}
        {form.review?.map((line, index) => <div className="td-row" key={index}>
          <span>{line.label}</span>
          <strong className="td-value">{money(line.before)} → {money(line.after)}</strong>
        </div>)}
        <div className="td-fields">
          {form.fields.map(f => {
            const bind = { value: values[f.name] ?? "", disabled: busy, onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLSelectElement>) => {
              const value = e.currentTarget.value;
              const defaults = f.options.find(o => o.id === value)?.defaults;
              setValues(old => ({ ...old, [f.name]: value,
                ...(f.name === "date" && old.through === old.date ? { through: value } : {}), ...defaults }));
            }};
            return <label key={f.name}>{masked && f.name.startsWith("profit_") ? f.label.split(" · ")[0] : f.label}
              {f.kind === "choice" ? <select {...bind}>{f.options.map(o => <option value={o.id} key={o.id}>{masked && f.name.toLowerCase().endsWith("transactionid") && o.id ? o.name.split(" · ").slice(0, -1).join(" · ") : o.name}</option>)}</select>
                : f.kind === "money" ? <PrivateAmountInput {...bind} inputMode="decimal" />
                : <input {...bind} type={f.kind === "date" ? "date" : "text"} />}
            </label>;
          })}
        </div>
        {error && <p role="alert" className="form-error">{error}</p>}
        <div className="td-actions">
          <button type="button" className="secondary" disabled={busy} onClick={close}>{form.cancel}</button>
          <button type="submit" className="primary" disabled={busy}>{form.save}</button>
        </div>
      </form>
    </Modal>}
  </div>;
}

export function LiquidityMonitor({ budget }: { budget: Budget }) {
  const [open, setOpen] = useState(false);
  const date = today();
  const page = usePageData<Page>("liquidityPage", JSON.stringify({ today: date }),
    signal => engineRead(budget, "liquidityPage", { today: date }, signal), [budget]);
  const badge = page.current && page.data?.badge;
  return <>
    <button type="button" className={"td-monitor" + (badge && badge.warning ? " td-warning" : "")} onClick={() => setOpen(true)}>
      <strong>{t("Liquidity")}</strong>
      {badge && <><span>{badge.label} <b>{money(badge.amount)}</b></span>
        <span>{badge.lockedLabel} <b>{money(badge.locked)}</b></span></>}
    </button>
    {open && <Modal title={t("Liquidity")} close={() => setOpen(false)}><TermDeposits liquidity budget={budget} /></Modal>}
  </>;
}
