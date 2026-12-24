import { useState } from "react";
import { engineRead } from "./bridge";
import { today, type Budget } from "./types";
import { errorText, money } from "./format";
import { Modal } from "./forms";
import { step } from "./steps";
import type { Transform } from "./useBudget";
import { Placeholder, usePageData } from "./ui";
import { PrivateAmountInput, useMasked } from "./ui/privacy";
import "./term-deposits.css";

type Values = Record<string, string>;
type Action = { label: string; params: Values };
type Row = { title: string; detail: string; amount: number; actions: Action[] };
type Page = { note?: string; sections: { title: string; rows: Row[] }[] };
type Form = {
  title: string; save: string; cancel: string; params: Values;
  fields: { name: string; label: string; value: string; kind: string;
    options: { id: string; name: string; defaults?: Values }[] }[];
};

export function TermDeposits({ budget, transform, accountId, filter, focus }: {
  budget: Budget; transform?: Transform; accountId?: string;
  focus?: string; filter?: { from: string; to: string; accountIds: string[] };
}) {
  const masked = useMasked();
  const params = { ...filter, accountId, focus, today: today() };
  const page = usePageData<Page>("termDepositPage", JSON.stringify(params),
    signal => engineRead(budget, "termDepositPage", params, signal), [budget]);
  const [form, setForm] = useState<Form>();
  const [values, setValues] = useState<Values>({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const close = () => { if (!busy) { setForm(undefined); setError(""); } };
  async function begin(action: Action) {
    setBusy(true);
    setError("");
    try {
      const next = await engineRead<Form>(budget, "termDepositForm", { ...action.params, today: today() });
      setValues(Object.fromEntries(next.fields.map(f => [f.name, f.value])));
      setForm(next);
    } catch (e) { setError(errorText(e)); } finally { setBusy(false); }
  }
  async function submit() {
    if (!transform || busy || !form) return;
    setBusy(true);
    try {
      await transform([step("termDeposit", { ...form.params, ...values })]);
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
        <strong className="td-value">{money(row.amount)}</strong>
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
        <div className="td-fields">
          {form.fields.map(f => {
            const bind = { value: values[f.name] ?? "", disabled: busy, onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLSelectElement>) => {
              const value = e.currentTarget.value;
              const defaults = f.options.find(o => o.id === value)?.defaults;
              setValues(old => ({ ...old, [f.name]: value, ...defaults }));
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
