import { useMemo, useRef, useState } from "react";
import { engineRead } from "./bridge";
import type { FormRequest } from "./deposits";
import { activeFormat, editableDecimal, errorText, evaluateAmount, formatDate, money } from "./format";
import { Modal } from "./forms";
import { CancelButton, Unsaved } from "./Unsaved";
import { t, tc, useLanguage } from "./i18n";
import { step } from "./steps";
import { today, type Budget } from "./types";
import { Combobox, DateInput, useToast, type Option } from "./ui";
import { PrivateAmountInput, useAmountsHidden } from "./ui/privacy";
import type { Transform } from "./useBudget";

type Values = Record<string, string>;
type Choice = {
  id: string; name: string; defaults?: Values;
  /** A category under its group. */
  label?: string; group?: string;
  /** A bank entry's parts. */
  entry?: { date: string; account: string; payee: string; amount: number };
};
type Field = {
  name: string; label: string; value: string; kind: "choice" | "date" | "money" | "percent" | "text"; options: Choice[];
  /** What a choice lists. */
  role?: "account" | "category" | "entry";
  /** Kept under More options. */
  more?: boolean;
  /** The certificate a combined credit's profit is for. */
  term?: { reference: string; name: string; principal: number };
};
type Form = {
  title: string; message?: string; save: string; cancel: string; params: Record<string, unknown>; fields: Field[];
  review?: { label: string; before: number; after: number }[];
  /** The certificate it's about. */
  term?: { reference: string; name: string; principal: number };
  /** What it comes to with what's typed: `base` with some fields added and some taken off. */
  total?: { label: string; base: number; add: string[]; less: string[] } | null;
  /** Something under More options already says more than its default. */
  expanded?: boolean;
};
/** An amount or a rate as the budget writes it; the engine's are plain decimals ("1234.56"). */
const shown = (field: Field | undefined, value: string) =>
  field?.kind === "money" ? editableDecimal(value) :
  field?.kind === "percent" ? value.replace(".", activeFormat().number.decimal) : value;
const valuesOf = (form: Form): Values => Object.fromEntries(form.fields.map((f) => [f.name, shown(f, f.value)]));
/** A typed amount in cents; null for one that can't be read. */
const typed = (value: string | undefined) => {
  try {
    return evaluateAmount(value ?? "");
  } catch {
    return null;
  }
};
/** What's saved: amounts as the plain decimals the engine reads. One that can't be read goes as it was typed, for the engine to say so. */
const plain = (form: Form, values: Values): Values => {
  const amounts = new Set(form.fields.filter((f) => f.kind === "money").map((f) => f.name));
  return Object.fromEntries(Object.entries(values).map(([name, value]) => {
    const cents = amounts.has(name) && value.trim() ? typed(value) : null;
    return [name, cents === null ? value : (cents / 100).toFixed(2)];
  }));
};

/**
 * The dialog of everything done to a certificate or a savings account. The engine says what it
 * asks and checks it (deposits/views.rs, savings/views.rs); a save is one change that Undo takes
 * back. `begin` reads the form and opens it, or says why it can't.
 */
export function useDepositForm(budget: Budget, transform: Transform | undefined) {
  const toast = useToast();
  const [open, setOpen] = useState<{ request: FormRequest; form: Form } | null>(null);
  const [busy, setBusy] = useState(false);
  const reading = useRef(0);
  const read = ({ command, ...params }: FormRequest) => engineRead<Form>(budget, command + "Form", { ...params, today: today() });
  const begin = async (request: FormRequest) => {
    const turn = ++reading.current;
    setBusy(true);
    try {
      const form = await read(request);
      if (turn === reading.current) setOpen({ request, form });
    } catch (e) {
      toast({ message: errorText(e), tone: "error" });
    } finally {
      if (turn === reading.current) setBusy(false);
    }
  };
  const dialog = open && transform && (
    <DepositDialog key={open.request.command + open.request.accountId} {...open} read={read} transform={transform} close={() => setOpen(null)} />
  );
  return { begin: (request: FormRequest) => void begin(request), busy, dialog };
}

function DepositDialog({ request, form: first, read, transform, close }: {
  request: FormRequest; form: Form; read: (request: FormRequest) => Promise<Form>; transform: Transform; close: () => void;
}) {
  const [asked, setAsked] = useState(request);
  const [form, setForm] = useState(first);
  const [values, setValues] = useState(() => valuesOf(first));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const set = (field: Field, value: string) => {
    const defaults = field.options.find((o) => o.id === value)?.defaults;
    setValues((old) => ({
      ...old,
      [field.name]: value,
      // Interest usually covers everything up to the day it was paid.
      ...(field.name === "date" && old.through === old.date ? { through: value } : {}),
      ...(defaults && Object.fromEntries(Object.entries(defaults).map(([name, given]) => [name, shown(form.fields.find((f) => f.name === name), given)]))),
    }));
  };
  // A renewal keeps the profit in or pays it out: one dialog, with what's typed carried across.
  const renewing = asked.mode === "renewAll" || asked.mode === "renewPrincipal";
  const renew = async (mode: "renewAll" | "renewPrincipal") => {
    if (asked.command !== "termDeposit" || asked.mode === mode || busy) return;
    setBusy(true);
    setError("");
    try {
      const next = { ...asked, mode };
      const other = await read(next);
      const start = valuesOf(other);
      setValues(Object.fromEntries(Object.entries(start).map(([name, value]) => [name, values[name] ?? value])));
      setForm(other);
      setAsked(next);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  const save = async () => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      await transform([step(asked.command, { ...form.params, ...plain(form, values) })]);
      close();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  };
  const { total } = form;
  // A figure still being typed counts for nothing.
  const sum = (names: string[]) => names.reduce((n, name) => n + (typed(values[name]) ?? 0), 0);
  const entry = form.fields.filter((f) => f.role === "entry" && !f.more);
  const certificates = form.fields.filter((f) => f.term);
  const main = form.fields.filter((f) => !f.more && !entry.includes(f) && !f.term);
  const extra = form.fields.filter((f) => f.more);
  // Opened for them when one already says something, so nothing is saved out of sight.
  const [more, setMore] = useState(form.expanded === true);
  const draw = (f: Field) => <FormField key={f.name} field={f} value={values[f.name] ?? ""} set={(v) => set(f, v)} disabled={busy} />;
  return (
    <Modal title={[renewing ? t("Renew") : form.title, form.term?.reference].filter(Boolean).join(" ")} close={() => { if (!busy) close(); }} className="deposit-dialog">
      <Unsaved draft={values} />
      <form onSubmit={(e) => { e.preventDefault(); void save(); }}>
        {form.message && <p className="help">{form.message}</p>}
        {renewing && (
          <div className="segmented" role="radiogroup" aria-label={t("Profit")}>
            {([["renewAll", t("Keep the profit in")], ["renewPrincipal", t("Pay the profit out")]] as const).map(([mode, label]) => (
              <button key={mode} type="button" role="radio" aria-checked={asked.mode === mode} className={asked.mode === mode ? "selected" : ""} onClick={() => void renew(mode)}>
                {label}
              </button>
            ))}
          </div>
        )}
        {form.term && (
          <dl className="deposit-total">
            <div><dt>{tc("money", "Locked")}</dt><dd>{money(form.term.principal)}</dd></div>
            {total && <div aria-live="polite"><dt>{total.label}</dt><dd><strong>{money(total.base + sum(total.add) - sum(total.less))}</strong></dd></div>}
          </dl>
        )}
        {!!form.review?.length && (
          <table className="deposit-review">
            <thead><tr><th /><th className="num">{t("Now")}</th><th className="num">{t("After")}</th></tr></thead>
            <tbody>
              {form.review.map((line, i) => (
                <tr key={i}><td>{line.label}</td><td className="num muted">{money(line.before)}</td><td className="num">{money(line.after)}</td></tr>
              ))}
            </tbody>
          </table>
        )}
        {entry.map(draw)}
        {main.length > 0 && <div className="form-grid">{main.map(draw)}</div>}
        {certificates.length > 0 && (
          <fieldset className="deposit-batch">
            <legend>{t("Profit paid on each")}</legend>
            <p className="help">{t("Leave out the ones this credit doesn't cover.")}</p>
            {certificates.map((f) => (
              <label key={f.name}>
                <span>{f.term!.name}<small>{money(f.term!.principal)}</small></span>
                <PrivateAmountInput inputMode="decimal" value={values[f.name] ?? ""} disabled={busy} onChange={(e) => set(f, e.target.value)} />
              </label>
            ))}
          </fieldset>
        )}
        {extra.length > 0 && (
          <details open={more} onToggle={(e) => setMore(e.currentTarget.open)}>
            <summary>{t("More options")}</summary>
            <div className="form-grid">{extra.map(draw)}</div>
          </details>
        )}
        {error && <p className="form-error" role="alert">{error}</p>}
        <div className="modal-actions">
          <CancelButton disabled={busy}>{form.cancel}</CancelButton>
          <button type="submit" className="primary" disabled={busy}>{form.save}</button>
        </div>
      </form>
    </Modal>
  );
}

function FormField({ field, value, set, disabled }: { field: Field; value: string; set: (value: string) => void; disabled: boolean }) {
  const hidden = useAmountsHidden();
  const lang = useLanguage();
  const options = useMemo<Option[]>(() => field.options.map((o) => ({
    id: o.id,
    label: o.entry ? `${o.entry.payee} · ${formatDate(o.entry.date)}` : o.label ?? o.name,
    group: o.group,
    description: o.entry?.account,
    detail: o.entry && money(o.entry.amount),
  })), [field.options, hidden, lang]);
  if (field.role === "entry" || field.role === "category")
    return (
      <div className="field">
        <span>{field.label}</span>
        <Combobox label={field.label} options={options} value={value} disabled={disabled} onChange={set} />
      </div>
    );
  return (
    <label>
      {field.label}
      {field.kind === "choice" ? (
        <select value={value} disabled={disabled} onChange={(e) => set(e.target.value)}>
          {field.options.map((o) => <option key={o.id} value={o.id}>{o.name}</option>)}
        </select>
      ) : field.kind === "money" ? (
        <PrivateAmountInput inputMode="decimal" value={value} disabled={disabled} onChange={(e) => set(e.target.value)} />
      ) : field.kind === "date" ? (
        <DateInput label={field.label} value={value} onChange={set} />
      ) : (
        <input inputMode={field.kind === "percent" ? "decimal" : undefined} value={value} disabled={disabled} onChange={(e) => set(e.target.value)} />
      )}
    </label>
  );
}
