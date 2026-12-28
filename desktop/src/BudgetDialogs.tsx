import { Fragment, useEffect, useRef, useState } from "react";
import { CloudOff, FilePenLine, FolderOpen, Trash2, Users } from "lucide-react";
import { Modal } from "./forms";
import { CancelButton, Unsaved } from "./Unsaved";
import { api, type BudgetListing } from "./bridge";
import { BudgetFormatFields, type FormatValue } from "./BudgetFormatFields";
import { newBudget, type BudgetStart } from "./newBudget";
import { chosenTemplate, DEFAULT_TEMPLATE, TemplateSelect, useBudgetTemplates } from "./TemplatePicker";
import { errorText, numberFormatFor } from "./format";
import { BusyLabel, SlowSpinner, useOpenWhenReady, usePageData, useToast } from "./ui";
import { localDate, t, tn } from "./i18n";
import type { Budget } from "./types";
import { cloud } from "./cloud";
import { useAmountsHidden } from "./ui/privacy";
import { groupedBudgets } from "./budgetAccess";
import { libraryCall } from "./bridge";
import { editorDrafts, discardEditorDraft, type EditorDraft } from "./editorCheckpoint";
import { localeDefaults } from "./locale";
import { writeMark } from "./setup";

/**
 * Creates a budget file and opens it. The dialog doesn't offer the setup walkthrough itself: a
 * budget it makes with no accounts opens on the page that does (Welcome), and its setup card
 * follows it from there (SetupCard).
 */
export function NewBudgetDialog({
  current,
  close,
  open,
}: {
  /** The open budget, and Fresh Start from it (the engine's, once the window's edits are saved). */
  current?: { budget: Budget; freshStart: (name: string, localOnly: boolean) => Promise<string> };
  close: () => void;
  /** Switches to the new budget (saving the open one first). */
  open: (id: string) => Promise<void>;
}) {
  const [name, setName] = useState("");
  const [localOnly, setLocalOnly] = useState(false);
  // The open budget's currency and formats; with none open, the device's, as a first launch has them.
  const [format, setFormat] = useState<FormatValue>(() =>
    current
      ? {
          currency: current.budget.currency,
          numberFormat: numberFormatFor(current.budget.currency, current.budget.numberFormat),
          dateFormat: current.budget.dateFormat ?? "iso",
        }
      : localeDefaults(),
  );
  const [start, setStart] = useState<BudgetStart>("template");
  const templates = useBudgetTemplates();
  const [templateId, setTemplateId] = useState(DEFAULT_TEMPLATE);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const pending = useRef(false);
  const [created, setCreated] = useState<string | null>(null);
  const options: [BudgetStart, string, string][] = [
    ["template", t("Categories from a template"), templates?.find((x) => x.id === templateId)?.summary ?? ""],
    ["blank", t("Empty"), t("No accounts or categories.")],
    [
      "copy",
      t("Start over from “{budget}”", { budget: current?.budget.name ?? "" }),
      t("Keeps the same currency, balances, pending and future transactions, categories, targets, payees, rules and schedules. Settled history is removed; bank accounts need linking again."),
    ],
  ];
  return (
    <Modal title={t("New budget")} close={() => { if (!pending.current) close(); }}>
      {/* Once it's made there's nothing left to lose: only opening it is left. */}
      {!created && <Unsaved draft={[name, localOnly, format, start, templateId]} />}
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          if (pending.current) return;
          if (!name.trim()) return setError(t("Give the budget a name."));
          pending.current = true;
          setBusy(true);
          setError("");
          try {
            const template = start === "template" ? await chosenTemplate(templateId) : undefined;
            const id = created ?? (start === "copy" && current
              ? await current.freshStart(name.trim(), localOnly)
              : await api.createBudget(newBudget({ name, start, template, ...format }), localOnly));
            setCreated(id);
            // A fresh start is already set up: it's never offered the walkthrough.
            if (start === "copy") writeMark(id, { card: false });
            await open(id);
            close();
          } catch (e) {
            setError(errorText(e));
          } finally {
            pending.current = false;
            setBusy(false);
          }
        }}
      >
        <fieldset className="new-budget-fields" disabled={busy || created !== null} style={{ border: 0, margin: 0, padding: 0, display: "contents" }}>
        <label>
          {t("Budget name")}
          <input
            autoFocus
            required
            maxLength={200}
            placeholder={t("e.g. Household, Business, Travel 2027")}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <label className="checkbox-label"><input type="checkbox" checked={localOnly} onChange={e => setLocalOnly(e.target.checked)} />{t("Keep this budget only on this device")}</label>
        {/* A fresh start keeps the open budget's currency and formats (the engine copies them). */}
        {start !== "copy" && <BudgetFormatFields value={format} onChange={setFormat} />}
        <fieldset className="choice-list">
          <legend>{t("Start with")}</legend>
          {options.filter(([value]) => value !== "copy" || current).map(([value, title, help]) => (
            <label key={value} className={`choice${start === value ? " selected" : ""}`}>
              <input
                type="radio"
                name="start"
                value={value}
                checked={start === value}
                onChange={() => setStart(value)}
              />
              <span>
                <strong>{title}</strong>
                {value === "template" && start === "template"
                  ? <TemplateSelect value={templateId} onChange={setTemplateId} templates={templates} caption={false} />
                  : help && <small>{help}</small>}
              </span>
            </label>
          ))}
        </fieldset>
        </fieldset>
        {created && <p className="muted">{t("Your new budget was created. Retry opening it after resolving the error, or find it later in Budgets.")}</p>}
        {error && (
          <p className="form-error" role="alert">
            {error}
          </p>
        )}
        <div className="modal-actions">
          <CancelButton disabled={busy} />
          <button className="primary" disabled={busy}>
            <BusyLabel busy={busy} idle={created ? t("Open created budget") : t("Create budget")} working={created ? t("Opening…") : t("Creating…")} />
          </button>
        </div>
      </form>
    </Modal>
  );
}

/** A budget in Trash that's only on this device, or a copy kept after a reset or a deletion elsewhere:
 * it can be deleted for good. One in the account stays until its deletion has synced. */
const onDeviceOnly = (b: BudgetListing) => ["trashed", "recovery"].includes(b.lifecycle ?? "") && b.scope !== "account";
/** What Empty Trash deletes: a kept copy is deleted on its own, by its row. */
const emptied = (b: BudgetListing) => b.lifecycle === "trashed" && b.scope !== "account";

/** One account library, including downloads and recoverable trash. */
export function ManageBudgetsDialog({ close, open, onNew, changed, onSharing }: {
  close: () => void; open: (id: string) => Promise<void>; onNew?: () => void; changed?: () => Promise<void>;
  /** Where budgets are shared: a shared one says who it's shared with there. */
  onSharing?: (id: string) => void;
}) {
  const toast = useToast();
  // The library, and whether sync's settings add a choice to its rows, as last read (ui/page.tsx):
  // the dialog opens on them at once, reading the library again every few seconds while it's open.
  const library = usePageData<BudgetListing[]>("budgetLibrary", "", () => api.listBudgets(), [], { service: true });
  const hidden = useAmountsHidden();
  const [destination, setDestination] = useState("");
  const [discarding, setDiscarding] = useState<EditorDraft | null>(null);
  const budgets = library.data ? groupedBudgets(library.data) : null;
  const setBudgets = library.set;
  // Saved work first, then the person's own, the ones shared with them, and Trash.
  const groups = (budgets ?? []).reduce<{ title: string; rows: BudgetListing[] }[]>((of, b) => {
    const title = b.groupTitle ?? "";
    if (of[of.length - 1]?.title === title) of[of.length - 1].rows.push(b);
    else of.push({ title, rows: [b] });
    return of;
  }, []);
  const reviewing = budgets?.find(b => b.id === destination && !b.closed && b.lifecycle !== "trashed" && !b.updateRequired);
  const backToList = () => { setDestination(""); setDrafts(null); setDiscarding(null); };
  const [confirm, setConfirm] = useState<BudgetListing | null>(null);
  // Asked before a budget is deleted for good, or ("trash") all of those Trash holds here.
  const [purging, setPurging] = useState<BudgetListing | "trash" | null>(null);
  const [busy, setBusy] = useState(false);
  const syncing = usePageData<boolean>("automaticLibrary", "", async () => (await cloud.status()).sync.protocol === 2, [], { service: true });
  const automaticLibrary = !!syncing.data;
  const [selected, setSelected] = useState<string[]>([]);
  const [drafts, setDrafts] = useState<EditorDraft[] | null>(null);
  /** Whether sync's settings have been read (or couldn't be): they add a choice to some rows. */
  const readSync = syncing.data !== undefined || !!syncing.error;
  const fail = (e: unknown) => toast({ message: errorText(e), tone: "error" });
  useEffect(() => {
    // Opened again on what it had, read afresh as it opens (a service read), then every few seconds.
    const timer = setInterval(library.reload, 3000);
    return () => clearInterval(timer);
  }, []);
  // A read that fails says so, once for each failure.
  useEffect(() => { if (library.error) fail(library.error); }, [library.error]);
  useEffect(() => { if (syncing.error) fail(syncing.error); }, [syncing.error]);
  const [lockedCopy, setLockedCopy] = useState<BudgetListing | null>(null);
  const [previousSecret, setPreviousSecret] = useState("");
  useEffect(() => {
    if (lockedCopy && !budgets?.some(row => row.id === lockedCopy.id && row.accountId === lockedCopy.accountId && row.previousKey && !row.closed)) {
      setLockedCopy(null);
      setPreviousSecret("");
    }
  }, [budgets, lockedCopy]);
  const action = async (kind: "trash" | "restore" | "evict" | "recover" | "purge", entry: BudgetListing) => {
    if (busy) return;
    setBusy(true);
    try {
      const result = entry.previousKey && kind === "recover"
        ? await api.libraryAction(kind, entry.id, previousSecret)
        : await api.libraryAction(kind, entry.id);
      setLockedCopy(null);
      setBudgets(result.library.entries);
      setConfirm(null);
      setPurging(null);
      if (kind === "recover" && result.recoveredId) {
        setDestination(result.recoveredId);
        setDrafts(await editorDrafts(result.recoveredId));
      }
      await changed?.();
    } catch (e) { fail(e); } finally { setPreviousSecret(""); setBusy(false); }
  };
  const emptyTrash = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const { library: left, deleted, failed } = await api.emptyTrash();
      setBudgets(left.entries);
      setPurging(null);
      if (failed.length) fail(failed[0].error);
      else toast({ message: tn(deleted, "{count} budget deleted", "{count} budgets deleted"), tone: "success" });
      await changed?.();
    } catch (e) { fail(e); } finally { setBusy(false); }
  };
  const inTrash = budgets?.filter(emptied).length ?? 0;
  // It opens once the list and sync's settings are read (a few ms), so it doesn't open empty and
  // then grow, and then grow again; if they take longer, it opens and says it's reading them.
  const shown = useOpenWhenReady(budgets !== null && readSync);
  if (!shown) return null;
  return <Modal title={t("Budgets")} close={() => { if (!busy) close(); }}>
    {lockedCopy ? <form onSubmit={event => { event.preventDefault(); void action("recover", lockedCopy); }}>
      <label>{t("Enter the previous sync passphrase or recovery code to open this local copy.")}
        <input type="password" autoComplete="off" value={previousSecret} autoFocus
          onChange={event => setPreviousSecret(event.target.value)} disabled={busy} />
      </label>
      <div className="modal-actions">
        <button type="button" className="secondary" disabled={busy}
          onClick={() => { setPreviousSecret(""); setLockedCopy(null); }}>{t("Cancel")}</button>
        <button type="submit" disabled={busy || !previousSecret}>{t("Recover as a copy")}</button>
      </div>
    </form> : confirm ? <>
      <p>{confirm.scope === "account" ? t("Move this budget to Trash on all devices? You can restore it from Trash.") : t("Move this local budget to Trash? You can restore it later.")}</p>
      <strong>{confirm.name}</strong>
      <div className="modal-actions">
        <button className="secondary" disabled={busy} onClick={() => setConfirm(null)}>{t("Cancel")}</button>
        <button className="danger" disabled={busy} onClick={() => void action("trash", confirm)}>{t("Move to Trash")}</button>
      </div>
    </> : purging ? <>
      <p><strong>{purging === "trash" ? t("Empty Trash?") : t("Delete {arg1} permanently?", { arg1: purging.name })}</strong></p>
      <p>{purging === "trash"
        ? tn(inTrash, "{count} budget is deleted from this device with its backups and assistant chats. This can't be undone.", "{count} budgets are deleted from this device with their backups and assistant chats. This can't be undone.")
        : t("It's deleted from this device with its backups and assistant chats. This can't be undone.")}</p>
      <div className="modal-actions">
        <button className="secondary" disabled={busy} onClick={() => setPurging(null)}>{t("Cancel")}</button>
        <button className="danger" disabled={busy} onClick={() => void (purging === "trash" ? emptyTrash() : action("purge", purging))}>
          {purging === "trash" ? t("Empty Trash") : t("Delete permanently")}
        </button>
      </div>
    </> : <>
      {!reviewing && <>
      {groups.map(({ title, rows }, at) => <Fragment key={title || at}>
      {title && groups.length > 1 && <h3 className="budget-list-title">{title}</h3>}
      <ul className="budget-list">{rows.map((b) => {
        const trashed = b.lifecycle === "trashed" || b.lifecycle === "purged";
        const recovery = b.lifecycle === "recovery";
        const readable = !b.closed;
        const manageable = b.access?.canManage !== false;
        const online = b.availability === "remote" || b.availability === "evicted";
        const resuming = trashed && b.status === "waiting";
        return <li key={b.id} className={b.current ? "current" : ""}>
          <div>
            <strong>{b.name}{b.copyLabel && " · " + b.copyLabel}</strong>
            <small>{readable && b.access?.roleLabel && <>{b.access.roleLabel} · </>}{b.updateRequired ? t("Needs a newer UrBudget") : resuming ? t("Waiting to sync") : trashed ? t("In Trash") : b.closed ? t("Sync paused") : b.lifecycle === "recovery" ? t("Recovered local changes") : b.pending ? t("Waiting to sync") : online ? t("Available online") : b.missing ? t("File not found") : b.scope === "local" ? t("Saved on this device") : b.current ? t("Open now") : b.lastOpened ? t("Opened {date}", { date: localDate(new Date(b.lastOpened)) }) : b.currency}</small>
            {/* Brief 01: made by a newer UrBudget, it stays closed here; every other budget still opens. */}
            {b.updateRequired && !trashed && <small className="muted">{t("Update UrBudget on this device to open this budget. Your other budgets stay available.")}</small>}
            {!recovery && automaticLibrary && b.scope === "local" && !trashed && <label><input type="checkbox" checked={selected.includes(b.id)} onChange={(e) => setSelected((ids) => e.target.checked ? [...ids, b.id] : ids.filter((id) => id !== b.id))} />{t("Add to account sync")}</label>}
          </div>
          <div className="row-actions">
            {readable && !trashed && !recovery && !b.current && !b.updateRequired && (!b.missing || online) && <button className="secondary" disabled={busy} onClick={async () => { setBusy(true); try { await open(b.id); close(); } catch (e) { fail(e); } finally { setBusy(false); } }}>{t("Open")}</button>}
            {readable && manageable && b.lifecycle === "trashed" && !resuming && <button className="secondary" disabled={busy} onClick={() => void action("restore", b)}>{t("Restore")}</button>}
            {((recovery && readable) || (readable && manageable && trashed && !b.missing)) && <button className="secondary" disabled={busy} onClick={() => b.previousKey ? setLockedCopy(b) : void action("recover", b)}>{t("Recover as a copy")}</button>}
            {onDeviceOnly(b) && <button className="secondary danger-text" disabled={busy} onClick={() => setPurging(b)}>{t("Delete permanently")}</button>}
            {readable && !recovery && !trashed && !online && !b.missing && !b.updateRequired && b.access?.canWrite !== false &&
              <button className="icon-button" disabled={busy} title={t("Recover unfinished edits")} aria-label={t("Recover unfinished edits")} onClick={async () => {
                setBusy(true);
                try { setDrafts(await editorDrafts(b.id)); setDestination(b.id); }
                catch (e) { fail(e); } finally { setBusy(false); }
              }}><FilePenLine size={15} /></button>}
            {readable && b.access && !trashed && !recovery && onSharing && <button className="icon-button" title={t("Manage sharing")} aria-label={t("Manage sharing")} onClick={() => { close(); onSharing(b.id); }}><Users size={15} /></button>}
            {readable && manageable && b.path && !b.missing && !online && <button className="icon-button" title={t("Show in folder")} onClick={() => void api.reveal(b.path).catch(fail)}><FolderOpen size={15} /></button>}
            {readable && !recovery && !trashed && b.scope === "account" && !online && <button className="icon-button" disabled={busy || b.pending} title={t("Remove download")} aria-label={t("Remove download")} onClick={() => void action("evict", b)}><CloudOff size={15} /></button>}
            {!recovery && !trashed && manageable && <button className="icon-button" disabled={busy} title={t("Move to Trash")} aria-label={t("Delete {budget}", { budget: b.name })} onClick={() => setConfirm(b)}><Trash2 size={15} /></button>}
          </div>
        </li>;
      })}</ul>
      {rows.some(emptied) && <div className="empty-trash">
        <small>{t("Restore a budget, or delete it permanently.")}</small>
        <button className="secondary danger-text" disabled={busy} onClick={() => setPurging("trash")}>{t("Empty Trash")}</button>
      </div>}
      </Fragment>)}
      {!budgets && !library.error && <SlowSpinner wait={0} label={t("Budgets")} />}
      {budgets?.length === 0 && <p>{t("Your library is empty.")}</p>}
      {selected.length > 0 && <button disabled={busy} onClick={async () => { setBusy(true); try { await cloud.syncAdd(selected); setSelected([]); setBudgets(await api.listBudgets()); } catch (e) { fail(e); } finally { setBusy(false); } }}>{t("Add selected budgets to sync")}</button>}
      </>}
      {reviewing && <section className="saved-work">
        <h3>{reviewing.name}{reviewing.copyLabel && " · " + reviewing.copyLabel}</h3>
        {reviewing.recoveryCopy && <small>{t("Saved on this device")}</small>}
        {drafts && <>
        {drafts.length > 0 && <h4>{t("Unfinished edits")}</h4>}
        {!drafts.length && <p className="help">{t("No unfinished edits.")}</p>}
        {drafts.filter(d => d.budgetId === reviewing.id).map(draft => {
          const review = draft.review;
          const finish = async (save: boolean) => {
            if (busy) return;
            if (!save && discarding !== draft) { setDiscarding(draft); return; }
            setDiscarding(null);
            setBusy(true);
            try {
              if (save) {
                await libraryCall("editor_resume", { budgetId: draft.budgetId, id: draft.editorId, epoch: draft.epoch, revision: review?.revision });
                toast({message: t("Purchase saved in the private copy."), tone:"success"});
                await changed?.();
              } else await discardEditorDraft(draft);
              setDrafts(rows => rows?.filter(row => row !== draft) ?? null);
            } catch (e) { fail(e); } finally { setBusy(false); }
          };
          return <div key={draft.editorId}>
            {!hidden && <strong>{review?.summary}</strong>}<p className="help">{review?.note ?? t("These fields were saved before the editor closed. Review them and re-enter the changes you want to keep.")}</p>
            <div className="saved-work-actions">
            {discarding === draft && <button disabled={busy} onClick={() => setDiscarding(null)}>{t("Cancel")}</button>}
            {discarding !== draft && reviewing.recoveryCopy && !hidden && review?.canResume && <button className="primary" disabled={busy} onClick={() => void finish(true)}>{t("Save purchase in private copy")}</button>}
            <button className={discarding === draft ? "danger" : "secondary"} disabled={busy} onClick={() => void finish(false)}>{t("Discard these edits")}</button>
            </div>
          </div>;
        })}
        </>}
      </section>}
      <div className="modal-actions">
        {reviewing && <button className="secondary" disabled={busy} onClick={backToList}>{t("Back")}</button>}
        {reviewing?.recoveryCopy && !reviewing.current && <button disabled={busy} onClick={async () => {
          setBusy(true);
          try { await open(reviewing.id); close(); } catch (e) { fail(e); } finally { setBusy(false); }
        }}>{t("Open recovered copy")}</button>}
        <button className="secondary" disabled={busy} onClick={close}>{t("Close")}</button>{!reviewing && onNew && <button className="primary" disabled={busy} onClick={onNew}>{t("New budget…")}</button>}</div>
    </>}
  </Modal>;
}
