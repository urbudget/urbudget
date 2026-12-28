package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.supportsDeposits

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.togetherWith
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.fadeOut
import androidx.compose.animation.fadeIn
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.AnimatedContent
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.material3.IconButton
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowLeft
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.semantics.role
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.CompareArrows
import androidx.compose.material.icons.automirrored.outlined.ReceiptLong
import androidx.compose.material.icons.outlined.AccountBalance
import androidx.compose.material.icons.outlined.AccountBalanceWallet
import androidx.compose.material.icons.outlined.Dashboard
import androidx.compose.material.icons.outlined.Category
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.outlined.FileDownload
import androidx.compose.material.icons.outlined.Insights
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.PieChart
import androidx.compose.material.icons.outlined.Savings
import androidx.compose.material.icons.outlined.Timeline
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.movableContentOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import app.urbudget.nativeapp.backsBudget
import app.urbudget.nativeapp.LIQUIDITY_VIEW
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.BalancesView
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.MiniBarsModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.CategoryStatuses
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.DrillTarget
import app.urbudget.nativeapp.ForecastData
import app.urbudget.nativeapp.ForecastView
import app.urbudget.nativeapp.INVESTMENTS_REPORT
import app.urbudget.nativeapp.SAVINGS_REPORT
import app.urbudget.nativeapp.isCertificateAccount
import app.urbudget.nativeapp.keepsDeposits
import app.urbudget.nativeapp.savingsFilterGroups
import app.urbudget.nativeapp.savingsView
import app.urbudget.nativeapp.LegendItem
import app.urbudget.nativeapp.MonthRange
import app.urbudget.nativeapp.PageHelp
import app.urbudget.nativeapp.pageTarget
import app.urbudget.nativeapp.OverviewCard
import app.urbudget.nativeapp.OverviewModel
import app.urbudget.nativeapp.PayeeRow
import app.urbudget.nativeapp.PayeeView
import app.urbudget.nativeapp.Portfolio
import app.urbudget.nativeapp.RangePreset
import app.urbudget.nativeapp.ReportBudget
import app.urbudget.nativeapp.ForecastSummary
import app.urbudget.nativeapp.parseForecastSummary
import app.urbudget.nativeapp.reportMoney
import app.urbudget.nativeapp.ReportData
import app.urbudget.nativeapp.ReportOptions
import app.urbudget.nativeapp.ReportScope
import app.urbudget.nativeapp.ReportView
import app.urbudget.nativeapp.ScopedResult
import app.urbudget.nativeapp.UNCATEGORIZED_BUCKET
import app.urbudget.nativeapp.accountFilterGroups
import app.urbudget.nativeapp.balanceAccounts
import app.urbudget.nativeapp.categoriesApply
import app.urbudget.nativeapp.categoryFilterGroups
import app.urbudget.nativeapp.defaultRange
import app.urbudget.nativeapp.drillFrom
import app.urbudget.nativeapp.drillMonths
import app.urbudget.nativeapp.SubcategoryChoice
import app.urbudget.nativeapp.CategoryBreakdown
import app.urbudget.nativeapp.subcategoryRequest
import app.urbudget.nativeapp.categoryBreakdown
import app.urbudget.nativeapp.filterLine
import app.urbudget.nativeapp.filterSummary
import app.urbudget.nativeapp.firstDay
import app.urbudget.nativeapp.forecastView
import app.urbudget.nativeapp.holdingAccountIds
import app.urbudget.nativeapp.investedNote
import app.urbudget.nativeapp.investmentsView
import app.urbudget.nativeapp.lastDay
import app.urbudget.nativeapp.localeWeekStart
import app.urbudget.nativeapp.overviewModel
import app.urbudget.nativeapp.PeriodKind
import app.urbudget.nativeapp.ReportMonth
import app.urbudget.nativeapp.period
import app.urbudget.nativeapp.periodAnchor
import app.urbudget.nativeapp.periodAt
import app.urbudget.nativeapp.periodKind
import app.urbudget.nativeapp.periodLabel
import app.urbudget.nativeapp.showsStrip
import app.urbudget.nativeapp.stepPeriod
import app.urbudget.nativeapp.stripModel
import app.urbudget.nativeapp.stripWindow
import app.urbudget.nativeapp.parseForecast
import app.urbudget.nativeapp.parsePortfolio
import app.urbudget.nativeapp.BalanceSheetView
import androidx.compose.material3.TextButton
import app.urbudget.nativeapp.balanceSheetView
import app.urbudget.nativeapp.BalanceSheetData
import app.urbudget.nativeapp.parseBalanceSheet
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import app.urbudget.nativeapp.parseReport
import app.urbudget.nativeapp.parseReportBudget
import app.urbudget.nativeapp.rangeApplies
import app.urbudget.nativeapp.rememberView
import app.urbudget.nativeapp.reportOfView
import app.urbudget.nativeapp.reportPlace
import app.urbudget.nativeapp.reportView
import app.urbudget.nativeapp.reportMonthName
import app.urbudget.nativeapp.shiftMonth
import app.urbudget.nativeapp.toggleChartAccount
import app.urbudget.nativeapp.viewToOpen
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.YearMonth
import kotlin.math.abs

/** One of the reports as the screen names it: its name, the question it answers, and its icon. */
private data class ReportInfo(val id: String, val name: Int, val question: Int, val icon: ImageVector)

private val ReportList = listOf(
    ReportInfo("spending", R.string.report_spending, R.string.reports_ask_spending, Icons.Outlined.PieChart),
    ReportInfo("income", R.string.report_income, R.string.reports_ask_income, Icons.AutoMirrored.Outlined.CompareArrows),
    ReportInfo("networth", R.string.net_worth, R.string.reports_ask_net_worth, RisingChart),
    ReportInfo("balance", R.string.reports_balance_sheet, R.string.reports_ask_balance, Icons.Outlined.AccountBalance),
    ReportInfo(INVESTMENTS_REPORT, R.string.section_investments, R.string.reports_ask_investments, Icons.Outlined.Insights),
    ReportInfo(SAVINGS_REPORT, R.string.savings_deposits, R.string.deposit_how_are_my_savings_doing, Icons.Outlined.Savings),
    ReportInfo("forecast", R.string.report_forecast, R.string.reports_ask_forecast, Icons.Outlined.Timeline),
)

/**
 * The reports that need an account of their own kind to have anything to say: Investments, once one
 * has holdings or certificates, and Savings & Deposits, once one is for either, with its Liquidity
 * once certificates back the budget.
 */
private data class ReportsOffered(val holdings: Boolean, val savings: Boolean, val liquidity: Boolean) {
    fun has(report: String) = when (report) { INVESTMENTS_REPORT -> holdings; SAVINGS_REPORT -> savings; else -> true }
    /** Whether there's a [view] by that id to open: its report is offered, and it has something to say. */
    fun opens(view: String) = reportPlace(view)?.let { has(it.first) } == true && (view != LIQUIDITY_VIEW || liquidity)
    val list get() = ReportList.filter { has(it.id) }
    /** The view an id opens at: its own, or its report's first where there's nothing for that one to say. */
    fun view(view: String) = if (view == LIQUIDITY_VIEW && !liquidity) SAVINGS_REPORT else view

    companion object {
        fun of(budget: JSONObject): ReportsOffered {
            val accounts = budget.rows("accounts")
            return ReportsOffered(holdingAccountIds(budget).isNotEmpty() || accounts.any { it.isCertificateAccount() }, accounts.any { it.keepsDeposits() }, budget.backsBudget())
        }
    }
}

/** A report to open from search: a view (null for the overview) and its months. */
internal data class ReportRequest(val key: Int, val view: String?, val from: String?, val to: String?)

/** What each view is called on its report's switch: short, since the report's name says the rest. */
private val ViewLabels = mapOf(
    "categories" to R.string.reports_categories_filter, "payees" to R.string.payees_title, "trends" to R.string.reports_trends_short, "calendar" to R.string.reports_calendar_short,
    "incomeExpense" to R.string.reports_view_vs_spending, "income" to R.string.reports_sources, "cashflow" to R.string.reports_view_in_out,
    "networth" to R.string.reports_trends_short, "balances" to R.string.reports_by_account,
    "performance" to R.string.reports_performance, "allocation" to R.string.reports_allocation, "investIncome" to R.string.ibkr_income_costs,
    "forecast" to R.string.reports_view_balances, "age" to R.string.report_cash_age,
    SAVINGS_REPORT to R.string.deposit_balances, LIQUIDITY_VIEW to R.string.deposit_liquidity,
)

/** The view of a report that is open, by the id its body has always had. */
private data class ViewInfo(val id: String) {
    /** Whether the Categories filter applies to it. */
    val categories: Boolean get() = categoriesApply(id)
}

/** The months chosen, or nothing while each view still opens on its own. */
private val RangeSaver = listSaver<MonthRange?, String>({ it?.let { r -> listOf(r.preset.name, r.from, r.to) } ?: emptyList() },
    { if (it.size < 3) null else MonthRange(runCatching { RangePreset.valueOf(it[0]) }.getOrDefault(RangePreset.Custom), it[1], it[2]) })
private val IdSetSaver = listSaver<Set<String>, String>({ it.toList() }, { it.toSet() })

/**
 * The report a "Use report settings" left, as it was: its view, what was pinned and open there
 * ([ChartPick.snapshot]), its lists opened out, and where its list was scrolled to ([item] and
 * [offset]). Back from the report it opened comes back to it.
 */
private class ReportOrigin(val view: String, val pick: List<String>, val expanded: Set<String>, val item: Int = 0, val offset: Int = 0)
private const val PICK_PARTS = 7
private val OriginSaver = listSaver<ReportOrigin?, String>(
    { it?.let { o -> listOf(o.view, o.item.toString(), o.offset.toString()) + o.pick + o.expanded } ?: emptyList() },
    { if (it.size <= PICK_PARTS + 2) null else ReportOrigin(it[0], it.subList(3, PICK_PARTS + 3), it.drop(PICK_PARTS + 3).toSet(), it[1].toIntOrNull() ?: 0, it[2].toIntOrNull() ?: 0) },
)

/**
 * A report request: the budget snapshot (by identity), the filter, the retry attempt, and today, which
 * ends the engine's calendar and says which month is still going ("YYYY-MM-DD").
 */
private data class ReportKey(val budget: JSONObject, val from: String, val to: String, val accounts: List<String>, val categories: List<String>, val attempt: Int,
                             val today: String) {
    fun filter(): JSONObject = JSONObject().put("from", from).put("to", to).put("accountIds", JSONArray(accounts)).put("categoryIds", JSONArray(categories)).put("today", today)
}
/** Models carry words, so each key holds the interface's language too: a new language rebuilds them. */
/** What the overview's cards are about: its month, in a language, for the reports there are, as of a day. */
private data class OverviewScope(val month: String, val language: Any?, val offered: ReportsOffered, val today: LocalDate)
private data class ViewKey(val data: ReportKey, val id: String, val options: ReportOptions, val scope: ReportScope, val language: Any?)
private data class ForecastKey(val budget: JSONObject, val today: LocalDate, val months: Int, val accounts: List<String>, val attempt: Int)
private data class ForecastViewKey(val data: ForecastKey, val language: Any?)
private data class DrillRequest(val key: ReportKey, val target: DrillTarget)

/**
 * The report's key for a drill: a category opened for one month (Over time's pinned month) reads that
 * month's lines, breakdown and export alone; every other drill reads the report's months.
 */
private fun ReportKey.within(target: DrillTarget): ReportKey {
    val months = drillMonths(target) ?: return this
    return copy(from = months.first, to = months.second)
}

/**
 * The transactions behind a figure, kept by what they're of (the target, the report's months, accounts
 * and categories, and a category's subcategory choice, [SubcategoryChoice]) rather than by the budget
 * snapshot a [ReportKey] holds: an edit, in the editor or the register it opened, refreshes them in place.
 */
private data class DrillScope(val target: DrillTarget, val from: String, val to: String, val accounts: List<String>, val categories: List<String>,
                              val choice: String = SubcategoryChoice.ALL) {
    fun fits(key: ReportKey) = key.from == from && key.to == to && key.accounts == accounts && key.categories == categories
    companion object {
        fun of(key: ReportKey, target: DrillTarget) = DrillScope(target, key.from, key.to, key.accounts, key.categories, target.choice)
    }
}
private val DrillSaver = listSaver<DrillScope?, String>(
    { it?.let { d ->
        listOf(JSONObject().put("title", d.target.title).put("dimension", d.target.dimension).put("key", d.target.key).put("dayFrom", d.target.from).put("dayTo", d.target.to)
            .put("from", d.from).put("to", d.to).put("accounts", JSONArray(d.accounts)).put("categories", JSONArray(d.categories)).put("choice", d.choice).toString())
    } ?: emptyList() },
    { saved ->
        saved.firstOrNull()?.let { runCatching { JSONObject(it) }.getOrNull() }?.let { j ->
            fun list(name: String) = j.optJSONArray(name)?.let { a -> (0 until a.length()).map { a.optString(it) } }.orEmpty()
            fun day(name: String) = j.optString(name).takeIf { j.has(name) && !j.isNull(name) && it.isNotEmpty() }
            DrillScope(DrillTarget(j.optString("title"), j.optString("dimension"), j.optString("key"), day("dayFrom"), day("dayTo")),
                j.optString("from"), j.optString("to"), list("accounts"), list("categories"), j.optString("choice"))
        }
    },
)

/** Parses a budget for reports once per snapshot and language, from whichever worker asks first. */
private class ReportBudgetCache {
    private var last: Triple<JSONObject, Any?, ReportBudget>? = null
    @Synchronized
    fun get(budget: JSONObject, today: LocalDate): ReportBudget {
        val words = Words.source
        last?.let { if (it.first === budget && it.second === words) return it.third }
        return parseReportBudget(budget, today).also { last = Triple(budget, words, it) }
    }
}

/**
 * The last few reports' figures, by their exact request: stepping back to a period, or to one
 * fetched ahead, needs no new request. Belongs to one snapshot of the budget.
 */
private class FigureCache {
    private val held = object : LinkedHashMap<ReportKey, ReportData>(16, .75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<ReportKey, ReportData>?) = size > 8
    }
    operator fun get(key: ReportKey): ReportData? = held[key]
    operator fun set(key: ReportKey, value: ReportData) { held[key] = value }
}

/**
 * Reports open on an overview with a card for each report: its question, one figure and a
 * small chart, over the last six months. A card opens its report. A report answers its question
 * in a few views, chosen by one switch under its title, with one line saying which months and
 * accounts it covers; each report comes back on the view it was last on. Investments, and Savings
 * & Deposits, are there with their cards once an account is for them ([ReportsOffered]).
 */
@Composable
internal fun ReportsScreen(budget: JSONObject, report: JSONObject?, summary: JSONObject?, month: String, onMonth: (String) -> Unit, vm: BudgetViewModel,
                           bar: @Composable RowScope.() -> Unit, viewOnly: Boolean, openRegister: ((RegisterTarget) -> Unit)? = null,
                           setUpHoldings: ((String) -> Unit)? = null, editing: Boolean = false, returned: Int = 0, request: ReportRequest? = null,
                           editTransaction: (JSONObject) -> Unit) {
    // The open view, by its id: one of the reports there were, so a place saved before still lands on its view.
    var open by rememberSaveable { mutableStateOf<String?>(null) }
    var lastViews by rememberSaveable { mutableStateOf("") }
    // The months and accounts chosen carry from one report to the next; until some are chosen, each view opens on its own.
    var range by rememberSaveable(stateSaver = RangeSaver) { mutableStateOf<MonthRange?>(null) }
    var accounts by rememberSaveable(stateSaver = IdSetSaver) { mutableStateOf(emptySet<String>()) }
    var categories by rememberSaveable(stateSaver = IdSetSaver) { mutableStateOf(emptySet<String>()) }
    val today = LocalDate.now()
    // The report a "Use report settings" came from, while the one it opened is showing: Back goes there rather than to the overview.
    var origin by rememberSaveable(stateSaver = OriginSaver) { mutableStateOf<ReportOrigin?>(null) }
    // The same, on its way back: the page takes what was pinned and open from it as it opens, then lets it go.
    var restoring by remember { mutableStateOf<ReportOrigin?>(null) }
    val chooseView: (String) -> Unit = { view -> origin = null; lastViews = rememberView(lastViews, view); open = view }
    val openReport: (String) -> Unit = { id -> viewToOpen(id, lastViews)?.let(chooseView) }
    val openFrom: (ReportOrigin, String) -> Unit = { from, view -> chooseView(view); origin = from }
    val overview: () -> Unit = { origin = null; open = null }
    val goBack: () -> Unit = {
        val from = origin
        if (from != null) { restoring = from; chooseView(from.view) } else overview()
    }
    // A report about accounts of a kind is there only while there are some; left open, it goes with them.
    val offered = remember(budget) { ReportsOffered.of(budget) }
    // A report search opened (Request 57): its view, over its months when it has them. Taken once.
    var requestDone by remember { mutableIntStateOf(0) }
    val visible = LocalTabVisible.current
    if (visible) LaunchedEffect(request?.key) {
        val asked = request?.takeIf { it.key != requestDone } ?: return@LaunchedEffect
        requestDone = asked.key
        val view = asked.view ?: return@LaunchedEffect overview()
        if (!offered.opens(view)) return@LaunchedEffect overview()
        val from = asked.from?.take(7); val to = asked.to?.take(7)
        if (from != null && to != null && rangeApplies(view)) range = MonthRange(RangePreset.Custom, from, to)
        chooseView(view)
    }
    // An account's own page (what it holds, its certificates or its interest), opened from a report (an account's row, or one on a holding's page):
    // a page of Reports' own, over the report, which stays just as it was under it (its place in the
    // list, what's pinned and open, the page it was opened on), so Back comes straight back to it.
    var holdingsOf by rememberSaveable { mutableStateOf("") }
    val openHoldings: (String) -> Unit = { holdingsOf = it }
    // The overview keeps its place while a report is open, so Back from one comes back to the card it was opened from.
    val overviewList = rememberSaveable(saver = LazyListState.Saver) { LazyListState() }
    val place = open?.let(::reportPlace)?.takeIf { (id, _) -> offered.has(id) }
    val info = place?.let { (id, _) -> ReportList.firstOrNull { it.id == id } }
    // The open report, made once here and placed in whichever pane shows it: folding or unfolding the
    // phone moves the page rather than starting it again, so what's pinned, open or chosen on it stays.
    val reportPage = remember { movableContentOf { content: @Composable () -> Unit -> content() } }
    val shownPage: @Composable () -> Unit = {
        if (info != null && place != null) {
            // On its own a report has a way back to the overview; beside the list it needs one only to go back to where it was opened from.
            // Own the filter cache here. Returning to a retained overview must release
            // the detailed report's reference to the snapshot and its date-range index.
            val cache = remember(today) { ReportBudgetCache() }
            val context = rememberPrepared(budget, languageKey(), today) { cache.get(budget, today) }
            val back = goBack.takeIf { LocalSplitList.current == null || origin != null }
            ReportPage(ViewInfo(offered.view(place.second)), info, budget, vm, bar, cache, context, today, month, range, { range = it }, accounts, { accounts = it }, categories, { categories = it },
                chooseView, openFrom, restoring, { restoring = null }, back, openRegister, openHoldings, setUpHoldings, offered.holdings, offered.liquidity, editTransaction, editing, returned)
        }
    }
    ListDetail(
        single = {
            BackHandler(visible && open != null) { goBack() }
            if (info == null || place == null) ReportsOverview(budget, month, onMonth, vm, bar, today, openReport, offered, overviewList)
            else reportPage(shownPage)
        },
        // Side by side the list is the overview and the reports by name, and the wide side shows
        // the overview's cards or the report chosen, with the page's buttons. Back from a report
        // returns to the overview, or to the report it was opened from.
        list = { ReportsIndex(info?.id, openReport, offered, overview) },
        detail = {
            BackHandler(visible && open != null) { goBack() }
            if (info == null || place == null) ReportsOverview(budget, month, onMonth, vm, bar, today, openReport, offered, overviewList,
                title = stringResource(R.string.reports_overview))
            else reportPage(shownPage)
        },
    )
    // Over the report and whatever it has open, as the report's other pages are; an account that's gone closes it.
    if (visible && holdingsOf.isNotEmpty()) {
        val account = budget.row("accounts", holdingsOf)
        if (account == null || (account.keepsDeposits() && !budget.supportsDeposits)) LaunchedEffect(Unit) { holdingsOf = "" }
        else ScreenWindow({ holdingsOf = "" }, wide = true) {
            // Its bar has no assistant or menu: what they open belongs to the app's page under this one.
            if (account.keepsDeposits()) DepositScreen(account, budget, vm, viewOnly, onBack = { holdingsOf = "" }, bar = {}, docked = false)
            else HoldingsScreen(account, budget, vm, onBack = { holdingsOf = "" }, bar = {}, docked = false)
        }
    }
}

/** Reports' list beside the open report on a large screen: the overview, then the reports, the one open marked. */
@Composable
private fun ReportsIndex(open: String?, onOpen: (String) -> Unit, offered: ReportsOffered, overview: () -> Unit) {
    GlassTop(Modifier.fillMaxSize(), top = { PhoneTopBar(stringResource(R.string.tab_reports)) }) {
        PageList(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = 10.dp, end = 10.dp, top = 4.dp, bottom = DockRoom)) {
            item(key = "reports", contentType = "reports") {
                CardPart(top = true, bottom = true, live = true) {
                    @Composable
                    fun row(name: String, icon: ImageVector, chosen: Boolean, divider: Boolean, onClick: () -> Unit) =
                        ListRow(name, Modifier.chosenWash(chosen, ur.accentSoft, Color.Transparent).semantics { selected = chosen },
                            icon = icon, titleColor = if (chosen) ur.accent else ur.text, onClick = onClick, chevron = false, divider = divider)
                    row(stringResource(R.string.reports_overview), Icons.Outlined.Dashboard, open == null, true, overview)
                    val reports = offered.list
                    reports.forEachIndexed { i, report -> row(stringResource(report.name), report.icon, report.id == open, i < reports.lastIndex) { onOpen(report.id) } }
                }
            }
        }
    }
}

// ---------- Overview ----------

/** From this much room the overview's cards stand two across. */
private val TwoCards = 640.dp

/** The room one of the overview's cards takes, with the gap under it: kept for each while a month's are first worked out. */
private val OverviewCardRoom = 160.dp

/** Where the overview keeps its cards, one set for each month it shows. */
private const val OverviewPage = "overview"

/** What the overview's cards are worked out from; null when the engine couldn't say. */
private suspend fun loadOverview(vm: BudgetViewModel, budget: JSONObject, scope: OverviewScope): OverviewModel? = coroutineScope {
    val filter = JSONObject().put("today", scope.today.toString()).put("from", shiftMonth(scope.month, -5)).put("to", scope.month).put("accountIds", JSONArray()).put("categoryIds", JSONArray())
    // The investments, the savings and the forecast have figures of their own; without them the other cards still show.
    val held = async { if (scope.offered.holdings) vm.await("investmentsReport", filter).getOrNull() else null }
    val saved = async { if (scope.offered.savings) vm.await("savingsReport", filter).getOrNull() else null }
    val ahead = async {
        // The six-month all-account forecast is independent of the month on the overview.
        // Share only the raw summary. Amount masking and localisation still happen per page.
        vm.pages.updating<ForecastSummary?>("overviewForecast", budget, scope.today) {
            vm.await("forecast", JSONObject().put("today", scope.today.toString())
                .put("through", scope.today.plusMonths(6).toString()).put("accountIds", JSONArray())).getOrNull()
                ?.takeIf { vm.state.value.budget === budget }?.let(::parseForecastSummary)
        }
    }
    val json = vm.await("reports", filter).getOrElse { held.cancel(); saved.cancel(); ahead.cancel(); throw IllegalStateException(it.message ?: Words[R.string.reports_failed]) }
    val portfolio = held.await()
    val savings = saved.await()
    val forecast = ahead.await()
    withContext(Dispatchers.Default) {
        overviewModel(parseReport(json), reportMoney(budget), portfolio?.let(::parsePortfolio), forecast, scope.today, savings)
    }
}

/**
 * Works the overview's cards out ahead (App.kt): for the budget's month while another tab is open, so
 * opening Reports shows them at once rather than a blank page for the second they take, and for the
 * months either side, so going to one of them on the overview shows its cards at once too.
 */
internal fun warmReportsOverview(vm: BudgetViewModel, budget: JSONObject, month: String, language: Any?, open: Boolean) {
    val offered = ReportsOffered.of(budget)
    val today = LocalDate.now()
    val shown = runCatching { YearMonth.parse(month) }.getOrNull() ?: return
    val months = listOfNotNull(if (open) null else "this" to month, "before" to shown.minusMonths(1).toString(), "after" to shown.plusMonths(1).toString())
    for ((lane, which) in months) {
        val scope = OverviewScope(which, language, offered, today)
        vm.warm(OverviewPage, scope, listOf(budget), lane = "$OverviewPage:$lane", tab = lane == "this") { loadOverview(vm, budget, scope) }
    }
}

@Composable
private fun ReportsOverview(budget: JSONObject, month: String, onMonth: (String) -> Unit, vm: BudgetViewModel, bar: @Composable RowScope.() -> Unit,
                            today: LocalDate, onOpen: (String) -> Unit, offered: ReportsOffered, list: LazyListState,
                            title: String = stringResource(R.string.tab_reports)) {
    // The cards last worked out for this month stand in while this snapshot's are, so the page opens on
    // them rather than blank; another month's never do. The months either side are worked out ahead.
    val scope = OverviewScope(month, languageKey(), offered, today)
    val page = rememberPage(vm, OverviewPage, scope, budget) { loadOverview(vm, budget, scope) }
    KeepSettledTab(page.current)
    val failed = page.error
    val model = page.value
    GlassTop(Modifier.fillMaxSize(), top = {
        // Learn's practice budget says so on every page.
        val practicing = remember(budget) { app.urbudget.nativeapp.isPracticeBudget(budget) }
        PhoneTopBar(title, subtitle = if (practicing) stringResource(R.string.guide_practice_budget) else null, actions = { PageHelpButton(PageHelp.REPORTS); if (LocalTabVisible.current) bar() })
        // Only a slow update says so; the cards it's updating are on the page meanwhile.
        PageProgress(page)
    }) {
        CompositionLocalProvider(LocalStale provides page.held) {
            BoxWithConstraints(Modifier.fillMaxSize()) {
                // One card to a row on a phone, two where the pane has the room.
                val across = if (maxWidth >= TwoCards) 2 else 1
                // Nothing here is held back: the month, and a card's way into its report, act on nothing the
                // cards say; a card's own taps on its chart wait for current figures (LocalStale).
                PageContent(page) { PageList(Modifier.fillMaxSize(), list, PaddingValues(start = Gutter, end = Gutter, bottom = DockRoom)) {
                    item(key = "month", contentType = "month") {
                        Row(Modifier.fillMaxWidth()) { Box(Modifier.tourTarget(pageTarget(PageHelp.REPORTS, "range"))) { MonthSelector(month, onMonth) } }
                    }
                    if (failed != null) item(key = "error", contentType = "error") {
                        Column(Modifier.padding(top = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            FormError(failed)
                            PrimaryButton(stringResource(R.string.reports_retry_all), page.retry)
                        }
                    }
                    // The cards' room while a month's are first worked out (never another month's cards meanwhile),
                    // so they come in without the page moving; a spinner in the first only once it's slow.
                    if (failed == null && model == null && !page.current) {
                        val rows = (offered.list.size + across - 1) / across
                        repeat(rows) { row ->
                            item(key = "waiting:$row", contentType = "waiting") {
                                if (row == 0) DelayedSpinner(Modifier.fillMaxWidth().height(OverviewCardRoom)) else Placeholder(OverviewCardRoom)
                            }
                        }
                    }
                    val cards = model?.cards?.filter { offered.has(it.report) }.orEmpty()
                    val firstCard = cards.firstOrNull()?.report
                    cards.chunked(across).forEach { row ->
                        item(key = row.first().report, contentType = "cards") {
                            // The first card is where the tour points to say each opens its report.
                            val pick = if (row.first().report == firstCard) Modifier.tourTarget(pageTarget(PageHelp.REPORTS, "pick")) else Modifier
                            if (across == 1) OverviewCardView(row.first(), pageItem().then(pick), onOpen)
                            // Two side by side are one height, the taller's.
                            else Row(pageItem().fillMaxWidth().height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                                row.forEachIndexed { i, card -> OverviewCardView(card, Modifier.weight(1f).fillMaxHeight().then(if (i == 0) pick else Modifier), onOpen) }
                                if (row.size < across) Spacer(Modifier.weight(1f))
                            }
                        }
                    }
                } }
            }
        }
    }
}

/** From this text size a card's chart goes under its figure, which needs the width by then. */
private const val StackedCardScale = 1.3f

/**
 * A report's card: its name, which opens it, and its question; then one figure with a short note, and
 * a small chart beside them, so several cards fit a phone's screen (under them at large text). A finger
 * on a month of the chart reads that month in the figure's place.
 */
@Composable
private fun OverviewCardView(card: OverviewCard, modifier: Modifier, onOpen: (String) -> Unit) {
    val info = ReportList.firstOrNull { it.id == card.report } ?: return
    val visible = LocalTabVisible.current
    var picked by remember(card, visible) { mutableIntStateOf(-1) }
    if (visible) OnTapAway { picked = -1 }
    val title = stringResource(info.name)
    val beside = LocalDensity.current.fontScale < StackedCardScale
    val bars = card.bars
    CardPart(top = true, bottom = true, modifier) {
        Column(Modifier.padding(start = 16.dp, end = 16.dp, top = 6.dp, bottom = 14.dp)) {
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = stringResource(R.string.common_open_named, title)) { onOpen(card.report) }.heightIn(min = 40.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Icon(info.icon, null, Modifier.size(18.dp), tint = ur.accent)
                Spacer(Modifier.width(8.dp))
                Text(title, Modifier.weight(1f), color = ur.accent, fontSize = 16.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.size(20.dp), tint = ur.muted)
            }
            Text(stringResource(info.question), color = ur.muted, fontSize = 14.sp, lineHeight = 18.sp)
            if (beside) Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                Box(Modifier.weight(1.2f)) { CardHeadline(card, picked) }
                Box(Modifier.weight(1f)) {
                    if (bars != null) MiniBars(bars, selected = picked, narrow = true, onSelect = { picked = it })
                    // What each part comes to is in the figure and its note.
                    if (card.split.isNotEmpty()) Column {
                        SegmentBar(card.split, height = 22.dp)
                        ChartLegend(card.split.map { LegendItem(it.label, it.color) }, Modifier.offset(y = (-4).dp))
                    }
                }
            } else Column(Modifier.padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                CardHeadline(card, picked)
                if (bars != null) MiniBars(bars, selected = picked, onSelect = { picked = it })
                if (card.split.isNotEmpty()) Column {
                    SegmentBar(card.split)
                    ChartLegend(card.split.map { LegendItem("${Money.own(it.label)} ${it.valueText}", it.color) })
                }
            }
        }
    }
}

/** A card's figure and its note, or the month [picked] on its chart in their place: they keep their room, so the card stays the height it is. */
@Composable
private fun CardHeadline(card: OverviewCard, picked: Int) {
    val bars = card.bars?.takeIf { picked in it.titles.indices }
    Box {
        Column(if (bars == null) Modifier else Modifier.alpha(0f).clearAndSetSemantics { }) {
            BigFigure(card.figure, toneColor(card.tone))
            Text(card.note, Modifier.spokenAmounts(card.note), color = ur.text2, fontSize = 14.sp, lineHeight = 18.sp)
        }
        if (bars != null) {
            if (bars.series.size > 1) PickedMonth(bars, picked)
            else Column {
                BigFigure(bars.texts[0][picked], if (bars.series[0].values[picked] < 0) ur.negative else ur.text)
                Text(bars.titles[picked], color = ur.muted, fontSize = 14.sp, lineHeight = 18.sp)
            }
        }
    }
}

/** A month picked on a card's small chart of two series: its name, then each series' figure. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PickedMonth(bars: MiniBarsModel, i: Int) {
    val palette = reportPalette()
    Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
        Text(bars.titles.getOrElse(i) { "" }, color = ur.muted, fontSize = 14.sp, lineHeight = 18.sp)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            bars.series.forEachIndexed { k, s ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    LegendKey(palette.color(s.color))
                    Spacer(Modifier.width(6.dp))
                    val said = bars.texts.getOrNull(k)?.getOrNull(i).orEmpty()
                    Text(said, Modifier.spokenAmounts(said), color = ur.text, fontSize = 16.sp, lineHeight = 21.sp, fontWeight = FontWeight.SemiBold, style = Tabular, maxLines = 1)
                }
            }
        }
    }
}

/** A card's figure; one too long for its room steps down in size rather than being cut short. */
@Composable
private fun BigFigure(text: String, color: Color) {
    BasicText(text, Modifier.spokenAmounts(text), style = Tabular.copy(color = color, fontSize = 26.sp, lineHeight = 32.sp, fontWeight = FontWeight.ExtraBold), maxLines = 1,
        overflow = TextOverflow.Ellipsis, autoSize = TextAutoSize.StepBased(minFontSize = 14.sp, maxFontSize = 26.sp, stepSize = 1.sp))
}

// ---------- A report ----------

/** The report's one filter: a line saying which months and accounts are in force, and the way to change them. */
@Composable
private fun FilterLine(text: String, active: Boolean, onClick: () -> Unit) {
    val shape = RoundedCornerShape(19.dp)
    val ink = if (active) ur.accent else ur.text2
    Row(Modifier.padding(top = 10.dp, bottom = 2.dp).heightIn(min = 38.dp).clip(shape).background(if (active) ur.accentSoft else ur.surface)
        .border(1.dp, if (active) ur.accent.copy(alpha = .35f) else ur.border, shape)
        .clickable(role = Role.Button, onClickLabel = stringResource(R.string.filters_title), onClick = onClick).padding(start = 13.dp, end = 8.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Icon(Icons.Outlined.Tune, null, Modifier.size(16.dp), tint = ink)
        Spacer(Modifier.width(6.dp))
        Text(text, Modifier.weight(1f, fill = false), color = ink, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Icon(Icons.Outlined.KeyboardArrowDown, null, Modifier.padding(start = 2.dp).size(18.dp), tint = ink)
    }
}

/**
 * The period a report covers, over the page: its name, which opens the other periods, and the
 * arrows to the one before and the one after ([steps]: all dates has neither).
 */
@Composable
private fun PeriodBar(label: String, at: String, steps: Boolean, back: (() -> Unit)?, forward: (() -> Unit)?, onChoose: () -> Unit) {
    // A later period comes in from the end and an earlier one from the start, as the arrows point.
    Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f)) {
            Row(Modifier.clip(RoundedCornerShape(12.dp)).clickable(onClickLabel = stringResource(R.string.period_choose), role = Role.Button, onClick = onChoose)
                .padding(start = 4.dp, end = 6.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                // The new period's name is the one drawn from the first frame, sliding in from the side it comes from.
                SlidingLabel(label, at, Modifier.weight(1f, fill = false), smallest = 11.sp)
                Icon(Icons.Outlined.KeyboardArrowDown, null, Modifier.padding(start = 2.dp), tint = ur.text)
            }
        }
        if (steps) {
            IconButton({ back?.invoke() }, enabled = back != null) {
                Icon(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, stringResource(R.string.period_previous), tint = if (back != null) ur.text else ur.muted.copy(alpha = .45f))
            }
            IconButton({ forward?.invoke() }, enabled = forward != null) {
                Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, stringResource(R.string.period_next), tint = if (forward != null) ur.text else ur.muted.copy(alpha = .45f))
            }
        }
    }
}

/**
 * What the filter's line opens: a row for the accounts and (where they apply) the categories, each
 * leading to its own picker, and the export as the last row. The months are on the page itself.
 */
@Composable
private fun FilterSheet(accounts: String, categories: String?, onAccounts: () -> Unit, onCategories: () -> Unit,
                        onExport: (() -> Unit)?, onDismiss: () -> Unit) {
    UrSheet(onDismiss) {
        SheetHeader(stringResource(R.string.filters_title), onDismiss, null, null)
        ListCard(Modifier.padding(start = Gutter, end = Gutter, bottom = 28.dp)) {
            ListRow(stringResource(R.string.tab_accounts), value = accounts, icon = Icons.Outlined.AccountBalanceWallet, onClick = onAccounts, divider = categories != null || onExport != null)
            if (categories != null) ListRow(stringResource(R.string.reports_categories_filter), value = categories, icon = Icons.Outlined.Category, onClick = onCategories, divider = onExport != null)
            if (onExport != null) ListRow(stringResource(R.string.reports_export_csv), icon = Icons.Outlined.FileDownload, onClick = onExport, chevron = false)
        }
    }
}

@Composable
private fun ReportPage(
    info: ViewInfo, place: ReportInfo, budget: JSONObject, vm: BudgetViewModel, bar: @Composable RowScope.() -> Unit, cache: ReportBudgetCache, context: ReportBudget?,
    today: LocalDate, month: String, chosenRange: MonthRange?, setRange: (MonthRange) -> Unit, accounts: Set<String>, setAccounts: (Set<String>) -> Unit,
    categories: Set<String>, setCategories: (Set<String>) -> Unit, choose: (String) -> Unit, openFrom: (ReportOrigin, String) -> Unit,
    restore: ReportOrigin?, restored: () -> Unit, back: (() -> Unit)?, openRegister: ((RegisterTarget) -> Unit)?, openHoldings: ((String) -> Unit)?, setUpHoldings: ((String) -> Unit)?, holdings: Boolean, liquidity: Boolean,
    editTransaction: (JSONObject) -> Unit, editing: Boolean = false, returned: Int = 0,
) {
    val forecast = info.id == "forecast"
    // The Investments report's views read the portfolio in place of the report, and Savings & Deposits its own figures,
    // with the whole budget's cash for its Liquidity;
    // Net worth reads the portfolio beside the report, for its performance, and the Balance sheet the engine's statement.
    val investing = place.id == INVESTMENTS_REPORT
    val saving = info.id == SAVINGS_REPORT
    val cash = info.id == LIQUIDITY_VIEW
    val apart = investing || saving || cash
    val wealth = info.id == "networth"
    val needsPortfolio = investing || (wealth && holdings)
    val sheeted = info.id == "balance"
    val thisMonth = YearMonth.from(today).toString()
    // The months in force: those chosen, else the budget's month for a view with the strip of months over it, and the twelve ending with it for the rest.
    val strips = showsStrip(info.id)
    val range = chosenRange ?: defaultRange(month, YearMonth.from(today), single = strips)
    var attempt by remember { mutableIntStateOf(0) }
    // The figures one of the report's views asks for. Reports that don't split by category ignore the Categories filter.
    fun keyFor(view: String): ReportKey {
        val months = chosenRange ?: defaultRange(month, YearMonth.from(today), single = showsStrip(view))
        return ReportKey(budget, months.from.ifEmpty { context?.earliestMonth ?: thisMonth }, months.to.ifEmpty { thisMonth }, accounts.sorted(),
            if (categoriesApply(view)) categories.sorted() else emptyList(), attempt, today.toString())
    }
    val key = keyFor(info.id)
    val latestKey by rememberUpdatedState(key)
    var data by remember { mutableStateOf<ScopedResult<ReportData>?>(null) }
    var error by remember { mutableStateOf<ScopedResult<String>?>(null) }
    val figures = remember(budget) { FigureCache() }
    LaunchedEffect(key, forecast, apart) {
        if (forecast || apart) return@LaunchedEffect
        figures[key]?.let { data = ScopedResult(key, it); return@LaunchedEffect }
        // A report belongs to its exact snapshot and filters; new labels must never describe old figures.
        vm.await("reports", key.filter()).fold(
            { json -> data = ScopedResult(key, withContext(Dispatchers.Default) { parseReport(json) }.also { figures[key] = it }) },
            { error = ScopedResult(key, it.message ?: Words[R.string.reports_failed_one]) })
    }
    // Figures already in hand are shown at once.
    val current = data?.takeIf { it.scope == key } ?: figures[key]?.let { ScopedResult(key, it) }
    // Once these are in, the periods either side are fetched ahead, so the arrows step without waiting.
    LaunchedEffect(key, current != null, forecast, apart) {
        if (forecast || apart || current == null) return@LaunchedEffect
        val shown = MonthRange(range.preset, key.from, key.to)
        val earliest = context?.earliestMonth ?: thisMonth
        for (delta in listOf(-1, 1)) {
            val next = stepPeriod(shown, delta, thisMonth, earliest)?.let { key.copy(from = it.from, to = it.to) } ?: continue
            if (figures[next] == null) vm.await("reports", next.filter()).onSuccess { json -> figures[next] = withContext(Dispatchers.Default) { parseReport(json) } }
        }
    }
    // The report's other views, where they ask for other figures (Spending's Over time shows twelve months where its other
    // views show one; the forecast itself reads none, and Cash age beside it does): fetched too, once this view's are in, so the switch
    // between views has the next one's in hand and the page shows it in the frame the switch moves in.
    val otherKeys = if (apart) emptyList() else reportOfView(info.id)?.views.orEmpty().filter { it != info.id && it != "forecast" }.map(::keyFor).filter { forecast || it != key }.distinct()
    LaunchedEffect(otherKeys, forecast || current != null) {
        if (!forecast && current == null) return@LaunchedEffect
        for (next in otherKeys) {
            if (figures[next] == null) vm.await("reports", next.filter()).onSuccess { json -> figures[next] = withContext(Dispatchers.Default) { parseReport(json) } }
        }
    }
    // The strip's twelve months, under the report's own filters: the report's own figures when they are those months.
    // It is an extra: where they can't be had, the report shows without it.
    val stripKey = remember(key, thisMonth) { stripWindow(key.from, key.to, thisMonth).let { (from, to) -> key.copy(from = from, to = to) } }
    var strip by remember { mutableStateOf<ScopedResult<List<ReportMonth>>?>(null) }
    LaunchedEffect(stripKey, strips, stripKey == key) {
        if (!strips || stripKey == key) return@LaunchedEffect
        vm.await("reports", stripKey.filter()).onSuccess { json -> strip = ScopedResult(stripKey, withContext(Dispatchers.Default) { parseReport(json).months }) }
    }
    var portfolio by remember { mutableStateOf<ScopedResult<Portfolio>?>(null) }
    val portfolioKey = Triple(key, wealth, today)
    var portfolioFailure by remember(portfolioKey) { mutableStateOf<String?>(null) }
    LaunchedEffect(portfolioKey, needsPortfolio) {
        if (!needsPortfolio) return@LaunchedEffect
        val filter = key.filter().put("today", today.toString())
        if (wealth) {
            val ids = withContext(Dispatchers.Default) {
                cache.get(key.budget, today).accounts.filter { it.inNetWorth && (key.accounts.isEmpty() || it.id in key.accounts) }.map { it.id }
            }
            // An empty list means all accounts to the engine.
            if (ids.isEmpty()) {
                portfolio = ScopedResult(portfolioKey, parsePortfolio(JSONObject()))
                return@LaunchedEffect
            }
            filter.put("accountIds", JSONArray(ids))
        }
        vm.await("investmentsReport", filter).fold(
            { json -> portfolio = ScopedResult(portfolioKey, withContext(Dispatchers.Default) { parsePortfolio(json) }) },
            {
                val message = it.message ?: Words[R.string.reports_failed_one]
                if (wealth) {
                    portfolioFailure = message
                    portfolio = ScopedResult(portfolioKey, parsePortfolio(JSONObject()))
                } else error = ScopedResult(key, message)
            })
    }
    val held = portfolio?.takeIf { it.scope == portfolioKey && needsPortfolio }
    var sheetData by remember { mutableStateOf<ScopedResult<BalanceSheetData>?>(null) }
    LaunchedEffect(key, sheeted) {
        if (!sheeted) return@LaunchedEffect
        vm.await("balanceSheet", key.filter()).fold(
            { json -> sheetData = ScopedResult(key, withContext(Dispatchers.Default) { parseBalanceSheet(json) }) },
            { error = ScopedResult(key, it.message ?: Words[R.string.reports_failed_one]) })
    }
    val statement = sheetData?.takeIf { it.scope == key && sheeted }
    val savingsKey = key to languageKey()
    var savingsData by remember { mutableStateOf<ScopedResult<JSONObject>?>(null) }
    LaunchedEffect(savingsKey, saving) {
        if (!saving) return@LaunchedEffect
        vm.await("savingsReport", key.filter()).fold(
            { json -> savingsData = ScopedResult(savingsKey, json) },
            { error = ScopedResult(key, it.message ?: Words[R.string.reports_failed_one]) })
    }
    val saved = savingsData?.takeIf { it.scope == savingsKey && saving }
    // Of the whole budget from today, whatever months and accounts the report is of: the reading the budget page keeps too.
    // Asked for on the report's other view as well, so the switch to this one finds it in hand.
    val cashPage = if (liquidity && (cash || saving)) rememberLiquidity(vm, budget) else null
    val spendable = cashPage?.takeIf { cash && it.current }?.value

    // A report's own choices start afresh when another report opens, as the desktop's do; coming back
    // to the report a "Use report settings" left, they're as they were there.
    val returning = restore?.takeIf { it.view == info.id }
    var group by rememberSaveable(info.id) { mutableStateOf<String?>(null) }
    var category by rememberSaveable(info.id) { mutableStateOf<String?>(null) }
    var byGroup by rememberSaveable(info.id) { mutableStateOf(true) }
    var chartAccounts by remember(info.id) { mutableStateOf<Map<String, Int>?>(null) }
    var expanded by rememberSaveable(info.id, stateSaver = IdSetSaver) { mutableStateOf(returning?.expanded ?: emptySet()) }
    var payeeQuery by rememberSaveable(info.id) { mutableStateOf("") }
    var allocationBy by rememberSaveable(info.id) { mutableStateOf("kind") }
    var ahead by rememberSaveable(info.id) { mutableIntStateOf(6) }
    // What's pinned or open, kept by what it's about (the view, its months and accounts, its grouping) and not by the figures:
    // new figures for the same ones (a sync, an edit, a retry) keep it, letting go only of what they no longer have.
    val pick = rememberSaveable(info.id, key.from, key.to, key.accounts, key.categories, allocationBy, ahead, saver = ChartPick.Saver) {
        returning?.let { ChartPick.from(it.pick) } ?: ChartPick()
    }
    // Where the list goes back to once the report is on the page: where the report a "Use report settings" came from was,
    // or, coming back from another tab (the register a figure opened), where it was left. Until the figures are in again
    // the list is too short to hold its place, so it's put back then.
    val listState = rememberLazyListState()
    var scrollBack by remember { mutableStateOf(listState.firstVisibleItemIndex.takeIf { it > 0 }?.let { it to listState.firstVisibleItemScrollOffset }) }
    SideEffect { if (returning != null) { scrollBack = returning.item to returning.offset; restored() } }
    // Back leaves a category, then a group, drilled into before it leaves the report.
    BackHandler(info.id == "categories" && (group != null || category != null)) {
        if (category != null) category = null else group = null
        pick.key = null; pick.month = null
    }
    // The week starts where the phone's region starts it, whatever language the app is in.
    val weekStart = remember { localeWeekStart(android.content.res.Resources.getSystem().configuration.locales[0]) }
    val scope = ReportScope(key.from, key.to, accounts, info.categories && categories.isNotEmpty(), today, weekStart)
    val prefs = LocalPreferences.current
    val options = ReportOptions(group, byGroup, chartAccounts, allocationBy, flat = prefs.reportsByCategory, category = category)
    // With the amounts setting (AmountPrivacy): a report's words built while figures showed are never kept once they're hidden, or the other way round.
    val language = AmountPrivacy.scope(languageKey())
    val viewKey = ViewKey(key, info.id, options, scope, language)
    var view by remember { mutableStateOf<ScopedResult<ReportView?>?>(null) }
    // Another view of the report, chosen on its switch, with its figures in hand: built here, as the page is composed, so
    // the frame the switch moves in already shows it. Left to the effect below, the page stood for a frame or more with a
    // placeholder where the report goes: shorter than the report, so a list scrolled a little fell back to its top, and
    // the page was drawn twice. The same view's next period or choice is still built on a worker, its last report staying.
    val switched = remember(viewKey, current != null, held != null, statement != null, saved != null, spendable != null) {
        val last = view
        val owned = held?.value
        val another = last != null && last.scope != viewKey && (last.scope as? ViewKey)?.id != info.id
        when {
            !another || forecast || (needsPortfolio && owned == null) || (sheeted && statement == null) -> null
            saving -> saved?.let { ScopedResult<ReportView?>(viewKey, savingsView(it.value, cache.get(key.budget, today))) }
            cash -> spendable?.let { ScopedResult<ReportView?>(viewKey, it) }
            investing -> ScopedResult<ReportView?>(viewKey, owned?.let { investmentsView(info.id, it, cache.get(key.budget, today), scope, options) })
            else -> current?.let { ScopedResult<ReportView?>(viewKey, reportView(info.id, it.value, cache.get(key.budget, today), scope, options, owned, statement?.value)) }
        }
    }
    LaunchedEffect(viewKey, current != null, held != null, statement != null, saved != null, spendable != null) {
        switched?.let { view = it; return@LaunchedEffect }
        val owned = held?.value
        if ((needsPortfolio && owned == null) || (sheeted && statement == null) || (saving && saved == null) || (cash && spendable == null)) return@LaunchedEffect
        if (saving) view = ScopedResult(viewKey, withContext(Dispatchers.Default) { saved?.let { savingsView(it.value, cache.get(key.budget, today)) } })
        else if (cash) view = ScopedResult(viewKey, spendable)
        else if (investing) view = ScopedResult(viewKey, withContext(Dispatchers.Default) { owned?.let { investmentsView(info.id, it, cache.get(key.budget, today), scope, options) } })
        else {
            val figures = current ?: return@LaunchedEffect
            val lines = statement?.value
            view = ScopedResult(viewKey, withContext(Dispatchers.Default) { reportView(info.id, figures.value, cache.get(key.budget, today), scope, options, owned, lines) })
        }
    }
    // The report asked for where it's in hand (the page's own, or the one just built for a switch); else what the page last showed.
    val latest = view?.takeIf { it.scope == viewKey } ?: switched ?: view
    // The last report of this kind stays on screen, dimmed, while the next range or snapshot loads.
    // While amounts are hidden, a report built while they showed is never on screen, even for the frame its next one takes.
    val shown = latest?.takeIf { it.value?.id == info.id && (!AmountPrivacy.hidden || (it.scope as? ViewKey)?.language == language) }
    val shownKey = shown?.scope as? ViewKey
    val stale = shownKey != null && shownKey.data != key
    val failed = if (cash) cashPage?.error else error?.forScope(key)
    val ready = shownKey?.data == key
    // The last figures dim only once the new ones are slow to come, and fade rather than flash.
    val dim = animateFloatAsState(if (heldFor(stale)) .55f else 1f, tween(200), label = "dim")

    // New figures keep what's pinned while they still have it (a month, a part, a holding).
    LaunchedEffect(shown?.value, stale) { if (!stale) shown?.value?.let { pick.keepTo(it) } }

    // Forecast
    val forecastKey = ForecastKey(budget, today, ahead, accounts.sorted(), attempt)
    var forecastData by remember { mutableStateOf<ScopedResult<ForecastData>?>(null) }
    var forecastError by remember { mutableStateOf<ScopedResult<String>?>(null) }
    // Asked for on the Forecast report's other view too (Cash age), so the switch to the forecast finds it in hand.
    val forecastReport = place.id == "forecast"
    LaunchedEffect(forecastKey, forecastReport) {
        if (!forecastReport) return@LaunchedEffect
        val params = JSONObject().put("today", today.toString()).put("through", today.plusMonths(forecastKey.months.toLong()).toString())
            .put("accountIds", JSONArray(forecastKey.accounts))
        vm.await("forecast", params).fold(
            { json -> forecastData = ScopedResult(forecastKey, withContext(Dispatchers.Default) { parseForecast(json) }) },
            { forecastError = ScopedResult(forecastKey, it.message ?: Words[R.string.reports_forecast_failed]) })
    }
    val forecastCurrent = forecastData?.takeIf { it.scope == forecastKey }
    val forecastViewKey = ForecastViewKey(forecastKey, language)
    var forecastBuilt by remember { mutableStateOf<ScopedResult<ForecastView>?>(null) }
    LaunchedEffect(forecastViewKey, forecastCurrent != null) {
        val figures = forecastCurrent ?: return@LaunchedEffect
        forecastBuilt = ScopedResult(forecastViewKey, withContext(Dispatchers.Default) {
            forecastView(figures.value, cache.get(forecastKey.budget, today), forecastKey.months, today)
        })
    }
    // While amounts are hidden, a forecast built while they showed is never on screen, even for the frame its next one takes.
    val forecastShown = forecastBuilt?.takeIf { !AmountPrivacy.hidden || (it.scope as? ForecastViewKey)?.language == language }
    val forecastShownKey = forecastShown?.scope as? ForecastViewKey
    val forecastStale = forecastShownKey != null && forecastShownKey.data != forecastKey
    val forecastFailed = forecastError?.forScope(forecastKey)
    val forecastLoading = forecast && forecastFailed == null && forecastShownKey?.data != forecastKey
    val forecastDim = animateFloatAsState(if (heldFor(forecastStale)) .55f else 1f, tween(200), label = "forecast dim")
    LaunchedEffect(forecastShown?.value, forecastStale) { if (forecast && !forecastStale) forecastShown?.value?.let { pick.keepTo(it) } }

    // The transactions behind a figure, for this report's months, accounts and categories, worked out again from
    // each budget snapshot. Opening the register keeps it: Back from there ([returned] counts those) opens it
    // again, as it was; coming to Reports any other way doesn't. It's put away while the editor is open.
    var drillScope by rememberSaveable(stateSaver = DrillSaver) { mutableStateOf<DrillScope?>(null) }
    var drillLeftAt by rememberSaveable { mutableIntStateOf(-1) }
    LaunchedEffect(Unit) {
        if (drillLeftAt >= 0 && returned <= drillLeftAt) drillScope = null
        drillLeftAt = -1
    }
    val drill = drillScope?.takeIf { it.fits(key) }?.let { DrillRequest(key.within(it.target), it.target) }
    // A report's views share the list's place, so switching between them keeps it. Another report opened in this
    // one's place (beside the list of reports, or by "Use report settings") starts at its top; Back to the report a
    // "Use report settings" came from goes back to where that one was.
    var placed by remember { mutableStateOf(place.id) }
    val onPage = if (forecast) forecastShown?.value != null else shown?.value?.id == info.id
    LaunchedEffect(place.id, scrollBack, onPage) {
        val back = scrollBack
        if (back != null) {
            if (!onPage) return@LaunchedEffect
            listState.scrollToItem(back.first, back.second)
            scrollBack = null
            placed = place.id
        } else if (placed != place.id) {
            placed = place.id
            listState.scrollToItem(0)
        }
    }
    val coroutines = rememberCoroutineScope()
    val payeeView = shown?.value as? PayeeView
    // The payees a search finds, found on a worker. With nothing typed the list is the report's own rows, there in the
    // frame the report is; and a search's answer shows only over the rows it searched. The last answer, whatever it was
    // for, used to stand in while the next was found: coming to this view from another, that was an empty list ("No
    // payees match") for a frame or two before the rows came.
    val payeeSearch = payeeQuery.trim().lowercase()
    val foundPayees = rememberPrepared(payeeView, payeeSearch) {
        if (payeeView == null || payeeSearch.isEmpty()) null else payeeView to payeeView.rows.filter { it.name.lowercase().contains(payeeSearch) }
    }
    val filteredPayees = if (payeeSearch.isEmpty()) null else foundPayees?.takeIf { it.first === payeeView }?.second
    val currency = budget.text("currency")
    val uncategorized = if (info.categories) current?.value?.categories?.get(UNCATEGORIZED_BUCKET) ?: 0L else 0L
    val notice = remember(uncategorized, currency, language, AmountPrivacy.hidden) {
        if (uncategorized != 0L) Words[R.string.reports_uncategorized_notice, money(uncategorized, currency)] else null
    }
    // Money moved into or out of investments is neither spending nor income: Spending and Income say how much they leave out.
    val invested = current?.value?.invested ?: 0L
    val investedText = remember(info.id, invested, currency, language, AmountPrivacy.hidden) { investedNote(info.id, invested, currency) }

    // Filters
    var filterOpen by remember { mutableStateOf(false) }
    var periodOpen by remember { mutableStateOf(false) }
    var monthOpen by remember { mutableStateOf(false) }
    var rangeOpen by remember { mutableStateOf(false) }
    var accountsOpen by remember { mutableStateOf(false) }
    var categoriesOpen by remember { mutableStateOf(false) }
    var everydayOpen by remember { mutableStateOf(false) }
    var incomeOpen by remember { mutableStateOf(false) }
    // What the Forecast assumes is kept with the budget (the engine's setForecast), so every device shows the same.
    fun setForecast(vararg values: Pair<String, Any?>) {
        val action = JSONObject().put("type", "setForecast")
        values.forEach { (key, value) -> action.put(key, value ?: JSONObject.NULL) }
        vm.runCommand("workflow", JSONObject().put("action", action))
    }
    val accountView = rememberAccountView(vm, budget)
    val accountGroups = remember(budget, context, accountView, forecast, investing, saving) {
        if (saving) savingsFilterGroups(budget) else context?.takeIf { accountView != null }?.let { ctx -> accountFilterGroups(ctx, { id -> accountView?.get(id)?.let { if (forecast && it.type == "termDeposit") "tracking" else it.reportGroup } }, forecast, investing) }.orEmpty()
    }
    val categoryGroups = remember(context) { context?.let { categoryFilterGroups(it) }.orEmpty() }
    val accountLabel = filterSummary(accountGroups, accounts, stringResource(if (forecast) R.string.reports_all_budget_accounts else R.string.reports_all_accounts)) {
        Words.count(R.plurals.filter_accounts, it.toLong())
    }
    val categoryLabel = filterSummary(categoryGroups, categories, stringResource(R.string.category_all)) { Words.count(R.plurals.filter_categories, it.toLong()) }
    // The filter's line: the accounts, and the categories only when they're narrowed. The months are on the page itself.
    val ranged = rangeApplies(info.id)
    val filterText = filterLine(null, accountLabel, categoryLabel.takeIf { info.categories && categories.isNotEmpty() })
    // The period as the page names and steps it, both its ends known.
    val shownRange = MonthRange(range.preset, key.from, key.to)
    val earliest = context?.earliestMonth ?: thisMonth
    val stripCurrent = if (stripKey == key) current?.value?.months else strip?.forScope(stripKey)
    // While new months load, the last stay, dimmed.
    val stripMonths = stripCurrent ?: strip?.value
    // While a group or category is open on the Category view, the strip is of its own spending.
    val stripGroup = group.takeIf { info.id == "categories" }
    val stripCategory = category.takeIf { info.id == "categories" }
    val stripDim = animateFloatAsState(if (heldFor(stripCurrent == null)) .55f else 1f, tween(200), label = "strip dim")
    val stripShown = remember(stripMonths, context, key.from, key.to, language, stripGroup, stripCategory, AmountPrivacy.hidden) {
        if (stripMonths != null && context != null) stripModel(stripMonths, context, key.from, key.to, thisMonth, stripGroup, stripCategory) else null
    }

    // Export: the engine writes the CSV for these exact filters, then the system asks where to save it.
    var csv by remember { mutableStateOf("") }
    var exportError by remember { mutableStateOf<String?>(null) }
    val androidContext = LocalContext.current
    // Asks before the file leaves while amounts are hidden (AmountPrivacy).
    val realValues = rememberRealValues()
    realValues.Host()
    val exporter = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv")) { uri ->
        val content = csv
        if (uri != null) coroutines.launch {
            runCatching {
                withContext(Dispatchers.IO) {
                    replacing { mode -> androidContext.contentResolver.openOutputStream(uri, mode) }?.bufferedWriter()?.use { it.write(content) } ?: error(androidContext.getString(R.string.export_destination_failed))
                }
            }.onFailure { exportError = it.message }
        }
    }
    fun exportCsv(ids: List<String>? = null, rangeKey: ReportKey = key) {
        if (ids != null && ids.isEmpty()) return
        // An open category's own: its subcategories by month.
        category?.takeIf { ids == null && info.id == "categories" }?.let { parent ->
            exportError = null
            coroutines.launch {
                vm.await("subcategoryCsv", subcategoryRequest(key.from, key.to, key.accounts, key.categories, parent)).fold(
                    { json -> csv = json.text("items"); realValues.ask(RealValues.Export) { exporter.launch("urbudget-subcategories-${key.from}-${key.to}.csv") } },
                    { exportError = it.message })
            }
            return
        }
        val exportKey = key
        val investments = investing || ids != null
        val savings = saving && !investments
        val parameters = if (ids == null) exportKey.filter() else rangeKey.copy(accounts = ids, categories = emptyList()).filter()
        if (investments) parameters.put("today", today.toString())
        val (method, name) = if (savings) "savingsCsv" to "savings" else if (investments) "investmentsCsv" to "investments" else "reportCsv" to "report"
        exportError = null
        coroutines.launch {
            vm.await(method, parameters).fold(
                { json -> if (exportKey == latestKey) { csv = json.text("items"); realValues.ask(RealValues.Export) { exporter.launch("urbudget-$name-${rangeKey.from}-${rangeKey.to}.csv") } } },
                { if (exportKey == latestKey) exportError = it.message })
        }
    }

    // The ways out of a report are the app's of the moment, without making the report's actions anew each time.
    val openHoldingsNow by rememberUpdatedState(openHoldings)
    val setUpHoldingsNow by rememberUpdatedState(setUpHoldings)
    val openRegisterNow by rememberUpdatedState(openRegister)
    val actions = remember(key, info.id, pick, openHoldings != null, setUpHoldings != null, openRegister != null) {
        ReportActions(
            drill = { target -> drillScope = DrillScope.of(key, target) },
            // A slice picked under one grouping is no part of another's: a new grouping starts with none.
            setGroup = { group = it; pick.key = null },
            setCategory = { category = it; pick.key = null; pick.month = null },
            setFlat = { prefs.setReportsByCategory(it); pick.key = null },
            setByGroup = { byGroup = it; pick.key = null },
            toggleChart = { id ->
                val figures = data?.takeIf { it.scope == key }?.value
                val currentView = view?.value as? BalancesView
                if (figures != null && currentView != null) {
                    chartAccounts = toggleChartAccount(currentView.chosen, balanceAccounts(figures, cache.get(key.budget, today)), id)
                }
            },
            toggleExpand = { g -> expanded = if (g in expanded) expanded - g else expanded + g },
            showAllPayees = {},
            setBy = { allocationBy = it },
            openHoldings = if (openHoldings != null) ({ account -> openHoldingsNow?.invoke(account) }) else null,
            setUpHoldings = if (setUpHoldings != null) ({ account -> setUpHoldingsNow?.invoke(account) }) else null,
            openRegister = if (openRegister != null) ({ account -> openRegisterNow?.invoke(RegisterTarget(account = account)) }) else null,
        )
    }
    OnTapAway { if (info.id != "allocation") pick.key = null }
    val views = reportOfView(info.id)?.views.orEmpty().filter { it != LIQUIDITY_VIEW || liquidity }
    // Another view's report is what the page last showed: this one's is still to come.
    val switching = view != null && shown == null
    val stripOn = ranged && strips
    val chromeItems = (if (views.size > 1) 3 else 2) + (if (ranged) 1 else 0) + (if (stripOn) 1 else 0) + (if (investedText != null) 1 else 0) + (if (notice != null) 1 else 0) + (if (failed != null && !forecast) 1 else 0) + (if (exportError != null) 1 else 0)
    val jumpToPayees: () -> Unit = { payeeView?.let { v -> coroutines.launch { listState.animateScrollToItem(chromeItems + payeeListOffset(v)) } } }
    val bodyActions = remember(actions, payeeView, chromeItems) {
        ReportActions(actions.drill, actions.setGroup, actions.setByGroup, actions.toggleChart, actions.toggleExpand, jumpToPayees, actions.setBy, actions.openHoldings, actions.setUpHoldings,
            actions.setFlat, actions.openRegister, actions.setCategory)
    }

    // The details opened over the report stay open while new figures come, on the last ones, dimmed and waiting.
    if (failed == null) CompositionLocalProvider(LocalStale provides stale, LocalDim provides dim) {
        // "Use report settings" opens the Performance report; Back from there comes back here, as it was.
        val useSettings = { openFrom(ReportOrigin(info.id, pick.snapshot(), expanded, listState.firstVisibleItemIndex, listState.firstVisibleItemScrollOffset), "performance") }
        ReportInspection(shown?.value, pick, bodyActions, expanded, actions.toggleExpand, useSettings, { exportCsv(it) }, exportError)
        val pinned = pick.month
        if (info.id == "networth" && pick.statement && pinned != null) {
            val one = key.copy(from = pinned, to = pinned, categories = emptyList())
            // Kept by the month and accounts, not the snapshot: new figures for the same month keep what's open in it.
            val statementOf = Triple(pinned, key.accounts, info.id)
            val child = rememberSaveable(statementOf, saver = ChartPick.Saver) { ChartPick() }
            // Its words are built with the amounts setting (AmountPrivacy): read again when it changes.
            val statementHidden = AmountPrivacy.hidden
            var sheet by remember(statementOf, statementHidden) { mutableStateOf<BalanceSheetView?>(null) }
            var sheetOf by remember(statementOf) { mutableStateOf(one) }
            var message by remember(one) { mutableStateOf<String?>(null) }
            var retry by remember(one) { mutableIntStateOf(0) }
            LaunchedEffect(one, retry, statementHidden) {
                message = null
                val raw = vm.await("reports", one.filter())
                val figures = raw.getOrNull()
                if (figures == null) {
                    message = raw.exceptionOrNull()?.message ?: Words[R.string.reports_failed_one]
                    return@LaunchedEffect
                }
                val lines = vm.await("balanceSheet", one.filter())
                message = lines.exceptionOrNull()?.message
                sheet = withContext(Dispatchers.Default) {
                    val report = parseReport(figures)
                    val read = lines.getOrNull()?.let(::parseBalanceSheet)
                    if (report.months.isEmpty() || read == null) null else balanceSheetView(read, cache.get(key.budget, today), today)
                }
                sheetOf = one
                if (sheet == null) message = message ?: Words[R.string.reports_failed_one]
            }
            // The month's last statement stays, dimmed, while the next snapshot's is read.
            val sheetStale = stale || (sheet != null && sheetOf != one)
            val sheetDim = animateFloatAsState(if (heldFor(sheetStale)) .55f else 1f, tween(200), label = "statement dim")
            LaunchedEffect(sheet, sheetStale) { if (!sheetStale) sheet?.let { child.keepTo(it) } }
            var childExpanded by rememberSaveable(statementOf, stateSaver = IdSetSaver) { mutableStateOf(emptySet<String>()) }
            val toggleChild: (String) -> Unit = { id -> childExpanded = if (id in childExpanded) childExpanded - id else childExpanded + id }
            CompositionLocalProvider(LocalStale provides sheetStale, LocalDim provides sheetDim) {
                DetailScreen(stringResource(R.string.reports_balance_sheet), reportMonthName(pinned), { pick.statement = false }) {
                    if (message != null || sheet == null) item(key = "statement:status") {
                        Column(Modifier.padding(top = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            message?.let { FormError(it); SecondaryButton(stringResource(R.string.reports_retry), { retry++ }) }
                            if (sheet == null && message == null) DelayedSpinner(Modifier.fillMaxWidth().height(120.dp))
                        }
                    }
                    sheet?.let { balanceSheetBody(it, Folds(childExpanded, toggleChild), child) }
                }
                // A performance opened from the month's statement folds and opens in the statement's own set.
                ReportInspection(sheet, child, bodyActions, childExpanded, toggleChild, useSettings, { ids -> exportCsv(ids, one) }, exportError)
            }
        }
    }
    GlassTop(Modifier.fillMaxSize(), top = {
        PhoneTopBar(stringResource(place.name), onBack = back, actions = bar)
        PageProgress(heldFor(if (forecast) forecastLoading else failed == null && !ready))
    }) {
        CompositionLocalProvider(LocalStale provides (if (forecast) forecastStale else stale), LocalDim provides (if (forecast) forecastDim else dim)) {
            PageList(Modifier.fillMaxSize(), state = listState, contentPadding = PaddingValues(start = Gutter, end = Gutter, bottom = DockRoom)) {
                item(key = "question", contentType = "chrome") {
                    Text(stringResource(place.question), Modifier.padding(top = 2.dp, bottom = 10.dp), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
                }
                // The report's views, on one switch; a report with one view has none.
                if (views.size > 1) item(key = "views", contentType = "chrome") {
                    Segmented(views.map { id -> id to stringResource(ViewLabels[id] ?: place.name) }, info.id, choose)
                }
                // The period, with the arrows to the one before and after; over the views that say where a period's spending went, the strip of months.
                if (ranged) item(key = "period", contentType = "chrome") {
                    PeriodBar(periodLabel(shownRange), shownRange.from, steps = periodKind(shownRange) != PeriodKind.All,
                        back = stepPeriod(shownRange, -1, thisMonth, earliest)?.let { { setRange(it) } },
                        forward = stepPeriod(shownRange, 1, thisMonth, earliest)?.let { { setRange(it) } }) { periodOpen = true }
                }
                if (stripOn) item(key = "strip", contentType = "chrome") {
                    if (stripShown != null) MonthStrip(stripShown, Modifier.padding(top = 2.dp).graphicsLayer { alpha = stripDim.value },
                        onPick = { setRange(period(PeriodKind.Month, it, thisMonth)) })
                    else Spacer(Modifier.height(72.dp))
                }
                // Liquidity is of the whole budget: there's nothing to narrow, so its line says what it is.
                item(key = "filter", contentType = "chrome") {
                    if (cash) HelpText(stringResource(R.string.deposit_what_your_whole_budget_can_spend_today), Modifier.padding(top = 10.dp, start = 4.dp, end = 4.dp))
                    else Row(Modifier.fillMaxWidth()) {
                        FilterLine(filterText, accounts.isNotEmpty() || (info.categories && categories.isNotEmpty())) { filterOpen = true }
                    }
                }
                investedText?.let { text ->
                    item(key = "invested", contentType = "chrome") { HelpText(text, Modifier.padding(top = 8.dp, start = 4.dp, end = 4.dp)) }
                }
                notice?.let { text ->
                    item(key = "notice", contentType = "notice") {
                        val needsCategory = stringResource(R.string.category_needed)
                        Notice(text, Modifier.padding(top = 10.dp), action = stringResource(R.string.common_review),
                            onAction = { drillScope = DrillScope.of(key, DrillTarget(needsCategory, "category", UNCATEGORIZED_BUCKET)) })
                    }
                }
                portfolioFailure?.let { message -> item(key = "portfolio-error") {
                    FormError(message)
                    SecondaryButton(stringResource(R.string.reports_retry), { attempt++ })
                } }
                if (failed != null && !forecast) item(key = "error", contentType = "error") {
                    Column(Modifier.padding(top = 10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        FormError(failed)
                        SecondaryButton(stringResource(R.string.reports_retry), { if (cash) cashPage?.retry?.invoke() else attempt++ })
                    }
                }
                exportError?.let { message -> item(key = "exportError", contentType = "error") { Box(Modifier.padding(top = 10.dp)) { FormError(message) } } }
                if (forecast) forecastBody(forecastShown?.value, ahead, { ahead = it }, forecastFailed, { attempt++ }, { everydayOpen = true }, { setForecast("everyday" to null) }, { incomeOpen = true },
                    "fold:forecast" in expanded, pick) { actions.toggleExpand("fold:forecast") }
                else if (failed == null) {
                    val body = shown?.value
                    if (body != null) reportBody(body, bodyActions, expanded, payeeQuery, { payeeQuery = it }, filteredPayees ?: payeeView?.rows.orEmpty(), pick)
                    else if (latest?.scope == viewKey) item(key = "empty", contentType = "empty") { EmptyState(stringResource(R.string.reports_empty_title), stringResource(R.string.reports_empty_detail)) }
                    // Where another view was on the page a moment ago, the room kept is the page's height: a list scrolled
                    // a little stays where it is while this view's figures are fetched, rather than falling back to its top.
                    else item(key = "loading", contentType = "loading") {
                        Box(if (switching) Modifier.fillParentMaxHeight() else Modifier, contentAlignment = Alignment.TopCenter) { DelayedSpinner(Modifier.fillMaxWidth().height(320.dp)) }
                    }
                }
            }
        }
    }

    // The forecast has no file to export: it looks ahead from what's scheduled.
    if (filterOpen) FilterSheet(accountLabel, categoryLabel.takeIf { info.categories },
        onAccounts = { filterOpen = false; accountsOpen = true }, onCategories = { filterOpen = false; categoriesOpen = true },
        onExport = if (forecast) null else ({ filterOpen = false; exportCsv() })) { filterOpen = false }
    if (periodOpen) PeriodSheet(shownRange, earliest, onPick = { setRange(it); periodOpen = false }, onMonth = { periodOpen = false; monthOpen = true },
        onCustom = { periodOpen = false; rangeOpen = true }) { periodOpen = false }
    // The month chosen: the quarter or year it is in, or the run of months ending with it, keeping the period's length.
    if (monthOpen) MonthPickerSheet(periodAnchor(shownRange, thisMonth), { picked ->
        setRange(periodAt(shownRange, picked, thisMonth))
        monthOpen = false
    }) { monthOpen = false }
    if (rangeOpen) RangeSheet(shownRange, earliest, { setRange(it); rangeOpen = false }) { rangeOpen = false }
    if (accountsOpen) MultiFilterSheet(stringResource(R.string.tab_accounts), accountGroups, accounts, setAccounts) { accountsOpen = false }
    if (categoriesOpen) MultiFilterSheet(stringResource(R.string.reports_categories_filter), categoryGroups, categories, setCategories) { categoriesOpen = false }
    if (everydayOpen) forecastShown?.value?.let { v ->
        EverydaySheet(v.everyday, currency, { setForecast("everyday" to it) }) { everydayOpen = false }
    }
    if (incomeOpen) forecastShown?.value?.let { v ->
        IncomeSheet(v.expected, v.payday ?: 0, currency, { setForecast(*it.toTypedArray()) }) { incomeOpen = false }
    }
    if (!editing) drill?.let { request ->
        val shown = drillScope!!
        // A child deleted or moved since it was chosen falls back to the whole category.
        val choice = if (request.target.dimension == "category") SubcategoryChoice.current(budget, request.target.key, shown.choice) else SubcategoryChoice.ALL
        DrillSheet(request, choice, { drillScope = shown.copy(choice = it) }, vm, cache, today, close = { drillScope = null },
            register = openRegister?.let { go -> registerTarget(request, choice)?.let { target -> { drillLeftAt = returned; go(target) } } }) { record ->
            editTransaction(record)
        }
    }
}

/** The everyday spending a forecast assumes, typed in; left empty, the suggestion. */
@Composable
private fun EverydaySheet(current: Long, currency: String, onSave: (Long?) -> Unit, onDismiss: () -> Unit) {
    var text by remember { mutableStateOf(amountText(current)) }
    var error by remember { mutableStateOf<String?>(null) }
    FormDialog(stringResource(R.string.reports_everyday), rememberLeave(changed(text), onDismiss), confirm = stringResource(R.string.common_save), onConfirm = {
        if (text.isBlank()) { onSave(null); onDismiss() }
        else runCatching { amountValue(text) }.onSuccess { if (abs(it) != current) onSave(abs(it)); onDismiss() }.onFailure { error = it.message }
    }) {
        HelpText(stringResource(R.string.reports_everyday_help))
        PrivateAmountField(text, { text = it }, stringResource(R.string.reports_everyday_field, currency))
        FormError(error)
    }
}

/**
 * The income a forecast assumes each month, kept as the budget's expected income (left empty, it
 * goes by what came in lately), and the day it comes, or spread over the month (0). [expected] is
 * the budget's expected income, null while it goes by what came in; [payday] is the one shown,
 * typed or learned. Only what was changed is saved, so a learned payday stays learned.
 */
@Composable
private fun IncomeSheet(expected: Long?, payday: Int, currency: String, onSave: (List<Pair<String, Any?>>) -> Unit, onDismiss: () -> Unit) {
    var text by remember { mutableStateOf(expected?.let { amountText(it) }.orEmpty()) }
    var day by remember { mutableStateOf(payday.toString()) }
    var error by remember { mutableStateOf<String?>(null) }
    val days = remember { listOf("0" to Words[R.string.reports_payday_spread]) + (1..31).map { it.toString() to CategoryStatuses.ordinal(it) } }
    FormDialog(stringResource(R.string.reports_income_title), rememberLeave(changed(text, day), onDismiss), confirm = stringResource(R.string.common_save), onConfirm = {
        runCatching { if (text.isBlank()) null else abs(amountValue(text)) }.onSuccess { amount ->
            val changes = listOfNotNull(("expectedIncome" to amount).takeIf { amount != expected },
                ("payday" to day.toInt()).takeIf { day.toInt() != payday })
            if (changes.isNotEmpty()) onSave(changes)
            onDismiss()
        }.onFailure { error = it.message }
    }) {
        HelpText(stringResource(R.string.reports_income_help))
        PrivateAmountField(text, { text = it }, stringResource(R.string.reports_income_field, currency))
        Choice(stringResource(R.string.reports_payday), day, days, { day = it })
        FormError(error)
    }
}

/**
 * Where the register shows a figure's transactions: its category or payee over the report's months,
 * or the day, in the one account the report is filtered to. Income sources have no register filter.
 */
private fun registerTarget(request: DrillRequest, choice: String = SubcategoryChoice.ALL): RegisterTarget? {
    val target = request.target
    val from = target.from ?: firstDay(request.key.from)
    val through = target.to ?: lastDay(request.key.to)
    val account = request.key.accounts.singleOrNull().orEmpty()
    return when (target.dimension) {
        "category" -> RegisterTarget(if (target.key == UNCATEGORIZED_BUCKET) "__none" else target.key, account, from, through,
            subcategory = if (target.key == UNCATEGORIZED_BUCKET) SubcategoryChoice.ALL else choice)
        "payee" -> target.key.takeIf { it.isNotBlank() }?.let { RegisterTarget(account = account, from = from, through = through, search = it) }
        "day" -> RegisterTarget(account = account, from = from, through = through)
        else -> null
    }
}

/**
 * The transactions behind a report figure, newest first; one opens in the editor, or all of them in the register.
 * A category with subcategories has them as pills above the lines, each with what was spent on it
 * (spending::breakdown); picking one ([choice]) narrows the lines, the figures, the register and the export to it.
 */
@Composable
private fun DrillSheet(request: DrillRequest, choice: String, choose: (String) -> Unit, vm: BudgetViewModel, cache: ReportBudgetCache, today: LocalDate,
                       close: () -> Unit, register: (() -> Unit)? = null, open: (JSONObject) -> Unit) {
    val key = request.key
    val target = request.target
    val parent = target.key.takeIf { target.dimension == "category" && it != UNCATEGORIZED_BUCKET }
    val detail = parent != null && SubcategoryChoice.has(key.budget, parent)
    // The lines last worked out stay while a new snapshot's are (after an edit): no spinner where they were.
    var answer by remember { mutableStateOf<Pair<DrillRequest, JSONObject>?>(null) }
    // Its lines' words follow the amounts setting (AmountPrivacy), as the report's do.
    val hidden = AmountPrivacy.hidden
    var error by remember(request) { mutableStateOf<String?>(null) }
    // The engine's lines and figures (all of them, plain or one child's, as chosen): asked again for each choice.
    val picked by rememberUpdatedState(choice)
    LaunchedEffect(request, hidden) {
        snapshotFlow { picked }.collectLatest { chosen ->
            val params = key.filter().put("dimension", target.dimension).put("key", target.key)
            if (parent != null) SubcategoryChoice.selector(chosen)?.let { params.put("subcategory", it) }
            vm.await("reportDrill", params).fold(
                { json -> answer = request to json; error = null },
                { error = it.message ?: Words[R.string.reports_drill_failed] })
        }
    }
    val model = rememberPrepared(answer, hidden) {
        answer?.let { (from, json) ->
            drillFrom(json, from.target.dimension, from.key.budget, cache.get(from.key.budget, today), from.target.from ?: firstDay(from.key.from),
                from.target.to ?: lastDay(from.key.to), from.key.accounts.toSet())
        }
    }
    // The rows by subcategory, for the whole category whatever is chosen, from each budget snapshot (the last held meanwhile).
    val breakdown = rememberPage(vm, "report:subcategories", listOf(parent, key.from, key.to, key.accounts, key.categories, languageKey()), key.budget) {
        if (parent == null || !detail) null
        else categoryBreakdown(vm.await("subcategoryBreakdown", subcategoryRequest(key.from, key.to, key.accounts, key.categories, parent)).getOrThrow(), cache.get(key.budget, today))
    }
    // Export: the engine writes the chosen rows by month, then the system asks where to save them.
    val coroutines = rememberCoroutineScope()
    val androidContext = LocalContext.current
    var csv by remember { mutableStateOf("") }
    var exportError by remember { mutableStateOf<String?>(null) }
    // Asks before the file leaves while amounts are hidden, as the report's own CSV does (AmountPrivacy).
    val realValues = rememberRealValues()
    realValues.Host()
    val exporter = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv")) { uri ->
        val content = csv
        if (uri != null) coroutines.launch {
            runCatching {
                withContext(Dispatchers.IO) {
                    replacing { mode -> androidContext.contentResolver.openOutputStream(uri, mode) }?.bufferedWriter()?.use { it.write(content) } ?: error(androidContext.getString(R.string.export_destination_failed))
                }
            }.onFailure { exportError = it.message }
        }
    }
    val exportRows: () -> Unit = {
        exportError = null
        if (parent != null) coroutines.launch {
            vm.await("subcategoryCsv", subcategoryRequest(key.from, key.to, key.accounts, key.categories, parent, choice)).fold(
                { json -> csv = json.text("items"); realValues.ask(RealValues.Export) { exporter.launch("urbudget-subcategories-${key.from}-${key.to}.csv") } },
                { exportError = it.message })
        }
    }
    val height = screenHeight()
    val income = target.dimension == "income"
    UrSheet(close) {
        SheetHeader(target.title, close, null, null)
        // With pills to choose from, the sheet keeps one height, so a pill stays under the finger that chose it.
        LazyColumn(Modifier.fillMaxWidth().then(if (detail) Modifier.height(height * .8f) else Modifier.heightIn(max = height * .8f)),
            contentPadding = PaddingValues(start = Gutter, end = Gutter, bottom = 28.dp)) {
            item(key = "range", contentType = "range") { Text(model?.range.orEmpty(), color = ur.muted, style = MaterialTheme.typography.bodyMedium) }
            item(key = "figures", contentType = "figures") {
                // Three in a row while each fits its third; at the largest text one under another, so no
                // label is cut ("Transactio", A6-F68).
                EvenOrStacked(Modifier.fillMaxWidth().padding(vertical = 12.dp), gap = 8.dp, fill = false) {
                    Figure(model?.figureLabel ?: stringResource(if (income) R.string.report_received else R.string.report_spent), model?.figure ?: "—")
                    Figure(stringResource(R.string.tab_transactions), model?.count ?: "—")
                    Figure(stringResource(R.string.report_average), model?.average ?: "—", alignEnd = true)
                }
                if (register != null || detail) EvenOrStacked(Modifier.fillMaxWidth().padding(bottom = 12.dp)) {
                    if (register != null) SecondaryButton(stringResource(R.string.reports_open_in_register), register, icon = Icons.AutoMirrored.Outlined.ReceiptLong)
                    if (detail) SecondaryButton(stringResource(R.string.reports_export_csv), exportRows, icon = Icons.Outlined.FileDownload)
                }
                FormError(exportError)
            }
            if (detail) item(key = "subcategories", contentType = "subcategories") {
                // A failure with rows to hold keeps them (held, taking no taps); with none it says so, with Try again.
                val failed = stringResource(R.string.reports_subcategories_failed)
                SubcategoryPills(breakdown.value, choice, breakdown.current, breakdown.error?.takeIf { breakdown.value == null }?.let { it.ifBlank { failed } },
                    choose, retry = breakdown.retry)
            }
            item(key = "lines", contentType = "lines") { Hairline() }
            if (model == null && error == null) item(key = "loading", contentType = "loading") { DelayedSpinner(Modifier.fillMaxWidth().height(160.dp)) }
            error?.let { message -> item(key = "error", contentType = "error") { Box(Modifier.padding(top = 12.dp)) { FormError(message) } } }
            model?.let { m ->
                if (m.lines.isEmpty()) item(key = "empty", contentType = "empty") { Text(stringResource(R.string.reports_no_transactions), Modifier.padding(vertical = 16.dp), color = ur.muted) }
                items(m.lines, key = { it.key }, contentType = { "line" }) { line -> DrillLineRow(line) { m.records[line.transactionId]?.let(open) } }
            }
        }
    }
}

/**
 * Which of a category's transactions the sheet lists, as pills on one line that scrolls: all of them,
 * each subcategory (archived ones say so) with what was spent on it, then No subcategory. The chosen
 * one is brought into view. Pills from an older snapshot stay, taking no taps, while the new ones come.
 */
@Composable
private fun SubcategoryPills(breakdown: CategoryBreakdown?, choice: String, current: Boolean, error: String?, choose: (String) -> Unit, retry: () -> Unit) {
    if (error != null) Column(Modifier.fillMaxWidth().padding(bottom = 8.dp)) {
        FormError(error)
        SecondaryButton(stringResource(R.string.page_try_again), retry, Modifier.fillMaxWidth().padding(vertical = 6.dp))
    }
    else Row(
        // To the sheet's edges, past the list's gutters, so a pill scrolls off the screen rather than under nothing.
        Modifier.layout { measurable, constraints ->
            val gutter = Gutter.roundToPx()
            val placeable = measurable.measure(constraints.copy(minWidth = constraints.maxWidth + gutter * 2, maxWidth = constraints.maxWidth + gutter * 2))
            layout(constraints.maxWidth, placeable.height) { placeable.place(-gutter, 0) }
        }.heightIn(min = 54.dp).horizontalScroll(rememberScrollState()).padding(horizontal = Gutter).padding(bottom = 10.dp).selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        if (breakdown != null) {
            SubcategoryPill(stringResource(R.string.reports_subcategory_all), breakdown.total, choice == SubcategoryChoice.ALL, current) { choose(SubcategoryChoice.ALL) }
            breakdown.rows.forEach { row ->
                val id = row.id ?: SubcategoryChoice.PLAIN
                // A subcategory's name is the person's own: kept in its direction in Arabic, as other report rows keep names.
                val name = Money.own(row.name)
                SubcategoryPill(if (row.archived) Money.joined(listOf(name, stringResource(R.string.reports_subcategory_archived))) else name, row.amount, choice == id, current) { choose(id) }
            }
        }
    }
}

@Composable
private fun SubcategoryPill(name: String, amount: String, selected: Boolean, enabled: Boolean, onClick: () -> Unit) {
    val view = remember { BringIntoViewRequester() }
    var size by remember { mutableStateOf(IntSize.Zero) }
    // Clear of the edges, by the gutter the first one has.
    val gutter = with(LocalDensity.current) { Gutter.toPx() }
    LaunchedEffect(selected, size) { if (selected && size != IntSize.Zero) view.bringIntoView(Rect(-gutter, 0f, size.width + gutter, size.height.toFloat())) }
    FilterPill(name, selected, onClick, figure = amount, enabled = enabled,
        modifier = Modifier.bringIntoViewRequester(view).onSizeChanged { size = it }.semantics { this.selected = selected; role = Role.RadioButton })
}
