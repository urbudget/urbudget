import { useEffect, useMemo, useRef, useState, type DragEvent, type ReactNode } from "react";
import { Archive, ArchiveRestore, ArrowDown, ArrowLeftRight, ArrowUp, ChartColumn, Check, CheckCheck, ChevronDown, ChevronRight, ChevronsUpDown, Download, FileUp, FolderOpen, GraduationCap, Info, Landmark, LayoutGrid, MoreHorizontal, PanelLeftClose, PanelLeftOpen, Pencil, Plus, RefreshCw, Settings2, Tags, Users } from "lucide-react";
import { Menu, Reveal, startEdge, useChanged, useContextMenu, usePageData, useToast, type MenuItem } from "./ui";
import { inNetWorth, typeName } from "./accounts";
import { accountIn, SECTION_NAMES, useAccountView, type AccountSection } from "./accountView";
import { workflow, type Step } from "./steps";
import { useNeedsCategory } from "./needsCategory";
import { useBudgetAccess, groupedBudgets } from "./budgetAccess";
import { api, type BudgetListing } from "./bridge";
import { errorText, formatDate, money, tone } from "./format";
import { staleSync } from "./BankSync";
import { keyLabel } from "./platform";
import { formatCount, getDirection, t, tn } from "./i18n";
import type { Account, Budget, Summary } from "./types";
import { SearchLauncher } from "./search/SearchHost";

export type Page =
  | "budget"
  | "transactions"
  | "settings"
  | "loans"
  | "reports"
  | "payees"
  | "learn"
  | "import";
type Edit = (update: (draft: Budget) => void) => void;
type Transform = (steps: Step[]) => Promise<unknown>;

const WIDTH = { min: 200, max: 360, default: 248, collapsed: 52 };
const store = {
  get: (key: string) => {
    try {
      return localStorage.getItem(key);
    } catch {
      return null;
    }
  },
  set: (key: string, value: string) => {
    try {
      localStorage.setItem(key, value);
    } catch {
      /* not remembered */
    }
  },
};

/** Sidebar width and collapsed state, remembered between sessions. Ctrl+B toggles. */
export function useSidebarLayout() {
  const [width, setWidthState] = useState(() => {
    const saved = Number(store.get("lb:sidebar:width"));
    return saved >= WIDTH.min && saved <= WIDTH.max ? saved : WIDTH.default;
  });
  const [collapsed, setCollapsed] = useState(() => store.get("lb:sidebar:collapsed") === "1");
  const setWidth = (value: number) => {
    const next = Math.round(Math.min(WIDTH.max, Math.max(WIDTH.min, value)));
    setWidthState(next);
    store.set("lb:sidebar:width", String(next));
  };
  const toggle = () =>
    setCollapsed((c) => {
      store.set("lb:sidebar:collapsed", c ? "0" : "1");
      return !c;
    });
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        toggle();
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
  return { width: collapsed ? WIDTH.collapsed : width, expandedWidth: width, collapsed, setWidth, toggle };
}

function ResizeHandle({ width, setWidth }: { width: number; setWidth: (w: number) => void }) {
  return (
    <div
      className="sidebar-resize"
      role="separator"
      aria-orientation="vertical"
      aria-label={t("Resize sidebar")}
      aria-valuemin={WIDTH.min}
      aria-valuemax={WIDTH.max}
      aria-valuenow={width}
      tabIndex={0}
      title={t("Drag to resize · double-click to reset")}
      onPointerDown={(e) => {
        e.preventDefault();
        const handle = e.currentTarget;
        handle.setPointerCapture(e.pointerId);
        // The sidebar is on the right, right to left.
        const move = (m: PointerEvent) =>
          setWidth(getDirection() === "rtl" ? document.documentElement.clientWidth - m.clientX : m.clientX);
        const up = () => {
          handle.removeEventListener("pointermove", move);
          handle.removeEventListener("pointerup", up);
        };
        handle.addEventListener("pointermove", move);
        handle.addEventListener("pointerup", up);
      }}
      onDoubleClick={() => setWidth(WIDTH.default)}
      onKeyDown={(e) => {
        const wider = getDirection() === "rtl" ? "ArrowLeft" : "ArrowRight";
        if (e.key === "ArrowLeft" || e.key === "ArrowRight") setWidth(width + (e.key === wider ? 16 : -16));
      }}
    />
  );
}

/** The budgets the switcher lists: the library's, less those in Trash. */
const readBudgets = async () => (await api.listBudgets()).filter((row) => !["trashed", "purged"].includes(row.lifecycle ?? "active"));

function BudgetSwitcher({
  budget,
  collapsed,
  onSwitch,
  onNew,
  onManage,
  onSharing,
}: {
  budget: Budget;
  collapsed: boolean;
  onSwitch: (id: string) => void;
  onNew: () => void;
  onManage: () => void;
  onSharing?: () => void;
}) {
  const button = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  // The library is read as the budget opens (it's quick, and local), so the menu opens on it at
  // once; each time it opens it's read again, in place. Another budget reads it afresh.
  const library = usePageData<BudgetListing[]>("budgetList", "", readBudgets, [], { service: true });
  const live = useBudgetAccess();
  const budgets = live.library ? groupedBudgets(live.library.entries.filter(row =>
    !row.closed && !["recovery", "trashed", "purged"].includes(row.lifecycle ?? "active")))
    : library.data ?? (library.error ? [] : null);
  // Clicked before the first read is in: the menu opens once it is, rather than empty and growing.
  const [opening, setOpening] = useState(false);
  useEffect(() => {
    if (!opening || !budgets) return;
    setOpening(false);
    setOpen(true);
  }, [opening, budgets]);
  /** How the open budget is shared, if it is: what its owner lets this person do, or that it's theirs. */
  const access = live.library ? live.access : budgets?.find((b) => b.current)?.access;
  const shared = access && (access.role === "owner" ? t("Shared") : access.roleLabel);
  const items: MenuItem[] = [
    ...(budgets ?? []).map((b) => ({
      label: b.copyLabel ? b.name + " · " + b.copyLabel : b.name,
      detail: b.access && (b.access.role === "owner" ? t("Shared") : b.access.roleLabel),
      icon: b.current ? <Check size={14} /> : undefined,
      hint: b.currency,
      disabled: b.missing,
      onSelect: () => !b.current && onSwitch(b.id),
    })),
    "separator" as const,
    { label: t("New budget…"), icon: <Plus size={14} />, onSelect: onNew },
    { label: t("Manage budgets…"), icon: <FolderOpen size={14} />, onSelect: onManage },
    ...(access && onSharing ? [{ label: t("Manage sharing"), icon: <Users size={14} />, onSelect: onSharing }] : []),
  ];
  return (
    <>
      <button
        ref={button}
        className="budget-switcher"
        aria-label={t("Budget: {name}. Switch budget", { name: budget.name })}
        aria-expanded={open}
        title={collapsed ? budget.name : t("Switch budget")}
        onClick={() => {
          if (open) return setOpen(false);
          library.reload();
          if (budgets) setOpen(true);
          else setOpening(true);
        }}
      >
        <span className="brand-mark">{budget.name.trim().slice(0, 2).toUpperCase() || "LB"}</span>
        {!collapsed && (
          <>
            <span className="budget-switcher-text">
              <strong>{budget.name}</strong>
              {shared && <small><Users size={11} /> {shared}</small>}
            </span>
            <ChevronsUpDown size={14} className="muted" />
          </>
        )}
      </button>
      <Menu open={open} onClose={() => setOpen(false)} anchor={button} items={items} label={t("Budgets")} />
    </>
  );
}

function NavItem({
  active,
  icon,
  children,
  count,
  collapsed,
  onClick,
  long,
}: {
  active: boolean;
  icon: ReactNode;
  children: string;
  count?: number;
  collapsed: boolean;
  onClick: () => void;
  /** Text that may not fit the sidebar (an account's name in it): cut with "…", whole in the tooltip. */
  long?: boolean;
}) {
  return (
    <button
      className={`nav-item${active ? " active" : ""}`}
      onClick={onClick}
      title={collapsed || long ? children : undefined}
      data-tooltip-side="right"
      aria-label={collapsed ? children : undefined}
      aria-current={active ? "page" : undefined}
    >
      {icon}
      {!collapsed && <span>{children}</span>}
      {!collapsed && count !== undefined && <small>{formatCount(count)}</small>}
    </button>
  );
}

type Section = { key: AccountSection; name: string; accounts: Account[] };

/**
 * The sections folded away, by budget. The first read of a budget folded under the old single
 * Budget section folds both Cash and Credit, once; from then on only the new key is read.
 */
export function foldedSections(budgetId: string): Set<string> {
  const key = `lb:sidebar:sections:v2:${budgetId}`;
  const saved = store.get(key);
  if (saved) return new Set(JSON.parse(saved) as string[]);
  const old = JSON.parse(store.get(`lb:sidebar:sections:${budgetId}`) ?? '["closed"]') as string[];
  const folded = old.flatMap((k) => (k === "budget" ? ["cash", "credit"] : [k]));
  store.set(key, JSON.stringify(folded));
  return new Set(folded);
}

export function Sidebar({
  budget,
  budgetId,
  balances,
  totals,
  page,
  accountId,
  layout,
  edit,
  transform,
  onNavigate,
  onAccount,
  onAddAccount,
  onEditAccount,
  onReconcile,
  onExportAccount,
  onSync,
  onSyncDetails,
  onLoan,
  onSetArchived,
  onSwitchBudget,
  onNewBudget,
  onManageBudgets,
  onSharing,
  importing,
}: {
  budget: Budget;
  budgetId: string;
  balances: Map<string, Summary["accounts"][number]>;
  /** Each section's total, counting only accounts in net worth (the engine's `accountTotals`). */
  totals?: Summary["accountTotals"];
  page: Page;
  accountId: string;
  layout: ReturnType<typeof useSidebarLayout>;
  edit: Edit;
  /** Saves engine steps as one edit (useBudget's `transform`): a move within a section. */
  transform: Transform;
  onNavigate: (page: Page) => void;
  onAccount: (id: string) => void;
  onAddAccount: () => void;
  onEditAccount: (a: Account) => void;
  onReconcile: (a: Account) => void;
  /** Saves the account's transactions as a CSV file. */
  onExportAccount?: (a: Account) => void;
  /** Syncs an account linked to its bank. */
  onSync?: (a: Account) => void;
  /** Shows how a linked account syncs. */
  onSyncDetails?: (a: Account) => void;
  /** A debt's loan details and payoff planner (LoanHeader.tsx). */
  onLoan?: (a: Account) => void;
  /** Closes or reopens an account as one change (accounts.rs `update`); left out, a plain edit.
   * False when it didn't (canceled at what it touches, or refused). */
  onSetArchived?: (a: Account, archived: boolean) => Promise<boolean | void>;
  onSwitchBudget: (id: string) => void;
  onNewBudget: () => void;
  /** An import in progress, by the account it's into: a way back to it. */
  importing?: string;
  onManageBudgets: () => void;
  /** Who the open budget is shared with. */
  onSharing?: () => void;
}) {
  const toast = useToast();
  const { collapsed } = layout;
  const { readOnly } = useBudgetAccess();
  const sectionKey = `lb:sidebar:sections:v2:${budgetId}`;
  const [closedSections, setClosedSections] = useState<Set<string>>(() => foldedSections(budgetId));
  useEffect(() => {
    setClosedSections(foldedSections(budgetId));
  }, [budgetId]);
  const toggleSection = (key: string) =>
    setClosedSections((s) => {
      const next = new Set(s);
      if (!next.delete(key)) next.add(key);
      store.set(sectionKey, JSON.stringify([...next]));
      return next;
    });
  const approvals = useMemo(() => {
    const counts = new Map<string, number>();
    for (const t of budget.transactions)
      if (t.approved === false) counts.set(t.accountId, (counts.get(t.accountId) ?? 0) + 1);
    return counts;
  }, [budget.transactions]);
  // Spending that needs a category, by the account it spends: the one set (needsCategory.ts).
  const byAccount = useNeedsCategory(budget)?.byAccount;
  const uncategorized = useMemo(() => new Map(Object.entries(byAccount ?? {})), [byAccount]);
  // Cash, Credit, Tracking, then Closed, each in the one saved order, as the engine lists them.
  const view = useAccountView(budget);
  const byId = useMemo(() => new Map(budget.accounts.map((a) => [a.id, a])), [budget.accounts]);
  const sections: Section[] = (view?.sections ?? []).map((s) => ({
    key: s.section,
    name: t(SECTION_NAMES[s.section]),
    accounts: s.accountIds.flatMap((id) => byId.get(id) ?? []),
  }));

  // A drag remembers its section's order as it began, so a drop onto an order changed since
  // (by sync, or another window) is refused rather than applied to the wrong places.
  const [drag, setDrag] = useState<{ id: string; section: string; shown: string[] } | null>(null);
  const [drop, setDrop] = useState<{ id: string; after: boolean } | null>(null);
  // Only the section's own places change (accounts.rs `move_within_section`); a move to another
  // section, or onto an order changed since, changes nothing.
  const move = (id: string, target: string, after: boolean, shown?: string[]) =>
    void transform([workflow({ type: "moveAccount", id, neighbour: target, after, ...(shown ? { shown } : {}) })]).catch((e: unknown) =>
      toast({ message: errorText(e) }),
    );
  const step = (a: Account, list: Account[], delta: number) => {
    const neighbour = list[list.indexOf(a) + delta];
    if (neighbour) move(a.id, neighbour.id, delta > 0, list.map((x) => x.id));
  };
  const setClosed = async (a: Account, archived: boolean) => {
    // Said only once it's done: one that touches more first asks, and can be canceled.
    if (onSetArchived) {
      if ((await onSetArchived(a, archived)) === false) return;
    } else
      edit((d) => {
        d.accounts.find((x) => x.id === a.id)!.archived = archived;
      });
    const balance = balances.get(a.id)?.balance ?? 0;
    toast({
      message: archived
        ? balance
          ? t("Closed {account}. It still has a balance of {amount}.", { account: a.name, amount: money(balance, { symbol: true }) })
          : t("Closed {account}.", { account: a.name })
        : t("Reopened {account}.", { account: a.name }),
      action: {
        label: t("Undo"),
        onClick: () =>
          onSetArchived
            ? void onSetArchived(a, !archived)
            : edit((d) => {
                d.accounts.find((x) => x.id === a.id)!.archived = !archived;
              }),
      },
    });
  };
  const menu = useContextMenu();
  const [menuFor, setMenuFor] = useState<{ account: Account; list: Account[] } | null>(null);
  const menuItems = (a: Account, list: Account[]): MenuItem[] => readOnly ? [] : [
    { label: t("Edit account…"), icon: <Pencil size={14} />, onSelect: () => onEditAccount(a) },
    { label: t("Reconcile…"), icon: <CheckCheck size={14} />, disabled: a.archived, onSelect: () => onReconcile(a) },
    ...(onLoan && accountIn(view, a.id)?.loanCapable
      ? [{ label: t("Loan details & payoff…"), icon: <Landmark size={14} />, onSelect: () => onLoan(a) }]
      : []),
    ...(onSync && a.simplefin && !a.archived
      ? [{ label: t("Sync with bank"), icon: <RefreshCw size={14} />, onSelect: () => onSync(a) }]
      : []),
    ...(onSyncDetails && a.simplefin
      ? [{ label: t("Bank sync details…"), icon: <Info size={14} />, onSelect: () => onSyncDetails(a) }]
      : []),
    ...(onExportAccount
      ? [{ label: t("Export transactions"), icon: <Download size={14} />, onSelect: () => onExportAccount(a) }]
      : []),
    "separator",
    { label: t("Move up"), icon: <ArrowUp size={14} />, disabled: list[0] === a, onSelect: () => step(a, list, -1) },
    { label: t("Move down"), icon: <ArrowDown size={14} />, disabled: list.at(-1) === a, onSelect: () => step(a, list, 1) },
    "separator",
    a.archived
      ? { label: t("Reopen account"), icon: <ArchiveRestore size={14} />, onSelect: () => setClosed(a, false) }
      : { label: t("Close account"), icon: <Archive size={14} />, onSelect: () => setClosed(a, true) },
  ];

  const dragProps = (a: Account, section: Section) => ({
    draggable: true,
    onDragStart: (e: DragEvent) => {
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", a.id);
      setDrag({ id: a.id, section: section.key, shown: section.accounts.map((x) => x.id) });
    },
    onDragOver: (e: DragEvent) => {
      if (!drag || drag.section !== section.key || drag.id === a.id) return;
      e.preventDefault();
      const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
      setDrop({ id: a.id, after: e.clientY > rect.top + rect.height / 2 });
    },
    onDrop: (e: DragEvent) => {
      e.preventDefault();
      if (drag && drop) move(drag.id, drop.id, drop.after, drag.shown);
      setDrag(null);
      setDrop(null);
    },
    onDragEnd: () => {
      setDrag(null);
      setDrop(null);
    },
  });

  const collapseButton = (
    <button
      className="icon-button collapse-button"
      aria-label={collapsed ? t("Expand sidebar") : t("Collapse sidebar")}
      title={keyLabel(collapsed ? t("Expand sidebar (Ctrl+B)") : t("Collapse sidebar (Ctrl+B)"))}
      onClick={layout.toggle}
    >
      {collapsed ? <PanelLeftOpen size={16} /> : <PanelLeftClose size={16} />}
    </button>
  );

  return (
    <aside className={`sidebar${collapsed ? " collapsed" : ""}`}>
      <div className="sidebar-top">
        <BudgetSwitcher
          budget={budget}
          collapsed={collapsed}
          onSwitch={onSwitchBudget}
          onNew={onNewBudget}
          onManage={onManageBudgets}
          onSharing={onSharing}
        />
        {!collapsed && collapseButton}
      </div>
      {/* Collapsed, the band has room for the budget mark only. */}
      {collapsed && collapseButton}
      {/* Search UrBudget (Request 57): a field with its shortcut, or the magnifier in the rail. */}
      <SearchLauncher variant={collapsed ? "icon" : "field"} />
      <div className="sidebar-scroll">
        <nav aria-label={t("Main navigation")}>
          <NavItem collapsed={collapsed} active={page === "budget"} icon={<LayoutGrid size={16} strokeWidth={1.75} />} onClick={() => onNavigate("budget")}>
            {t("Budget")}
          </NavItem>
          <NavItem collapsed={collapsed} active={page === "reports"} icon={<ChartColumn size={16} strokeWidth={1.75} />} onClick={() => onNavigate("reports")}>
            {t("Reports")}
          </NavItem>
          <NavItem collapsed={collapsed} active={page === "payees"} icon={<Tags size={16} strokeWidth={1.75} />} onClick={() => onNavigate("payees")}>
            {t("Payees & rules")}
          </NavItem>
          {/* The method, the app, practice and the check-in, in one place (GuideLearn.tsx). */}
          <NavItem collapsed={collapsed} active={page === "learn"} icon={<GraduationCap size={16} strokeWidth={1.75} />} onClick={() => onNavigate("learn")}>
            {t("Learn")}
          </NavItem>
          {/* It opens and folds as an import starts and ends, rather than shoving the rest down. */}
          <Reveal open={importing !== undefined} className="nav-reveal">
            <NavItem collapsed={collapsed} long active={page === "import"} icon={<FileUp size={16} strokeWidth={1.75} />} onClick={() => onNavigate("import")}>
              {importing ? t("Importing into {account}", { account: importing }) : t("Importing a file")}
            </NavItem>
          </Reveal>
          {/* All transactions sits last, just above the accounts it covers. */}
          <NavItem
            collapsed={collapsed}
            active={page === "transactions" && accountId === "all"}
            icon={<ArrowLeftRight size={16} strokeWidth={1.75} />}
            count={budget.transactions.length}
            onClick={() => onAccount("all")}
          >
            {t("All transactions")}
          </NavItem>
        </nav>
        {!collapsed && (
          <div className="accounts" data-tour="accounts">
            <div className="accounts-heading">
              <span>{t("Accounts")}</span>
              {!readOnly && <button className="icon-button" data-tour="accounts-add" title={t("Add account")} aria-label={t("Add account")} onClick={onAddAccount}>
                <Plus size={15} />
              </button>}
            </div>
            {sections
              .filter((s) => s.accounts.length)
              .map((section) => {
                const open = !closedSections.has(section.key);
                // Accounts left out of net worth are left out of the section total too.
                const total = totals?.[section.key] ?? 0;
                return (
                  <div key={section.key} className="account-section">
                    <button
                      className="account-section-title"
                      aria-expanded={open}
                      onClick={() => toggleSection(section.key)}
                    >
                      {open ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
                      <span>{section.name}</span>
                      <span className={`num ${tone(total)}`}>{money(total)}</span>
                    </button>
                    {open &&
                      section.accounts.map((a) => {
                        const balance = balances.get(a.id)?.balance ?? 0;
                        const type = accountIn(view, a.id)?.accountType;
                        const pending = approvals.get(a.id);
                        const needs = uncategorized.get(a.id);
                        const current = page === "transactions" && accountId === a.id;
                        const link = a.simplefin;
                        const synced = link
                          ? `${
                              link.name != null
                                ? link.org
                                  ? t("Syncs with {name} at {bank}", { name: link.name, bank: link.org })
                                  : t("Syncs with {name}", { name: link.name })
                                : link.org
                                  ? t("Syncs with the bank at {bank}", { bank: link.org })
                                  : t("Syncs with the bank")
                            } · ${link.lastSync ? t("last synced {date}", { date: formatDate(link.lastSync) }) : t("not synced yet")}`
                          : "";
                        return (
                          <div
                            key={a.id}
                            className={`account-row${drop?.id === a.id ? (drop.after ? " drop-after" : " drop-before") : ""}${drag?.id === a.id ? " dragging" : ""}`}
                            {...dragProps(a, section)}
                            onContextMenu={(e) => {
                              setMenuFor({ account: a, list: section.accounts });
                              menu.open(e);
                            }}
                          >
                            <button
                              className={`account-item${current ? " active" : ""}${inNetWorth(a) ? "" : " outside"}`}
                              aria-current={current ? "page" : undefined}
                              onClick={() => onAccount(a.id)}
                              title={[
                                a.name,
                                ...(type ? [typeName(type)] : []),
                                ...(inNetWorth(a) ? [] : [t("not counted in net worth")]),
                                ...(link ? [t("syncs with its bank")] : []),
                              ].join(" · ")}
                            >
                              <span className="account-name">
                                <span>{a.name}</span>
                                {link && (
                                  // A mark, not a second button: the row stays one control, and the
                                  // "…" menu has Sync and the details for the keyboard.
                                  <span
                                    className={`sync-mark${staleSync(a) ? " stale" : ""}`}
                                    title={t("{status}. Click for details.", { status: synced })}
                                    onClick={
                                      onSyncDetails
                                        ? (e) => {
                                            e.stopPropagation();
                                            onSyncDetails(a);
                                          }
                                        : undefined
                                    }
                                  >
                                    <RefreshCw size={10} aria-hidden />
                                  </span>
                                )}
                              </span>
                              {!!needs && (
                                <span className="needs-mark" title={tn(needs, "{count} needs a category", "{count} need a category")}>
                                  <span className="sr-only">{tn(needs, ", {count} needs a category", ", {count} need a category")}</span>
                                </span>
                              )}
                              <ApprovalBadge pending={pending ?? 0} />
                              <span className={`num ${tone(balance)}`}>{money(balance)}</span>
                            </button>
                            <button
                              className="icon-button account-more"
                              aria-label={t("Actions for {name}", { name: a.name })}
                              onClick={(e) => {
                                const rect = e.currentTarget.getBoundingClientRect();
                                setMenuFor({ account: a, list: section.accounts });
                                menu.openAt(startEdge(rect), rect.bottom);
                              }}
                            >
                              <MoreHorizontal size={14} />
                            </button>
                          </div>
                        );
                      })}
                  </div>
                );
              })}
            {!budget.accounts.length && (
              <p className="sidebar-hint">{t("Add an account to give your money a home.")}</p>
            )}
          </div>
        )}
      </div>
      <div className="sidebar-bottom">
        <NavItem collapsed={collapsed} active={page === "settings"} icon={<Settings2 size={16} strokeWidth={1.75} />} onClick={() => onNavigate("settings")}>
          {t("Settings & data")}
        </NavItem>
      </div>
      {!collapsed && <ResizeHandle width={layout.expandedWidth} setWidth={layout.setWidth} />}
      {menuFor && menu.at && (
        <Menu
          open
          onClose={() => {
            menu.close();
            setMenuFor(null);
          }}
          anchor={menu.at}
          items={menuItems(menuFor.account, menuFor.list)}
          label={t("Actions for {name}", { name: menuFor.account.name })}
        />
      )}
    </aside>
  );
}

/**
 * An account's count of transactions to approve. A new count pops in; once the last is approved,
 * a tick shows for a moment and fades rather than the count vanishing.
 */
function ApprovalBadge({ pending }: { pending: number }) {
  const [last, setLast] = useState(pending);
  const [done, setDone] = useState(false);
  // Worked out while rendering, so the tick takes the count's place in the same frame.
  if (pending !== last) {
    setLast(pending);
    setDone(pending === 0 && last > 0);
  }
  useEffect(() => {
    if (!done) return;
    const id = setTimeout(() => setDone(false), 1600);
    return () => clearTimeout(id);
  }, [done]);
  // The count the sidebar opens with simply shows; it pops only to a new one.
  const changed = useChanged(pending);
  if (pending > 0)
    return (
      <span key={pending} className={`badge${changed ? " pop" : ""}`} title={tn(pending, "{count} to approve", "{count} to approve")}>
        {pending}
      </span>
    );
  if (done)
    return (
      <span className="badge done" aria-hidden>
        <Check size={10} strokeWidth={3} />
      </span>
    );
  return null;
}
