import { useEffect, useRef, useState } from "react";
import { Users } from "lucide-react";
import { engineCall } from "./engineCall";
import { errorText } from "./format";
import { Modal } from "./forms";
import { t } from "./i18n";
import { SlowSpinner } from "./ui";

type Action = { label: string; detail?: string; request: { action: string } };
type Row = { title: string; info: string; actions: Action[]; people?: Row[] };
type Panel = { rows: Row[]; notice?: string; join?: string; setup: string };
type Reply = { preview?: Row; needsSync?: boolean; invitation?: string; notice?: string };
type Props = { email: string; unlocked: boolean; changed: (sync: boolean) => Promise<void> };

/** The caller keys this by signed-in email. Invitation text and addresses never enter page data. */
export function Household({ email, unlocked, changed }: Props) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [panel, setPanel] = useState<Panel>();
  const [picked, pick] = useState<{ title: string; action: Action }>();
  const [recipient, setRecipient] = useState("");
  const [code, setCode] = useState("");
  const [preview, setPreview] = useState<Row>();
  const [setup, setSetup] = useState(false);
  const [issued, setIssued] = useState<Reply>();
  const [copied, setCopied] = useState(false);
  const version = useRef(0);
  const reset = () => { pick(undefined); setRecipient(""); setError(""); };
  useEffect(() => {
    reset();
    setIssued(undefined);
    setPanel(undefined);
    if (!open || !unlocked) {
      setCode("");
      setPreview(undefined);
      setSetup(false);
    }
    const current = ++version.current;
    setBusy(open);
    if (open) void engineCall<Panel>("sync_household", { forEmail: email })
      .then(p => { if (version.current === current) setPanel(p); })
      .catch(e => { if (version.current === current) setError(errorText(e)); })
      .finally(() => { if (version.current === current) setBusy(false); });
    return () => { ++version.current; };
  }, [email, unlocked, open]);

  async function run(request?: Action["request"]) {
    if (busy) return;
    const current = version.current;
    const action = request?.action;
    setBusy(true);
    setError("");
    try {
      const answer = request ? await engineCall<Reply>("sync_membership", {
        ...request, forEmail: email,
        ...(action === "invite" ? { email: recipient.trim() } : {}),
        ...(["preview", "accept", "decline"].includes(request.action) ? { invitation: code.trim() } : {}),
      }) : {};
      if (version.current !== current) return;
      reset();
      if (answer.preview) { setPreview(answer.preview); return; }
      setSetup(!!answer.needsSync);
      if (!answer.needsSync) { setCode(""); setPreview(undefined); }
      if (answer.invitation) { setCopied(false); setIssued(answer); }
      setPanel(undefined);
      await changed(unlocked && !answer.needsSync);
      if (version.current !== current) return;
      const fresh = await engineCall<Panel>("sync_household", { forEmail: email });
      if (version.current === current) setPanel(fresh);
    } catch (e) {
      if (version.current === current) { reset(); setError(errorText(e)); }
    } finally {
      if (version.current === current) setBusy(false);
    }
  }

  const row = (r: Row, parent?: string) => (
    <div className={parent ? "setting-row household-person" : "setting-row"}>
      <span><strong dir="auto">{r.title}</strong><small>{r.info}</small></span>
      <span className="sync-actions">{r.actions.map((a) => (
        <button key={a.label} className="secondary" disabled={busy} onClick={() => {
          reset();
          pick({ title: [parent, r.title].filter(Boolean).join(" · "), action: a });
        }}>{a.label}</button>
      ))}</span>
    </div>
  );
  const inviting = picked?.action.request.action === "invite";
  return <section className="panel household">
    <div className="setting-row">
      <h2><Users size={16} /> {t("Shared budgets")}</h2>
      <button className="link-button" aria-expanded={open} onClick={() => setOpen(!open)}>{open ? t("Hide") : t("Show")}</button>
    </div>
    {open && <>
      <p className="help">{t("Shared budgets are encrypted for their members. The owner pays for sync. Update all devices before editing. Older apps may stop syncing an edited budget.")}</p>
      {error && <p role="alert" className="danger-text">{error}</p>}
      {busy && <SlowSpinner label={t("Shared budgets")} />}
      {panel?.join && !preview && <div className="setting-row">
        <label>{panel.join}<input type="password" autoComplete="off" spellCheck={false} maxLength={2048} value={code} onChange={e => setCode(e.target.value)} disabled={busy} /></label>
        <button className="secondary" disabled={!code.trim() || busy} onClick={() => void run({action:"preview"})}>{t("Review")}</button>
      </div>}
      {preview && <div className="household-group">{row(preview)}
        <button className="link-button" disabled={busy} onClick={() => { setCode(""); setPreview(undefined); setSetup(false); }}>{t("Cancel")}</button>
      </div>}
      <p className="help" role="status">{setup && !unlocked ? panel?.setup : panel?.notice}</p>
      {panel?.rows.map((r, i) => <div key={i} className="household-group">{row(r)}
        {r.people?.map(p => <div key={p.title}>{row(p, r.title)}</div>)}
      </div>)}
      <button className="link-button" disabled={busy} onClick={() => void run()}>{unlocked ? t("Sync now") : t("Try again")}</button>
      {picked && <Modal title={picked.action.label} close={() => { if (!busy) reset(); }}>
        <strong dir="auto">{picked.title}</strong>
        <p>{picked.action.detail}</p>
        {inviting && <label>{t("Email")}<input type="email" autoComplete="off" value={recipient} onChange={e => setRecipient(e.target.value)} disabled={busy} /></label>}
        <div className="modal-actions">
          <button className="secondary" disabled={busy} onClick={reset}>{t("Cancel")}</button>
          <button className="primary" disabled={busy || (inviting && !recipient.includes("@"))} onClick={() => void run(picked.action.request)}>{picked.action.label}</button>
        </div>
      </Modal>}
      {issued?.invitation && <Modal title={t("Shared budgets")} close={() => setIssued(undefined)}>
        <p>{issued.notice}</p>
        <textarea readOnly rows={4} aria-label={panel?.join || t("Shared budgets")} dir="ltr" value={issued.invitation} onFocus={e => e.target.select()} />
        <div className="modal-actions">
          <button className="secondary" onClick={() => void navigator.clipboard.writeText(issued.invitation!).then(() => setCopied(true), () => setError(t("Couldn't copy the code. Select it and copy it yourself.")))}>{copied ? t("Copied") : t("Copy")}</button>
          <button className="primary" onClick={() => setIssued(undefined)}>{t("Done")}</button>
        </div>
      </Modal>}
    </>}
  </section>;
}
