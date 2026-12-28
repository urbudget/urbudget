import { useCallback, useEffect, useRef, useState } from "react";
import { ChevronDown, Check, Link2, MoreHorizontal, Plus, UserPlus, Users } from "lucide-react";
import { engineCall } from "./engineCall";
import { errorText } from "./format";
import { Modal } from "./forms";
import { getLanguage, t } from "./i18n";
import { QrImage, type Qr } from "./QrImage";
import { BusySpinner, Menu, SlowSpinner, useToast, usePageData, type MenuItem } from "./ui";

/** What can be done, in the engine's words (sharing/panel.rs). Without a `confirm` it is done at
 *  once; with one it is asked about first, `detail` saying what follows from it. */
type Action = { label: string; detail?: string; confirm?: string; destructive?: boolean; request: { action: string; role?: string; grant?: string } };
type Row = { title: string; role?: string; info: string; about?: string | null; tag?: string | null; note?: string | null; actions: Action[] };
type Shared = Row & { needsPlan?: boolean; uid?: string; id?: string | null; shared: boolean; summary?: string; people: Row[] };
type Panel = { rows: Shared[]; notice?: string; join?: string | null; setup: string };
/** An invitation to pass on. It holds a secret, so it is only ever in this component's state. */
type Issued = { invitation: string; message: string; notice: string; person: string; qr: Qr };
type Reply = Partial<Issued> & { preview?: Row; needsSync?: boolean };
/** The one window open: a question, the invite form, an invitation to send, or joining. */
type Step =
  | { kind: "ask"; action: Action; then: () => void; back?: Step }
  | { kind: "invite"; budget: Shared }
  | { kind: "issued"; invitation: Issued }
  | { kind: "join" }
  | { kind: "answer"; preview: Row };
type Props = {
  email: string;
  unlocked: boolean;
  /** Each sync pass, so what others did (joined, left) shows without asking. */
  passAt?: string;
  /** The budget open now, and opening another: a budget someone shared starts here. */
  budgetId?: string;
  sharingId?: string;
  open?: (id: string) => Promise<void>;
  /** Reads the account again, and syncs when `sync`. */
  changed: (sync: boolean) => Promise<void>;
};

const find = (row: Row, action: string, role?: string) => row.actions.find((a) => a.request.action === action && (!role || a.request.role === role));
const ROLES = ["viewer", "editor"] as const;

/**
 * Budgets shared with other people: who is in each, inviting them, and joining someone else's.
 * The caller keys this by signed-in email.
 */
export function Household({ email, unlocked, passAt, budgetId, sharingId, open, changed }: Props) {
  const toast = useToast();
  const read = usePageData<Panel>("household", `${email} ${unlocked}`, () => engineCall<Panel>("sync_household", { forEmail: email }), [passAt], { service: true });
  const panel = read.data;
  const [step, setStep] = useState<Step>();
  /** What is being done: a request's action and whom it's about. */
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const [code, setCode] = useState("");
  /** An invitation accepted before sync was set up here: joining finishes by itself after. */
  const [held, setHeld] = useState("");
  const [recipient, setRecipient] = useState("");
  const [role, setRole] = useState<string>("viewer");
  const [sharing, setSharing] = useState(false);
  const shareButton = useRef<HTMLButtonElement>(null);
  const version = useRef(0);

  const close = () => {
    setStep(undefined);
    setError("");
    setRecipient("");
    setRole("viewer");
    setCode("");
  };
  // Locked, or gone: nothing asked before counts, and an invitation on show is put away.
  useEffect(() => {
    close();
    setBusy("");
    return () => void ++version.current;
  }, [unlocked]);

  /** Sends one request; undefined when it failed (said where it was asked) or no longer matters. */
  const send = useCallback(async (request: Action["request"], more: Record<string, unknown> = {}): Promise<Reply | undefined> => {
    const current = version.current;
    setBusy(`${request.action} ${request.grant ?? ""}`);
    setError("");
    try {
      const reply = await engineCall<Reply>("sync_membership", { ...request, ...more, forEmail: email });
      return version.current === current ? reply : undefined;
    } catch (e) {
      if (version.current === current) setError(errorText(e));
    } finally {
      if (version.current === current) setBusy("");
    }
  }, [email]);
  /** After a change: sync carries it to everyone, then this reads who is in again. */
  const settle = async (sync = unlocked) => {
    const current = version.current;
    await changed(sync);
    if (version.current !== current) return;
    const fresh = await engineCall<Panel>("sync_household", { forEmail: email });
    if (version.current !== current) return;
    read.set(fresh);
    return fresh;
  };
  /** The same, holding what was pressed as busy until the list says how it is now. */
  const settled = async (request: Action["request"], sync?: boolean) => {
    const current = version.current;
    setBusy(`${request.action} ${request.grant ?? ""}`);
    try {
      await settle(sync);
    } catch (e) {
      if (version.current === current) toast({ message: errorText(e), tone: "error" });
    } finally {
      if (version.current === current) setBusy("");
    }
  };

  const act = async (action: Action) => {
    if (busy) return;
    const reply = await send(action.request);
    if (!reply) return;
    if (reply.invitation) return setStep({ kind: "issued", invitation: reply as Issued });
    close();
    await settled(action.request);
  };
  /** Does it, or asks first when it has a question. */
  const start = (action: Action, then = () => void act(action), back?: Step) => {
    setError("");
    if (action.confirm) setStep({ kind: "ask", action, then, back });
    else then();
  };
  /** Shares a budget, then opens the invite form: nobody shares one to stop there. */
  const share = async (budget: Shared, action: Action) => {
    if (busy) return;
    if (!(await send(action.request))) return;
    const current = version.current;
    setBusy("promote");
    try {
      // The first pass makes it a shared budget; another may be needed before it takes people.
      for (let pass = 0; pass < 3; pass++) {
        const fresh = (await settle(true))?.rows.find((r) => r.uid === budget.uid);
        if (version.current !== current) return;
        if (fresh && find(fresh, "invite")) return setStep({ kind: "invite", budget: fresh });
      }
      close();
    } catch (e) {
      if (version.current === current) setError(errorText(e));
    } finally {
      if (version.current === current) setBusy("");
    }
  };
  const invite = async (budget: Shared) => {
    const action = find(budget, "invite", role);
    if (!action || busy) return;
    const reply = await send(action.request, { email: recipient.trim() });
    if (!reply?.invitation) return;
    close();
    setStep({ kind: "issued", invitation: reply as Issued });
    await settled(action.request);
  };
  const review = async () => {
    const reply = await send({ action: "preview" }, { invitation: code.trim() });
    if (reply?.preview) setStep({ kind: "answer", preview: reply.preview });
  };
  const answer = async (action: Action, invitation: string) => {
    const current = version.current;
    const reply = await send(action.request, { invitation });
    if (!reply) {
      // A failed answer invalidates the preview. A pending setup has its
      // own retry flow, and a replaced session must not reopen the dialog.
      if (version.current === current && step?.kind === "answer") setStep({ kind: "join" });
      return;
    }
    close();
    setHeld(reply.needsSync ? invitation : "");
    if (action.request.action === "accept" && !reply.needsSync) toast({ message: t("You've joined. The budget opens here once its owner's device has synced."), tone: "success" });
    await settled(action.request, unlocked && !reply.needsSync);
  };
  // Sync was set up for an invitation already accepted: that finishes it.
  const finish = () => void answer({ label: "", request: { action: "accept" } }, held);
  useEffect(() => {
    if (held && unlocked) finish();
  }, [unlocked]);

  // Target the chosen library entry without opening it or changing the active ledger.
  const selected = sharingId ?? budgetId;
  const focusRow = useRef<HTMLElement>(null);
  const focused = useRef(false);
  useEffect(() => {
    if (sharingId && focusRow.current && !focused.current) {
      focused.current = true;
      focusRow.current.focus({ preventScroll: true });
      focusRow.current.scrollIntoView?.({ block: "nearest" });
    }
  }, [panel, sharingId]);
  const shared = panel?.rows.filter((r) => r.shared)
    .sort((a,b) => Number(b.id === selected) - Number(a.id === selected)) ?? [];
  const shareable = panel?.rows.filter((r) => !r.shared) ?? [];

  const personRow = (person: Row) => {
    const roleAction = find(person, "role");
    const show = find(person, "code");
    const rest = person.actions.filter((a) => a !== roleAction && a !== show);
    return (
      <PersonRow
        key={person.title}
        person={person}
        busy={!!busy}
        working={!!busy && busy.endsWith(` ${person.actions[0]?.request.grant}`)}
        role={roleAction && { action: roleAction, change: () => start(roleAction) }}
        show={show && { label: show.label, open: () => void act(show) }}
        more={rest.map((a) => ({ label: a.label, danger: a.destructive, onSelect: () => start(a) }))}
      />
    );
  };
  const card = (budget: Shared) => {
    const mine = budget.role === "owner";
    const canInvite = !!find(budget, "invite");
    return (
      <article className="household-budget" ref={sharingId && budget.id === sharingId ? focusRow : undefined}
        tabIndex={sharingId && budget.id === sharingId ? -1 : undefined} key={budget.uid ?? budget.title} aria-label={budget.title}>
        <div className="setting-row">
          <span>
            <strong><bdi>{budget.title}</bdi></strong>
            <small>{[budget.info, budget.summary].filter(Boolean).join(" · ")}</small>
            {budget.about && <small>{budget.about}</small>}
            {budget.note && <small className="warning-text">{budget.note}</small>}
            {budget.needsPlan && (
              <button type="button" className="link-button" onClick={() => document.querySelector('[data-search-anchor="settings.billing"]')?.scrollIntoView({ block: "center" })}>
                {t("View Sync plans")}
              </button>
            )}
          </span>
          <span className="sync-actions">
            {!mine && open && budget.id && budget.id !== budgetId && (
              <button className="secondary" disabled={!!busy} onClick={() => void open(budget.id!).catch((e) => toast({ message: errorText(e), tone: "error" }))}>{t("Open")}</button>
            )}
            {canInvite && (
              <button className="secondary" disabled={!!busy} onClick={() => { setError(""); setStep({ kind: "invite", budget }); }}>
                <UserPlus size={14} /> {t("Invite someone")}
              </button>
            )}
            {budget.actions.filter((a) => a.request.action !== "invite").map((a) => (
              <button key={a.label} className={a.request.action === "consent" ? "primary" : `secondary${a.destructive ? " danger-text" : ""}`} disabled={!!busy} onClick={() => start(a)}>
                {a.label}
              </button>
            ))}
          </span>
        </div>
        {mine && budget.people.length > 0 && (
          <ul className="household-people" aria-label={t("People in {budget}", { budget: budget.title })}>
            <li className="setting-row">
              <Avatar name={email} />
              <span className="household-who">
                <strong><bdi>{email}</bdi></strong>
                <small>{t("You")}</small>
              </span>
              <span className="household-role">{budget.info}</span>
            </li>
            {budget.people.map(personRow)}
          </ul>
        )}
      </article>
    );
  };

  const failed = error && <p role="alert" className="notice error">{error}</p>;
  return (
    <section className="panel household" data-search-anchor="settings.sharing">
      <div className="panel-title">
        <h2><Users size={18} /> {t("Shared budgets")}</h2>
        <span className="sync-actions">
          <BusySpinner busy={!!busy && !step} />
          {panel?.join && <button className="secondary" disabled={!!busy} onClick={() => { close(); setStep({ kind: "join" }); }}><Link2 size={14} /> {t("Join a budget")}</button>}
          {shareable.length > 0 && <button ref={shareButton} className="secondary" aria-haspopup="menu" aria-expanded={sharing} disabled={!!busy} onClick={() => setSharing(!sharing)}><Plus size={14} /> {t("Share a budget")}</button>}
        </span>
      </div>
      {shared.length === 0 && <p className="help">{t("Budget together with people you trust. Shared budgets stay end-to-end encrypted, and only the owner needs a Sync plan.")}</p>}
      {held && !unlocked && <p className="notice" role="status">{panel?.setup}</p>}
      {panel?.notice && !held && <p className="help" role="status">{panel.notice}</p>}
      {read.error && <p role="alert" className="notice error"><span>{read.error}</span> <button className="secondary" onClick={read.reload}>{t("Try again")}</button></p>}
      {!step && failed}
      {held && unlocked && error && <button className="secondary" disabled={!!busy} onClick={finish}>{t("Finish joining")}</button>}
      {!panel && !read.error && <SlowSpinner label={t("Shared budgets")} />}
      {shared.map(card)}
      <Menu open={sharing} onClose={() => setSharing(false)} anchor={shareButton} placement="bottom-end" label={t("Share a budget")} items={shareable.map((budget) => {
        const promote = find(budget, "promote");
        return { label: budget.title, detail: promote ? undefined : budget.note ?? undefined, disabled: !promote, onSelect: () => promote && start(promote, () => void share(budget, promote)) };
      })} />

      {step?.kind === "ask" && (
        <Modal title={step.action.confirm!} close={() => { if (!busy) step.back ? setStep(step.back) : close(); }}>
          <p>{step.action.detail}</p>
          {failed}
          <div className="modal-actions">
            <button className="secondary" disabled={!!busy} onClick={() => step.back ? setStep(step.back) : close()}>{t("Cancel")}</button>
            <button className={step.action.destructive ? "danger" : "primary"} disabled={!!busy} onClick={step.then}><BusySpinner busy={!!busy} /> {step.action.label}</button>
          </div>
        </Modal>
      )}
      {step?.kind === "invite" && (
        <Modal title={t("Invite to “{budget}”", { budget: step.budget.title })} close={() => { if (!busy) close(); }}>
          <form className="household-form" onSubmit={(e) => { e.preventDefault(); void invite(step.budget); }}>
            <label>
              {t("Their email")}
              <input type="email" autoComplete="off" autoFocus value={recipient} onChange={(e) => setRecipient(e.target.value)} disabled={!!busy} />
              <small className="help">{t("The one they sign in to UrBudget with. The invitation works only for them.")}</small>
            </label>
            <fieldset className="choice-list" disabled={!!busy}>
              <legend>{t("What they can do")}</legend>
              {ROLES.map((r) => find(step.budget, "invite", r)).map((a) => a && (
                <label key={a.request.role} className={`choice${role === a.request.role ? " selected" : ""}`}>
                  <input type="radio" name="household-role" checked={role === a.request.role} onChange={() => setRole(a.request.role!)} />
                  <span><strong>{a.label}</strong><small>{a.detail}</small></span>
                </label>
              ))}
            </fieldset>
            {failed}
            <div className="modal-actions">
              <button type="button" className="secondary" disabled={!!busy} onClick={close}>{t("Cancel")}</button>
              <button className="primary" disabled={!!busy || !/\S@\S/.test(recipient)}><BusySpinner busy={!!busy} /> {t("Create invitation")}</button>
            </div>
          </form>
        </Modal>
      )}
      {step?.kind === "issued" && <Invitation {...step.invitation} close={close} />}
      {step?.kind === "join" && (
        <Modal title={t("Join a budget")} close={() => { if (!busy) close(); }}>
          <form className="household-form" onSubmit={(e) => { e.preventDefault(); void review(); }}>
            <label>
              {t("Paste the invitation you were sent")}
              <textarea rows={5} autoFocus spellCheck={false} autoComplete="off" maxLength={8192} value={code} onChange={(e) => { setCode(e.target.value); setError(""); }} disabled={!!busy} />
              <small className="help">{t("The whole message is fine. You'll see who it's from before you join.")}</small>
            </label>
            {failed}
            <div className="modal-actions">
              <button type="button" className="secondary" disabled={!!busy} onClick={close}>{t("Cancel")}</button>
              <button className="primary" disabled={!!busy || !code.trim()}><BusySpinner busy={!!busy} /> {t("Continue")}</button>
            </div>
          </form>
        </Modal>
      )}
      {step?.kind === "answer" && (
        <Modal title={t("{person} invited you", { person: step.preview.title })} close={() => { if (!busy) close(); }}>
          <p><strong>{step.preview.info}</strong><br />{step.preview.about}</p>
          <p className="help household-note">{step.preview.note}</p>
          {failed}
          <div className="modal-actions">
            {[...step.preview.actions].reverse().map((a) => (
              <button key={a.label} className={a.request.action === "accept" ? "primary" : "secondary"} disabled={!!busy} onClick={() => start(a, () => void answer(a, code.trim()), step)}>
                <BusySpinner busy={busy.startsWith(a.request.action)} /> {a.label}
              </button>
            ))}
          </div>
        </Modal>
      )}
    </section>
  );
}

function Avatar({ name }: { name: string }) {
  return <span className="household-avatar" aria-hidden="true">{[...name.trim()][0]?.toLocaleUpperCase(getLanguage())}</span>;
}

function PersonRow({ person, busy, working, role, show, more }: {
  person: Row;
  busy: boolean;
  working: boolean;
  role?: { action: Action; change: () => void };
  show?: { label: string; open: () => void };
  more: MenuItem[];
}) {
  const roleButton = useRef<HTMLButtonElement>(null);
  const moreButton = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState<"role" | "more">();
  const roles: MenuItem[] = ROLES.map((r) => r === person.role
    ? { label: person.info, detail: person.about ?? undefined, icon: <Check size={14} />, onSelect: () => {} }
    : { label: role?.action.label ?? "", detail: role?.action.detail, onSelect: () => role?.change() });
  return (
    <li className="setting-row">
      <Avatar name={person.title} />
      <span className="household-who">
        <strong><bdi>{person.title}</bdi>{person.tag && <em className="household-tag">{person.tag}</em>}</strong>
        {person.note && <small>{person.note}</small>}
      </span>
      <span className="sync-actions">
        <BusySpinner busy={working} />
        {role ? (
          <button ref={roleButton} className="secondary" aria-haspopup="menu" aria-expanded={open === "role"} aria-label={t("{person}: {role}. Change role", { person: person.title, role: person.info })} disabled={busy} onClick={() => setOpen("role")}>
            {person.info} <ChevronDown size={14} />
          </button>
        ) : <span className="household-role">{person.info}</span>}
        {show && <button className="secondary" disabled={busy} onClick={show.open}>{show.label}</button>}
        {more.length > 0 && <button ref={moreButton} className="icon-button" aria-haspopup="menu" aria-expanded={open === "more"} aria-label={t("More for {person}", { person: person.title })} title={t("More")} disabled={busy} onClick={() => setOpen("more")}><MoreHorizontal size={16} /></button>}
      </span>
      <Menu open={open === "role"} onClose={() => setOpen(undefined)} anchor={roleButton} placement="bottom-end" items={roles} label={t("What they can do")} />
      <Menu open={open === "more"} onClose={() => setOpen(undefined)} anchor={moreButton} placement="bottom-end" items={more} label={t("More for {person}", { person: person.title })} />
    </li>
  );
}

/** An invitation to send, or to scan when the two are together. It can be shown again until it's used. */
function Invitation({ person, message, notice, qr, close }: Issued & { close: () => void }) {
  const [copied, setCopied] = useState<boolean>();
  const text = useRef<HTMLTextAreaElement>(null);
  return (
    <Modal title={t("Invitation for {person}", { person })} close={close}>
      <p>{notice}</p>
      <textarea ref={text} className="household-message" readOnly rows={5} aria-label={t("Invitation")} dir="auto" value={message} />
      <div className="pairing household-scan">
        <QrImage qr={qr} label={t("QR code of the invitation")} />
        <p className="help">{t("Together now? They can scan this in UrBudget on their phone, under Join a budget.")}</p>
      </div>
      {copied === false && <p role="alert" className="notice error">{t("Couldn't copy the code. Select it and copy it yourself.")}</p>}
      <div className="modal-actions">
        <button className="secondary" onClick={close}>{t("Done")}</button>
        <button className="primary" autoFocus onClick={() => void navigator.clipboard.writeText(message).then(() => setCopied(true), () => { setCopied(false); text.current?.select(); })}>{copied ? t("Copied") : t("Copy invitation")}</button>
      </div>
    </Modal>
  );
}
