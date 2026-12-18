// Search UrBudget's capture harness (Request 57), for the visual reviewer: the real launchers,
// sidebar and dialog over the demo budget, answered by the typed double. Development only: loaded
// by search-capture.html, which no build includes. ?view= picks the state, ?lang=ar the language,
// ?large=1 large text, ?hidden=1 Hide amounts.
import ReactDOM from "react-dom/client";
import { useEffect, type CSSProperties } from "react";
import "../styles.css";
import "../shell.css";
import "../settings.css";
import { demoBudget } from "../demo";
import { applyLanguage, t } from "../i18n";
import { Sidebar, useSidebarLayout } from "../Sidebar";
import { ToastProvider } from "../ui";
import { createDouble } from "./double";
import { requestSearch } from "./requests";
import { SearchHost, SearchLauncher, type SearchHostProps } from "./SearchHost";
import { HANDLERS, type SearchNav } from "./routes";
import { setSearchTransport } from "./transport";

applyLanguage();
const params = new URLSearchParams(location.search);
const view = params.get("view") ?? "all";
if (params.get("large") === "1") document.documentElement.style.zoom = "1.3";
setSearchTransport(createDouble());
const budget = demoBudget();
const none = () => {};
const nav: SearchNav = {
  hasBudget: view !== "firstRun" && view !== "library",
  page: none, budget: none, register: none, settings: none, report: none, dialog: none, learnPage: none,
  importFile: none, assistant: none, savedView: () => false, attention: () => false, helpPage: () => "budget",
  accounts: () => budget.accounts.map((a) => ({ id: a.id, name: a.name })),
};
const QUERIES: Record<string, string> = { all: "maple", answer: "spent on groceries", choices: "balance", related: "groceries", zero: "", memo: "returned" };

function Shell() {
  const layout = useSidebarLayout();
  const collapsed = view === "collapsed";
  useEffect(() => {
    if (collapsed !== layout.collapsed) layout.toggle();
  }, []);
  useEffect(() => {
    const text = QUERIES[view];
    if (text === undefined) return;
    requestSearch({ text });
    // Related opens once the results are in, never twice.
    if (view === "related") {
      const wait = setInterval(() => {
        const button = document.querySelector<HTMLElement>(".search-row.active .search-related");
        if (!button) return;
        clearInterval(wait);
        if (button.getAttribute("aria-expanded") !== "true") button.click();
      }, 100);
    }
  }, []);
  const noBudget = view === "firstRun" || view === "library";
  const host: SearchHostProps = {
    branch: view === "firstRun" ? "firstRun" : view === "library" ? "library" : "app",
    nav, budget: noBudget ? null : budget, budgetId: "demo", token: "demo:1", practice: false, profile: "local", views: null,
    page: "budget", month: "2026-12", today: "2026-12-17", capabilities: [], guard: () => null, location: "budget",
    origin: () => null, restore: none, onTrip: none,
    names: {
      category: (id) => budget.categories.find((c) => c.id === id)?.name,
      account: (id) => budget.accounts.find((a) => a.id === id)?.name,
      crumb: (key) => HANDLERS[key]?.breadcrumb?.map((b) => t(b)).join(" › "),
    },
    children: noBudget ? (
      <div className="empty-library-page">
        <div className="search-top-row">
          <SearchLauncher variant="top" />
        </div>
        <div className="settings-page">
          {/* A development-only page: its first-run heading isn't shown by any build, so it isn't translated. */}
          <h1>{view === "firstRun" ? "Welcome to UrBudget" : t("Budget library")}</h1>
        </div>
      </div>
    ) : (
      <div className="app-shell" style={{ "--sidebar-width": `${collapsed ? 52 : layout.width}px` } as CSSProperties}>
        <Sidebar
          budget={budget} budgetId="demo" balances={new Map()} page="budget" accountId="all" layout={layout} edit={none}
          onNavigate={none} onAccount={none} onAddAccount={none} onEditAccount={none} onReconcile={none}
          onSwitchBudget={none} onNewBudget={none} onManageBudgets={none}
        />
        <main className="main-area" />
      </div>
    ),
  };
  return <SearchHost {...host} />;
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <ToastProvider>
    <Shell />
  </ToastProvider>,
);
