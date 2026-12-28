package app.urbudget.nativeapp.search

import app.urbudget.nativeapp.LIQUIDITY_VIEW
import app.urbudget.nativeapp.SAVINGS_REPORT
import org.json.JSONArray
import org.json.JSONObject

/**
 * Where a search result goes on Android (Request 57, plan section 5): every registry key whose
 * platforms include Android has a route here, worked out from the destination's typed arguments
 * only (never a label, raw text or list position). Forms and actions open for review: nothing runs
 * from a result. The app applies a route with its own navigation (`openPage`, `openRegister`,
 * `guide.openLearn`, the editors) in UrBudgetApp.
 *
 * Not on Android, so not here: desktop updates and AI connectors (the registry leaves Android out of them).
 */
sealed interface SearchRoute {
    /** A tab of the app: 0 Budget, 1 Transactions, 2 Accounts, 3 Reports. */
    data class Tab(val index: Int) : SearchRoute
    /**
     * The Budget tab on [month] (or the current one), with a request Budget takes once: a category's
     * sheet on its [page] (main, target, subcategories, history, note), a group, Unassigned, Move
     * money, the movement history, Quick assign and the rest of the month's tools, or a view filter.
     */
    data class Budget(val kind: String, val id: String? = null, val month: String? = null, val page: String? = null) : SearchRoute
    /** Reports, on a report's [view] (null: the overview), over [from]..[to] when given. */
    data class Report(val view: String?, val from: String? = null, val to: String? = null, val accountId: String? = null, val categoryId: String? = null) : SearchRoute
    /** The register, focused or as a temporary view (RegisterHandoff), or a saved view. */
    data class Register(val handoff: RegisterHandoff) : SearchRoute
    /** A form, filled in for review: nothing saves until it's confirmed there. [record] names what it's about by id. */
    data class Editor(val kind: String, val record: String? = null, val fill: JSONObject? = null) : SearchRoute
    /** A page under More, at a setting's [anchor]. */
    data class Page(val page: String, val anchor: String? = null) : SearchRoute
    /** An investment account's holdings, at one [symbol]'s. */
    data class Holdings(val accountId: String, val symbol: String? = null) : SearchRoute
    /** The assistant, or its settings inside it. */
    data class Assistant(val settings: Boolean) : SearchRoute
    /** Learn: an item to preview ([kind], [id]), a part of it, or its home. A preview never saves progress or starts practice. */
    data class Learn(val kind: String? = null, val id: String? = null, val part: String? = null) : SearchRoute
    /** The page help for [anchor] (a PageHelp key), or the open page's. */
    data class Help(val anchor: String?) : SearchRoute
    /** Undo or Redo, asked first: a result never runs it. */
    data class Confirm(val action: String) : SearchRoute
}

/**
 * The register's handoff (register contract section 1): [focus] for one receipt (inspection only),
 * else a temporary view. [ids] present is the whole membership (empty: an empty view), [text] and
 * [chips] narrow within it; with no ids, text or chips the view is empty, never the whole register.
 * A temporary view is never restored or saved.
 */
data class RegisterHandoff(
    val account: String = "",
    val focus: String? = null,
    val lineKeys: List<String> = emptyList(),
    val ids: List<String>? = null,
    val text: String = "",
    /** The engine's FilterChips, as the destination carried them. */
    val chips: JSONArray = JSONArray(),
    val savedView: String? = null,
    val revision: String? = null,
    /** The register itself (an account's, or all of them), not a view: nothing to match. */
    val plain: Boolean = false,
) {
    /** Whether this is a temporary view (search's), which Save view refuses and nothing restores. */
    val temporary: Boolean get() = focus == null && savedView == null && !plain
    /** Whether it lists nothing at all: ids given and empty, or nothing to match by. */
    val empty: Boolean get() = temporary && (ids?.isEmpty() == true || ids == null && text.isBlank() && chips.length() == 0)
}

object SearchRoutes {
    /** Every key this client opens: each one in the registry for Android (SearchRoutesTest checks both ways). */
    val HANDLERS: List<String> = listOf(
        "reports.overview",
        "report.spending.categories", "report.spending.payees", "report.spending.trends", "report.spending.calendar",
        "report.income.incomeExpense", "report.income.sources", "report.income.cashflow",
        "report.networth.networth", "report.networth.balances", "report.balance.balance",
        "report.investments.performance", "report.investments.allocation", "report.investments.earnings",
        "report.savings.balances", "report.savings.liquidity",
        "report.forecast.forecast", "report.forecast.age",
        "budget.month", "budget.unassigned", "budget.moves", "budget.moveMoney", "budget.undo", "budget.redo", "budget.quickAssign",
        "budget.reduceOverfunding", "budget.onlyAvailable", "budget.snooze", "budget.newGroup", "budget.newCategory", "budget.subcategories",
        "budget.forecastTreatment", "budget.category", "budget.group", "budget.categoryActivity", "budget.explain", "budget.target", "budget.categoryNote",
        "accounts.add", "accounts.closeReopen", "accounts.edit", "accounts.reconciledConfirm", "accounts.register", "accounts.note",
        "accounts.cardPayment", "accounts.payCard", "accounts.reconcile",
        "transactions.add", "transactions.addIncome", "transactions.transfer", "transactions.all", "transactions.focus", "transactions.query",
        "transactions.needsCategory", "transactions.unapproved", "transactions.flagged", "transactions.splits", "transactions.inflow",
        "transactions.outflow", "transactions.transfers", "transactions.savedView", "transactions.savedViewRepair",
        "payees.history", "schedules.list", "schedules.template", "schedules.occurrence",
        "loans.details", "loans.setup", "loans.editPlan", "loans.recordPayment", "loans.changePayment", "loans.scenario", "loans.compare",
        "payees.rules", "payees.bankNames", "settings.flagNames", "investments.holding", "investments.currencies", "investments.pending",
        "imports.bankFile", "imports.bankSync", "imports.simplefin", "imports.ibkr", "imports.ynab", "imports.bankMessages",
        "account.settings", "account.devices", "account.recovery", "account.moveSync", "account.sync", "account.billing", "account.delete",
        "library.open", "library.create", "library.practice", "library.freshStart", "library.trash",
        "data.backups", "data.backupRetention", "export.register", "export.report", "export.ynabPlan", "export.ynab", "export.budget",
        "settings.theme", "settings.language", "settings.currency", "settings.numberFormat", "settings.dateFormat", "settings.hideAmounts",
        "settings.feedback", "settings.widgets", "settings.dueWithin",
        "assistant.open", "assistant.settings",
        "learn.home", "learn.startHere", "learn.item", "learn.milestones", "learn.checkin", "learn.checkinReminder", "help.contextual",
        "attention.overview", "budget.overspent", "budget.underfunded", "schedules.missed", "loans.repairs", "bills.funding", "reports.forecast",
        "sync.review", "imports.review", "savedViews.repair", "bankMessages.pending",
    )

    /** More pages by their keys in App.kt. */
    const val SCHEDULED = "Scheduled"; const val PAYEES = "Payees & rules"; const val BANKS = "Bank connections"
    const val MESSAGES = "Bank messages"; const val ACCOUNT = "Account & sync"
    const val LIBRARY = "Budget library"; const val SETTINGS = "Settings & data"; const val IBKR = "Interactive Brokers"; const val WIDGETS = "Widgets"

    /** The route for [destination], or null for a key this client has no handler for (never guessed). */
    fun route(destination: SearchDestination): SearchRoute? {
        val d = destination
        val account = d.text("accountId")
        val category = d.text("categoryId")
        val month = d.text("month")
        return when (d.key) {
            "reports.overview" -> SearchRoute.Report(null)
            "report.spending.categories" -> report("categories", d)
            "report.spending.payees" -> report("payees", d)
            "report.spending.trends" -> report("trends", d)
            "report.spending.calendar" -> report("calendar", d)
            "report.income.incomeExpense" -> report("incomeExpense", d)
            "report.income.sources" -> report("income", d)
            "report.income.cashflow" -> report("cashflow", d)
            "report.networth.networth" -> report("networth", d)
            "report.networth.balances" -> report("balances", d)
            "report.balance.balance" -> SearchRoute.Report("balance", month ?: d.text("from"), month ?: d.text("to"))
            "report.investments.performance" -> report("performance", d)
            "report.investments.allocation" -> report("allocation", d)
            "report.investments.earnings" -> report("investIncome", d)
            // With no account of the kind, Reports opens on its overview (ReportsScreen.kt).
            "report.savings.balances" -> report(SAVINGS_REPORT, d)
            "report.savings.liquidity" -> report(LIQUIDITY_VIEW, d)
            "report.forecast.forecast", "reports.forecast" -> report("forecast", d)
            "report.forecast.age" -> report("age", d)

            "budget.month" -> SearchRoute.Budget("month", month = month)
            "budget.unassigned" -> SearchRoute.Budget("unassigned", month = month)
            "budget.moves" -> SearchRoute.Budget("moves", month = month)
            "budget.moveMoney" -> SearchRoute.Budget("moveMoney", category, month)
            "budget.undo" -> SearchRoute.Confirm("undo")
            "budget.redo" -> SearchRoute.Confirm("redo")
            "budget.quickAssign" -> SearchRoute.Budget("quickAssign", month = month)
            "budget.reduceOverfunding" -> SearchRoute.Budget("reduceOverfunding", month = month)
            "budget.onlyAvailable" -> SearchRoute.Budget("onlyAvailable", month = month)
            "budget.snooze" -> if (category != null) SearchRoute.Budget("category", category, month, "main") else SearchRoute.Budget("month", month = month)
            "budget.newGroup" -> SearchRoute.Budget("newGroup")
            "budget.newCategory" -> SearchRoute.Budget("newCategory", d.text("group"))
            "budget.subcategories" -> if (category != null) SearchRoute.Budget("category", category, month, "subcategories") else SearchRoute.Budget("month", month = month)
            "budget.forecastTreatment" -> SearchRoute.Budget("forecastTreatment", month = month)
            "budget.category" -> category?.let { SearchRoute.Budget("category", it, month, "main") }
            "budget.group" -> d.text("group")?.let { SearchRoute.Budget("group", it, month) }
            "budget.categoryActivity" -> category?.let {
                SearchRoute.Register(RegisterHandoff(chips = JSONArray().put(categoryChip(it, d.text("subcategoryId"))).apply {
                    period(d, month)?.let(::put)
                }))
            }
            "budget.explain" -> if (category != null) SearchRoute.Budget("category", category, month, "details") else SearchRoute.Budget("unassigned", month = month)
            "budget.target" -> category?.let { SearchRoute.Budget("category", it, month, "target") }
            "budget.categoryNote" -> category?.let { SearchRoute.Budget("category", it, month, "note") }

            "accounts.add" -> SearchRoute.Editor("account")
            "accounts.closeReopen", "accounts.edit", "accounts.note" -> if (account != null) SearchRoute.Editor("account", account) else SearchRoute.Tab(2)
            "accounts.reconciledConfirm" -> if (account != null) SearchRoute.Editor("reconcile", account) else SearchRoute.Tab(2)
            "accounts.register" -> account?.let { SearchRoute.Register(RegisterHandoff(account = it, plain = true)) }
            "accounts.cardPayment", "accounts.payCard" -> if (account != null) SearchRoute.Editor("cardPayment", account) else SearchRoute.Tab(2)
            "accounts.reconcile" -> if (account != null) SearchRoute.Editor("reconcile", account) else SearchRoute.Tab(2)

            "transactions.add" -> SearchRoute.Editor("transaction", fill = fill(d))
            "transactions.addIncome" -> SearchRoute.Editor("transaction", fill = (fill(d) ?: JSONObject()).put("income", true))
            "transactions.transfer" -> SearchRoute.Editor("transaction", fill = (fill(d) ?: JSONObject()).put("transfer", true))
            "transactions.all" -> SearchRoute.Register(RegisterHandoff(account = account.orEmpty(), plain = true))
            "transactions.focus" -> d.text("transactionId")?.let { SearchRoute.Register(RegisterHandoff(account.orEmpty(), focus = it, lineKeys = d.list("lineKeys").orEmpty(), revision = d.text("revision"))) }
            "transactions.query" -> SearchRoute.Register(handoff(d))
            "transactions.needsCategory" -> chipView(d, JSONObject().put("kind", "needsCategory"))
            "transactions.unapproved" -> chipView(d, JSONObject().put("kind", "unapproved"))
            "transactions.flagged" -> chipView(d, JSONObject().put("kind", "flagged"))
            "transactions.splits" -> chipView(d, JSONObject().put("kind", "split"))
            "transactions.inflow" -> chipView(d, JSONObject().put("kind", "inflow"))
            "transactions.outflow" -> chipView(d, JSONObject().put("kind", "outflow"))
            "transactions.transfers" -> chipView(d, JSONObject().put("kind", "transfer"))
            "transactions.savedView", "transactions.savedViewRepair" -> d.text("savedViewId")?.let { SearchRoute.Register(RegisterHandoff(account.orEmpty(), savedView = it)) }

            "payees.history" -> d.text("payee")?.let { SearchRoute.Register(RegisterHandoff(account.orEmpty(), chips = JSONArray().put(JSONObject().put("kind", "payeeIs").put("payee", it)))) }
            "schedules.list" -> SearchRoute.Page(SCHEDULED)
            "schedules.template" -> d.text("scheduleId")?.let { SearchRoute.Editor("schedule", it) }
            "schedules.occurrence" -> d.text("scheduleId")?.let { SearchRoute.Editor("schedule", it, d.text("dueDate")?.let { day -> JSONObject().put("dueDate", day) }) }
            "schedules.missed" -> SearchRoute.Page(SCHEDULED, "missed")

            "loans.details" -> account?.let { SearchRoute.Editor("loanDetails", it) }
            "loans.setup", "loans.editPlan" -> if (account != null) SearchRoute.Editor("loanPlan", account) else SearchRoute.Tab(2)
            "loans.recordPayment" -> if (account != null) SearchRoute.Editor("loanPayment", account) else SearchRoute.Tab(2)
            "loans.changePayment", "loans.scenario" -> if (account != null) SearchRoute.Editor("loanPlanner", account) else SearchRoute.Tab(2)
            "loans.compare" -> SearchRoute.Editor("loanCompare")
            "loans.repairs" -> SearchRoute.Tab(2)

            // A payee's bank names are in its own page; with none named, the payees to choose from.
            "payees.bankNames" -> d.text("payee")?.let { SearchRoute.Editor("payee", it) } ?: SearchRoute.Page(PAYEES)
            "payees.rules" -> SearchRoute.Page(PAYEES)
            "settings.flagNames" -> SearchRoute.Page(SETTINGS, "flagNames")
            "investments.holding" -> account?.let { SearchRoute.Holdings(it, d.text("symbol")) }
            "investments.currencies" -> account?.let { SearchRoute.Holdings(it, null) }
            "investments.pending" -> account?.let { SearchRoute.Holdings(it, null) }

            "imports.bankFile" -> SearchRoute.Editor("bankImport")
            "imports.bankSync", "imports.simplefin" -> SearchRoute.Page(BANKS)
            "imports.ibkr" -> SearchRoute.Page(IBKR)
            "imports.ynab" -> SearchRoute.Editor("ynabImport")
            "sync.review" -> SearchRoute.Page(ACCOUNT, "sync")
            "imports.bankMessages" -> SearchRoute.Page(MESSAGES)
            "imports.review" -> SearchRoute.Page(BANKS)
            "bankMessages.pending" -> SearchRoute.Page(MESSAGES)

            "account.settings" -> SearchRoute.Page(ACCOUNT)
            "account.devices" -> SearchRoute.Page(ACCOUNT, "devices")
            "account.recovery" -> SearchRoute.Page(ACCOUNT, "recovery")
            "account.moveSync" -> SearchRoute.Page(ACCOUNT, "moveSync")
            "account.sync" -> SearchRoute.Page(ACCOUNT, "sync")
            "account.billing" -> SearchRoute.Page(ACCOUNT, "billing")
            "account.delete" -> SearchRoute.Page(ACCOUNT, "delete")

            "library.open" -> SearchRoute.Page(LIBRARY)
            "library.create" -> SearchRoute.Page(LIBRARY, "create")
            "library.practice" -> SearchRoute.Page(LIBRARY, "practice")
            "library.freshStart" -> SearchRoute.Page(LIBRARY, "freshStart")
            "library.trash" -> SearchRoute.Page(LIBRARY, "trash")

            "data.backups", "data.backupRetention", "export.budget" -> SearchRoute.Page(SETTINGS, "backups")
            "export.register" -> SearchRoute.Register(RegisterHandoff(account.orEmpty(), plain = true))
            "export.report" -> SearchRoute.Report(null)
            "export.ynabPlan", "export.ynab" -> SearchRoute.Page(SETTINGS, "exports")

            "settings.theme" -> SearchRoute.Page(SETTINGS, "appearance")
            "settings.language" -> SearchRoute.Page(SETTINGS, "language")
            "settings.currency", "settings.numberFormat", "settings.dateFormat" -> SearchRoute.Page(SETTINGS, "formats")
            "settings.hideAmounts" -> SearchRoute.Page(SETTINGS, "privacy")
            "settings.feedback" -> SearchRoute.Page(SETTINGS, "more")
            "settings.widgets" -> SearchRoute.Page(WIDGETS)
            // How far ahead a short bill warns: a row of the Widgets page's nudges, under bill nudges.
            "settings.dueWithin" -> SearchRoute.Page(WIDGETS, "nudges")

            "assistant.open" -> SearchRoute.Assistant(false)
            "assistant.settings" -> SearchRoute.Assistant(true)

            "learn.home" -> SearchRoute.Learn()
            "learn.startHere" -> SearchRoute.Learn(part = "startHere")
            "learn.item" -> SearchRoute.Learn(d.text("learnKind"), d.text("learnId"))
            "learn.milestones" -> SearchRoute.Learn(part = "milestones")
            "learn.checkin", "learn.checkinReminder" -> SearchRoute.Learn(part = "checkin")
            "help.contextual" -> SearchRoute.Help(d.text("anchor"))

            "attention.overview" -> SearchRoute.Tab(0)
            "budget.overspent" -> SearchRoute.Budget("overspent", month = month)
            "budget.underfunded", "bills.funding" -> SearchRoute.Budget("underfunded", month = month)
            "savedViews.repair" -> SearchRoute.Register(RegisterHandoff(plain = true))
            else -> null
        }
    }

    private fun report(view: String, d: SearchDestination) = SearchRoute.Report(view, d.text("from") ?: d.text("month"), d.text("to") ?: d.text("month"), d.text("accountId"), d.text("categoryId"))

    private fun fill(d: SearchDestination): JSONObject? {
        val fill = JSONObject()
        d.text("accountId")?.let { fill.put("accountId", it) }
        d.text("categoryId")?.let { fill.put("categoryId", it) }
        d.text("payee")?.let { fill.put("payee", it) }
        return fill.takeIf { it.length() > 0 }
    }

    private fun categoryChip(category: String, subcategory: String?) = JSONObject().put("kind", "category").put("categoryId", category).apply {
        if (subcategory != null) put("subcategoryId", subcategory)
    }

    private fun period(d: SearchDestination, month: String?): JSONObject? {
        val from = d.text("from") ?: month?.let { "$it-01" } ?: return null
        val to = d.text("to") ?: month?.let { java.time.YearMonth.parse(it).atEndOfMonth().toString() } ?: return null
        return JSONObject().put("kind", "dateRange").put("from", from).put("to", to)
    }

    private fun chipView(d: SearchDestination, chip: JSONObject): SearchRoute {
        val chips = JSONArray().put(chip)
        // The day a count was counted through (Needs a category's `to`, the engine's): the list ends
        // there, as Budget's notice opens it, so a later entry isn't listed under today's count.
        d.text("to")?.let { chips.put(JSONObject().put("kind", "dateRange").put("from", d.text("from").orEmpty()).put("to", it)) }
        val given = d.filters
        for (i in 0 until given.length()) given.optJSONObject(i)?.let(chips::put)
        return SearchRoute.Register(RegisterHandoff(d.text("accountId").orEmpty(), chips = chips, ids = d.transactionIds, text = d.text("text").orEmpty()))
    }

    /** `transactions.query`'s handoff: ids win; text and chips narrow within them. */
    fun handoff(d: SearchDestination) = RegisterHandoff(
        account = d.text("accountId").orEmpty(), lineKeys = d.list("lineKeys").orEmpty(), ids = d.transactionIds,
        text = d.text("text").orEmpty(), chips = d.filters, revision = d.text("revision"),
    )
}
