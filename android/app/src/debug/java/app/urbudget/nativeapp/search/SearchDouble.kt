package app.urbudget.nativeapp.search

import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.YearMonth
import java.util.Locale

/**
 * Debug builds only (Request 57): a stand-in for the engine's search session, started with
 * `adb shell am start ... --ez searchDouble true`, until the engine's search branch is merged. It
 * follows the contract's shapes (docs/plans/2026-12-17-search-review/contract.md) over the open
 * budget, which the app hands it in [SearchBackends.debugBudget]: discovery by plain substring, one
 * answer ("spent on X", "X balance"), choices when an account isn't named, and Go to and Learn rows
 * from a copy of the registry's Android titles. It is not the engine's matcher or ranking, and the
 * register's own reads (register_*) are left to the app's local matching: it answers those as an
 * engine without them would.
 */
object SearchDouble : SearchService {
    @JvmStatic
    fun install() { SearchBackends.override = this }

    private var sessions = 0
    private var keys = 0
    private val open = HashMap<String, String>() // session -> contextKey

    private data class Go(val key: String, val group: String, val title: String, val aliases: List<String>)
    private val registry = listOf(
        Go("reports.overview", "goTo", "Reports", listOf("reports", "report", "overview", "charts")),
        Go("report.spending.categories", "goTo", "Spending by category", listOf("where did my money go", "spending", "spending report", "spending by category", "category report")),
        Go("report.spending.payees", "goTo", "Spending by payee", listOf("spending by payee", "who do i pay most", "top payees")),
        Go("report.spending.trends", "goTo", "Spending over time", listOf("spending over time", "spending trend", "monthly spending")),
        Go("report.spending.calendar", "goTo", "Spending calendar", listOf("spending calendar", "daily spending")),
        Go("report.income.incomeExpense", "goTo", "Income vs. spending", listOf("income vs spending", "income versus spending", "am i spending less than i earn", "income and expenses")),
        Go("report.income.sources", "goTo", "Income sources", listOf("income sources", "where does my income come from")),
        Go("report.income.cashflow", "goTo", "In and out", listOf("in and out", "cash flow", "cashflow")),
        Go("report.networth.networth", "goTo", "Net worth over time", listOf("net worth", "net worth over time", "what am i worth")),
        Go("report.networth.balances", "goTo", "Net worth by account", listOf("net worth by account", "balances by account", "account balances over time")),
        Go("report.balance.balance", "goTo", "Balance sheet", listOf("balance sheet", "assets and liabilities", "what do i own and owe")),
        Go("report.investments.performance", "goTo", "Investment performance", listOf("investment performance", "how are my investments doing", "returns")),
        Go("report.investments.allocation", "goTo", "Investment allocation", listOf("allocation", "asset allocation")),
        Go("report.investments.earnings", "goTo", "Investment income and costs", listOf("dividends", "interest earned", "investment income")),
        Go("report.forecast.forecast", "goTo", "Forecast balances", listOf("forecast", "whats coming up", "future balances")),
        Go("report.forecast.age", "goTo", "Cash age", listOf("cash age", "age of money")),
        Go("budget.month", "goTo", "Budget", listOf("budget", "go to month")),
        Go("budget.unassigned", "goTo", "Unassigned", listOf("ready to assign", "unassigned", "to be budgeted")),
        Go("budget.moves", "goTo", "Movement history", listOf("movement history", "money moves", "recent changes")),
        Go("budget.moveMoney", "goTo", "Move money", listOf("move money", "move funds", "cover overspending")),
        Go("budget.undo", "goTo", "Undo", listOf("undo")),
        Go("budget.redo", "goTo", "Redo", listOf("redo")),
        Go("budget.quickAssign", "goTo", "Quick assign", listOf("quick assign", "auto assign", "fund targets")),
        Go("budget.reduceOverfunding", "goTo", "Reduce overfunding", listOf("reduce overfunding", "overfunded")),
        Go("budget.onlyAvailable", "goTo", "Only use available money", listOf("only use available money", "only available money")),
        Go("budget.snooze", "goTo", "Snooze a target", listOf("snooze", "snooze target")),
        Go("budget.newGroup", "goTo", "New group", listOf("new group", "add group")),
        Go("budget.newCategory", "goTo", "New category", listOf("new category", "add category")),
        Go("budget.subcategories", "goTo", "Manage subcategories", listOf("subcategories", "manage subcategories", "add subcategory")),
        Go("budget.forecastTreatment", "goTo", "Forecast treatment", listOf("forecast treatment")),
        Go("accounts.add", "goTo", "Add account", listOf("add account", "new account")),
        Go("accounts.closeReopen", "goTo", "Close or reopen an account", listOf("close account", "reopen account", "archive account")),
        Go("accounts.edit", "goTo", "Edit account", listOf("edit account", "rename account")),
        Go("accounts.reconciledConfirm", "goTo", "Confirm changes to reconciled entries", listOf("confirm changes to reconciled entries", "protect reconciled entries")),
        Go("accounts.cardPayment", "goTo", "Card payment", listOf("card payment", "credit card payment")),
        Go("accounts.payCard", "goTo", "Pay a card", listOf("pay card", "pay credit card", "pay off card")),
        Go("accounts.reconcile", "goTo", "Reconcile", listOf("reconcile", "check against bank", "checking against your bank")),
        Go("transactions.add", "goTo", "Add transaction", listOf("add transaction", "add expense", "new transaction", "add purchase", "record expense")),
        Go("transactions.addIncome", "goTo", "Add income", listOf("add income", "record income", "paycheck")),
        Go("transactions.transfer", "goTo", "Transfer", listOf("transfer", "move between accounts")),
        Go("transactions.all", "goTo", "Transactions", listOf("transactions", "register", "all transactions")),
        Go("schedules.list", "goTo", "Scheduled", listOf("scheduled", "scheduled transactions", "schedules", "recurring", "bills")),
        Go("loans.setup", "goTo", "Set up a payoff plan", listOf("set up a plan", "payoff plan", "loan plan", "plan")),
        Go("loans.editPlan", "goTo", "Edit payoff plan", listOf("edit plan", "change payoff plan")),
        Go("loans.recordPayment", "goTo", "Record a loan payment", listOf("record payment", "loan payment")),
        Go("loans.changePayment", "goTo", "Change the monthly payment", listOf("change monthly payment")),
        Go("loans.scenario", "goTo", "Try a one-off payment", listOf("one off payment", "what if i pay more")),
        Go("loans.compare", "goTo", "Compare loans", listOf("compare loans", "debt payoff", "avalanche", "snowball")),
        Go("payees.rules", "goTo", "Payees & rules", listOf("payees", "payee rules", "rules", "payees and rules")),
        Go("settings.flagNames", "goTo", "Flag names", listOf("flag names", "rename flags")),
        Go("imports.bankFile", "goTo", "Import bank file", listOf("import bank file", "import statement", "import csv", "import ofx", "import")),
        Go("imports.ynab", "goTo", "Import from YNAB", listOf("ynab", "import from ynab", "ynab import")),
        Go("imports.syncConflicts", "goTo", "Sync conflicts", listOf("sync conflicts", "conflicts")),
        Go("library.open", "goTo", "Budgets", listOf("budgets", "switch budget", "budget library", "open budget")),
        Go("library.create", "goTo", "New budget", listOf("new budget", "create budget")),
        Go("library.practice", "goTo", "Practice budget", listOf("practice", "practice budget")),
        Go("library.freshStart", "goTo", "Start over", listOf("start over", "make a fresh start", "fresh start")),
        Go("library.trash", "goTo", "Trash", listOf("trash", "restore budget", "deleted budgets")),
        Go("data.backups", "goTo", "Backups", listOf("backups", "backup history", "restore backup")),
        Go("data.backupRetention", "goTo", "Backup retention", listOf("backup retention", "keep backups", "how many backups")),
        Go("export.register", "goTo", "Export transactions", listOf("export transactions", "export csv", "export register")),
        Go("export.report", "goTo", "Export a report", listOf("export report")),
        Go("export.budget", "goTo", "Full backup file", listOf("export budget", "full backup", "backup file", "export everything")),
        Go("settings.theme", "goTo", "Theme", listOf("theme", "dark mode", "light mode", "appearance")),
        Go("settings.language", "goTo", "Language", listOf("language", "change language")),
        Go("settings.currency", "goTo", "Currency", listOf("currency", "change currency")),
        Go("settings.numberFormat", "goTo", "Number format", listOf("number format", "decimal separator")),
        Go("settings.dateFormat", "goTo", "Date format", listOf("date format")),
        Go("settings.hideAmounts", "goTo", "Hide amounts in the app", listOf("hide amounts", "privacy", "privacy and data")),
        Go("settings.feedback", "goTo", "Send feedback", listOf("feedback", "send feedback", "contact support", "report a problem")),
        Go("settings.dueWithin", "goTo", "Due within", listOf("due within", "bill warnings", "short bill warnings")),
        Go("learn.home", "learn", "Learn", listOf("learn", "lessons", "tutorial")),
        Go("learn.startHere", "learn", "Start here", listOf("start here", "getting started", "get started")),
        Go("learn.milestones", "learn", "First month", listOf("first month", "milestones")),
        Go("learn.checkin", "learn", "Weekly check-in", listOf("weekly check in", "check in", "checkin", "weekly review")),
        Go("learn.checkinReminder", "learn", "Check-in reminder", listOf("check in reminder", "checkin reminder")),
        Go("help.contextual", "learn", "Help", listOf("help", "help on this page")),
        Go("attention.overview", "attention", "What needs attention", listOf("what needs attention", "needs attention")),
    )

    @Synchronized
    override fun call(method: String, params: JSONObject): Any? = when (method) {
        "search_open" -> { val s = "double-${++sessions}"; open[s] = "k${++keys}"; opened(s) }
        "search_refresh" -> { val s = params.getString("session"); if (s !in open) error("SEARCH_NO_SESSION: unknown session"); open[s] = "k${++keys}"; opened(s) }
        "search_sources" -> JSONObject().put("contextKey", open[params.optString("session")] ?: error("SEARCH_NO_SESSION: unknown session"))
        "search_resolve" -> JSONObject().put("valid", true).put("destination", params.getJSONObject("destination"))
        "search_close" -> { open.remove(params.optString("session")); JSONObject.NULL }
        "search_query" -> query(params.getJSONObject("context"), params.getJSONObject("request"))
        else -> throw UnsupportedOperationException("Unknown native service command: $method")
    }

    private fun opened(session: String) = JSONObject().put("session", session).put("contextKey", open[session]).put("languageEpoch", 1).put("budget", "complete")

    private fun query(context: JSONObject, request: JSONObject): JSONObject {
        val session = request.getString("session")
        val key = open[session] ?: error("SEARCH_NO_SESSION: unknown session")
        val text = request.optString("text").trim()
        val words = text.lowercase(Locale.ROOT)
        val scope = request.optString("scope", "all")
        val only = request.optString("group").ifEmpty { null }
        val hidden = context.optJSONObject("privacy")?.optBoolean("hideAmounts") == true
        val today = context.optJSONObject("calculation")?.optString("asOfDate")?.let { runCatching { LocalDate.parse(it) }.getOrNull() } ?: LocalDate.now()
        val month = context.optJSONObject("calculation")?.optString("viewMonth")?.ifEmpty { null } ?: YearMonth.from(today).toString()
        val budget = if (context.has("budget")) SearchBackends.debugBudget else null
        val handlers = context.optJSONArray("handlers")?.let { a -> (0 until a.length()).associate { a.getJSONObject(it).optString("key") to a.getJSONObject(it).optString("title") } }.orEmpty()
        val page = JSONObject().put("contract", SearchWire.CONTRACT).put("session", session).put("request", request.getLong("request"))
            .put("contextKey", key).put("languageEpoch", 1)
        val interpretation = JSONObject().put("catalogVersion", 1)
        val groups = LinkedHashMap<String, MutableList<JSONObject>>()
        fun add(group: String, hit: JSONObject) { groups.getOrPut(group) { ArrayList() }.add(hit) }
        var best: JSONObject? = null
        if (words.isNotEmpty() && budget != null && scope in setOf("all", "transactions", "budget")) {
            val accounts = budget.optJSONArray("accounts").objects()
            val categories = budget.optJSONArray("categories").objects()
            val transactions = budget.optJSONArray("transactions").objects()
            val names = (accounts + categories).associate { it.optString("id") to it.optString("name") }
            // An answer: "spent on X" over this month, from the same rows its destination lists.
            val spent = Regex("^(?:how much (?:did i )?)?spen[dt] (?:on |at )?(.+?)(?: this month)?\\??$").find(words)
            val category = spent?.groupValues?.get(1)?.let { want -> categories.firstOrNull { it.optString("name").lowercase(Locale.ROOT) == want } }
            if (category != null) {
                val id = category.optString("id")
                val from = YearMonth.from(today).atDay(1).toString(); val to = today.toString()
                val ids = ArrayList<String>(); var total = 0L
                transactions.filter { it.optString("date") in from..to }.forEach { t ->
                    val lines = t.optJSONArray("splits").objects().filter { it.optString("categoryId") == id }
                    if (lines.isNotEmpty()) { ids += t.optString("id"); total += lines.sumOf { it.optLong("amount") } }
                }
                val period = JSONObject().put("from", from).put("to", to).put("rule", "thisMonth").put("wholeMonths", false)
                interpretation.put("intent", "spentIn").put("period", period)
                best = hit("answer:spent:$id", "category", "intent", category.optString("name"), JSONObject().put("categoryId", id).put("path", JSONArray(listOf(category.optString("group"), category.optString("name")))))
                    .put("answer", JSONObject().put("intent", "spentIn").put("summary", "spentAcross").put("asOf", today.toString()).put("period", period)
                        .put("subject", JSONObject().put("kind", "category").put("id", id).put("name", category.optString("name")))
                        .put("figures", JSONArray().put(JSONObject().put("role", "spent").put("amount", -total)).put(JSONObject().put("role", "count").put("count", ids.size)))
                        .put("transactions", JSONArray(ids)))
                    .put("destination", destination("transactions.query", JSONObject().put("transactionIds", JSONArray(ids))))
                    .put("related", JSONArray().put(related("activity", destination("budget.categoryActivity", JSONObject().put("categoryId", id).put("month", month))))
                        .put(related("target", destination("budget.category", JSONObject().put("categoryId", id).put("month", month))))
                        .put(related("definition", destination("learn.item", JSONObject().put("learnKind", "term").put("learnId", "available")))))
            }
            // A balance without an account named: the person picks one.
            if (best == null && (words == "balance" || words == "account balance")) {
                best = hit("choice:balance", "account", "intent", "balance", JSONObject())
                    .put("choices", JSONArray(accounts.filter { !it.optBoolean("archived") }.map { a ->
                        hit("account:${a.optString("id")}", "account", "intent", a.optString("name"), JSONObject().put("accountId", a.optString("id")))
                            .put("destination", destination("accounts.register", JSONObject().put("accountId", a.optString("id"))))
                    }))
            }
            if (scope != "transactions") {
                categories.filter { it.optString("name").lowercase(Locale.ROOT).contains(words) || (category != null && it === category) }.forEach { c ->
                    add("categories", hit("category:${c.optString("id")}", "category", "words", c.optString("name"),
                        JSONObject().put("categoryId", c.optString("id")).put("path", JSONArray(listOf(c.optString("group"), c.optString("name")))).put("month", month))
                        .put("destination", destination("budget.category", JSONObject().put("categoryId", c.optString("id")).put("month", month)))
                        .put("related", JSONArray().put(related("spendingThisMonth", null).put("link", JSONObject().put("intent", "spentIn")
                            .put("subject", JSONObject().put("kind", "category").put("id", c.optString("id")).put("name", c.optString("name")))))
                            .put(related("activity", destination("budget.categoryActivity", JSONObject().put("categoryId", c.optString("id")).put("month", month))))))
                }
                accounts.filter { it.optString("name").lowercase(Locale.ROOT).contains(words) }.forEach { a ->
                    add("accounts", hit("account:${a.optString("id")}", "account", "words", a.optString("name"), JSONObject().put("accountId", a.optString("id")).put("inactive", a.optBoolean("archived")))
                        .put("destination", destination("accounts.register", JSONObject().put("accountId", a.optString("id")))))
                }
            }
            if (scope != "budget") {
                transactions.map { it.optString("payee") }.filter { it.lowercase(Locale.ROOT).contains(words) }.distinct().forEach { payee ->
                    add("payees", hit("payee:$payee", "payee", "words", payee, JSONObject().put("matched", "payee"))
                        .put("destination", destination("payees.history", JSONObject().put("payee", payee))))
                }
                val found = transactions.filter { t ->
                    t.optString("payee").lowercase(Locale.ROOT).contains(words) || t.optString("memo").lowercase(Locale.ROOT).contains(words) ||
                        t.optJSONArray("splits").objects().any { it.optString("memo").lowercase(Locale.ROOT).contains(words) || names[it.optString("categoryId")].orEmpty().lowercase(Locale.ROOT).contains(words) }
                }.sortedByDescending { it.optString("date") }
                found.forEach { t ->
                    val memo = t.optString("memo").lowercase(Locale.ROOT).contains(words) && !t.optString("payee").lowercase(Locale.ROOT).contains(words)
                    val fields = JSONObject().put("date", t.optString("date")).put("accountId", t.optString("accountId")).put("amount", t.optLong("amount"))
                        .put("matched", if (memo) "memo" else "payee")
                    if (memo && !hidden) fields.put("excerpt", t.optString("memo"))
                    add("transactions", hit("transaction:${t.optString("id")}", "transaction", "words", t.optString("payee"), fields)
                        .put("destination", destination("transactions.focus", JSONObject().put("transactionId", t.optString("id")).put("accountId", t.optString("accountId")))))
                }
                if (found.isNotEmpty()) seeAll = destination("transactions.query", JSONObject().put("text", text).put("transactionIds", JSONArray(found.map { it.optString("id") })))
            }
        }
        if (words.isNotEmpty() && scope in setOf("all", "goTo", "learn")) {
            registry.filter { (scope != "learn" || it.group == "learn") && (scope != "goTo" || it.group != "learn") && handlers.containsKey(it.key) }
                .filter { g -> g.title.lowercase(Locale.ROOT).contains(words) || g.aliases.any { it.contains(words) } }
                .forEach { g -> add(if (g.group == "learn") "learn" else "goTo", hit("goTo:${g.key}", "page", "words", handlers[g.key]?.ifEmpty { null } ?: g.title, JSONObject())
                    .put("destination", destination(g.key, JSONObject()))) }
        }
        val order = listOf("payees", "transactions", "savedViews", "categories", "accounts", "bills", "loans", "holdings", "attention", "goTo", "learn")
        val list = JSONArray()
        if (best == null) best = order.firstNotNullOfOrNull { groups[it]?.firstOrNull() }?.also { top -> groups.values.forEach { it.remove(top) } }
        order.filter { only == null || it == only }.forEach { kind ->
            val hits = groups[kind] ?: return@forEach
            if (hits.isEmpty()) return@forEach
            val shown = if (only != null) hits.take(request.optInt("pageSize", 50)) else hits.take(3)
            val group = JSONObject().put("kind", kind).put("hits", JSONArray(shown)).put("total", hits.size).put("more", hits.size > shown.size).put("state", "complete")
            if (kind == "transactions") seeAll?.let { group.put("seeAll", it) }
            list.put(group)
        }
        seeAll = null
        best?.let { page.put("best", it) }
        val sources = JSONArray()
        listOf("app", "learn", "budget", "savedViews", "attention").forEach { s ->
            sources.put(JSONObject().put("source", s).put("state", if (s == "budget" && budget == null) "unavailable" else "complete"))
        }
        return page.put("interpretation", interpretation).put("groups", list).put("sources", sources)
    }

    private var seeAll: JSONObject? = null

    private fun hit(key: String, kind: String, reason: String, title: String, fields: JSONObject) =
        JSONObject().put("key", key).put("kind", kind).put("reason", reason).put("title", title).put("fields", fields)

    private fun destination(key: String, args: JSONObject) = JSONObject().put("key", key).put("args", args)

    private fun related(role: String, destination: JSONObject?) = JSONObject().put("role", role).also { r -> destination?.let { r.put("destination", it) } }

    private fun JSONArray?.objects(): List<JSONObject> = (0 until (this?.length() ?: 0)).mapNotNull { this!!.optJSONObject(it) }
}
