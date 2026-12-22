import { useEffect, useRef, useState, type FormEvent, type RefObject } from "react";
import { Bookmark, Check } from "lucide-react";
import { Menu, Popover, useToast, type MenuItem } from "./ui";
import { Modal } from "./forms";
import { today } from "./types";
import type { Budget } from "./types";
import {
  canWriteViews,
  deleteView,
  loadViews,
  problemsOf,
  renameView,
  saveView,
  savedByNewer,
  showsView,
  stateOf,
  storeViews,
  updateView,
  withoutProblems,
  type SavedView,
  type ViewProblem,
  type ViewScope,
  type ViewState,
} from "./savedViews";
import { msg, t } from "./i18n";

/** Today's date, kept current: on a timer, and when the window comes back (after sleep, say). */
export function useToday() {
  const [day, setDay] = useState(today);
  useEffect(() => {
    const check = () => setDay(today());
    const timer = setInterval(check, 60_000);
    const visible = () => document.visibilityState === "visible" && check();
    window.addEventListener("focus", check);
    document.addEventListener("visibilitychange", visible);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", check);
      document.removeEventListener("visibilitychange", visible);
    };
  }, []);
  return day;
}

const PROBLEMS: Record<ViewProblem, string> = {
  account: msg("An account it uses was deleted or merged."),
  category: msg("A category it uses was deleted or merged."),
  subcategory: msg("A subcategory it uses is gone."),
  unreadable: msg("It has a filter this version of UrBudget can't use."),
  newer: msg("A newer version of UrBudget saved it. Update UrBudget to open it."),
};

/**
 * The register toolbar's Views button: a menu of the budget's saved views, with Save, Update,
 * Rename and Delete for the one open (savedViews.ts). Opening a view on another account goes there.
 */
export function SavedViewsButton({
  scope,
  budget,
  state,
  opened,
  savable = true,
  refusal,
  elsewhere = true,
  onApply,
}: {
  /** The open budget and profile, or null while the profile isn't known yet. */
  scope: ViewScope | null;
  budget: Budget;
  /** What the register shows now. */
  state: ViewState;
  /** A view the register was opened on (from another account's register), to mark as open. */
  opened?: string;
  /** False while the register shows what a view can't keep (a report's transactions). */
  savable?: boolean;
  /** Why the register's list can't be saved, said beside Save view (search's list of transactions). */
  refusal?: string;
  /** Whether a view of another account can open (its register is reachable from here). */
  elsewhere?: boolean;
  /** Shows a view's state: in this register, or on another account's. */
  onApply: (id: string, state: ViewState) => void;
}) {
  const toast = useToast();
  const button = useRef<HTMLButtonElement>(null);
  const key = scope ? `${scope.profile}:${scope.budget}` : "";
  const [views, setViews] = useState<SavedView[]>(() => (scope ? loadViews(scope) : []));
  const [current, setCurrent] = useState<string | null>(opened ?? null);
  const [menu, setMenu] = useState(false);
  const [naming, setNaming] = useState<"save" | "rename" | null>(null);
  const [repairing, setRepairing] = useState<{ view: SavedView; problems: ViewProblem[] } | null>(null);
  // Another budget or profile: its own list, and no view open.
  useEffect(() => {
    setViews(scope ? loadViews(scope) : []);
    setCurrent(null);
  }, [key]);
  useEffect(() => setCurrent(opened ?? null), [opened]);
  const reload = () => scope && setViews(loadViews(scope));
  const open = views.find((v) => v.id === current) ?? null;
  const changed = !!open && !showsView(open, state);

  const show = (view: SavedView) => {
    setCurrent(view.id);
    onApply(view.id, stateOf(view, budget, new Date()));
  };
  const choose = (view: SavedView) => {
    const problems = problemsOf(view, budget);
    if (problems.length) setRepairing({ view, problems });
    else show(view);
  };
  const remove = (view: SavedView) => {
    if (!scope) return;
    const undo = deleteView(scope, view.id);
    if (current === view.id) setCurrent(null);
    reload();
    toast({
      message: t("Deleted the view “{name}”.", { name: view.name }),
      action: { label: t("Undo"), onClick: () => { undo(); reload(); } },
    });
  };

  const writable = !!scope && canWriteViews(scope);
  const here = state.account === "all" ? "" : state.account;
  const items: MenuItem[] = [
    ...views.map((view) => ({
      // A newer UrBudget's view (a newer schema, or query fields this version doesn't know) is
      // listed, and says so; it opens only in that version.
      label: savedByNewer(view) ? t("{name} (saved by a newer UrBudget)", { name: view.name }) : view.name,
      icon: view.id === current ? <Check size={14} /> : undefined,
      disabled: !elsewhere && view.account !== here,
      onSelect: () => choose(view),
    })),
    ...(views.length ? ["separator" as const] : []),
    // Search's list of transactions isn't a view: choosing Save says why instead of naming one.
    { label: t("Save view…"), disabled: !writable || !savable, onSelect: () => (refusal ? toast({ message: refusal }) : setTimeout(() => setNaming("save"))) },
    ...(open
      ? [
          { label: t("Update “{name}”", { name: open.name }), disabled: !changed || !writable || !savable || !!refusal, onSelect: () => {
            if (scope) updateView(scope, open.id, state);
            reload();
          } },
          { label: t("Rename “{name}”…", { name: open.name }), disabled: !writable, onSelect: () => setTimeout(() => setNaming("rename")) },
          { label: t("Delete “{name}”", { name: open.name }), danger: true, disabled: !writable, onSelect: () => remove(open) },
        ]
      : []),
  ];
  return (
    <>
      <button
        ref={button}
        className={open ? "secondary views-button active" : "secondary views-button"}
        aria-expanded={menu}
        disabled={!scope}
        title={t("Saved views: filters kept on this computer")}
        onClick={() => {
          reload();
          setMenu(!menu);
        }}
      >
        <Bookmark size={14} aria-hidden /> <span className="toolbar-label">{open ? open.name : t("Views")}</span>
        {open && changed ? " ·" : null}
      </button>
      <Menu open={menu} onClose={() => setMenu(false)} anchor={button} label={t("Saved views")} items={items} />
      <NamePopover
        key={naming ?? ""}
        open={!!naming}
        anchor={button}
        initial={naming === "rename" ? (open?.name ?? "") : ""}
        action={naming === "rename" ? t("Rename") : t("Save")}
        onClose={() => setNaming(null)}
        onName={(name) => {
          if (!scope) return;
          if (naming === "rename" && open) renameView(scope, open.id, name);
          else setCurrent(saveView(scope, name, state).id);
          reload();
        }}
      />
      {repairing && (
        <Modal title={t("Repair “{name}”", { name: repairing.view.name })} close={() => setRepairing(null)}>
          <p>{t("This view can't open as it was saved:")}</p>
          <ul>
            {repairing.problems.map((problem) => <li key={problem}>{t(PROBLEMS[problem])}</li>)}
          </ul>
          {!repairing.problems.includes("newer") && (
            <p className="help">{t("Opening it without them would list more transactions than the view did.")}</p>
          )}
          <div className="modal-actions">
            {/* Beside Remove them and open, Delete view is the quieter destructive button, first, as
                Remove plan is beside Save plan (A6-F47); alone with Cancel, it's the dialog's action. */}
            {!repairing.problems.includes("newer") && (
              <button className="secondary danger-text" disabled={!writable} onClick={() => { remove(repairing.view); setRepairing(null); }}>{t("Delete view")}</button>
            )}
            <button className="secondary" onClick={() => setRepairing(null)}>{t("Cancel")}</button>
            {repairing.problems.includes("newer") && (
              <button className="danger" disabled={!writable} onClick={() => { remove(repairing.view); setRepairing(null); }}>{t("Delete view")}</button>
            )}
            {/* A newer UrBudget's view has nothing to remove here: it opens only there. */}
            {!repairing.problems.includes("newer") && (
              <button
                className="primary"
                disabled={!writable}
                onClick={() => {
                  if (!scope) return;
                  const repaired = withoutProblems(repairing.view, budget);
                  storeViews(scope, loadViews(scope).map((v) => (v.id === repaired.id ? repaired : v)));
                  reload();
                  setRepairing(null);
                  show(repaired);
                }}
              >
                {t("Remove them and open")}
              </button>
            )}
          </div>
        </Modal>
      )}
    </>
  );
}

/** A view's name, for Save and Rename (like the bulk bar's payee and memo popovers). */
function NamePopover({
  open,
  anchor,
  initial,
  action,
  onClose,
  onName,
}: {
  open: boolean;
  anchor: RefObject<HTMLElement | null>;
  initial: string;
  action: string;
  onClose: () => void;
  onName: (name: string) => void;
}) {
  const [name, setName] = useState(initial);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    onName(name);
    onClose();
  };
  return (
    <Popover open={open} onClose={onClose} anchor={anchor} label={t("View name")} className="value-popover" modal>
      <form onSubmit={submit}>
        <label>
          {t("View name")}
          <input value={name} maxLength={80} autoFocus onChange={(e) => setName(e.target.value)} />
        </label>
        {/* Full height, as the field it sits beside. */}
        <button className="primary" disabled={!name.trim()}>{action}</button>
      </form>
    </Popover>
  );
}
