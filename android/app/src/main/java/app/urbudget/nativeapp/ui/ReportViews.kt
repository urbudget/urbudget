package app.urbudget.nativeapp.ui

import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.layout.fillMaxHeight
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.DepositsOnlyView
import app.urbudget.nativeapp.LiquidityView
import app.urbudget.nativeapp.SavingsView
import app.urbudget.nativeapp.SpendingSplit
import androidx.compose.ui.unit.IntOffset
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.collapse
import androidx.compose.ui.semantics.expand
import androidx.compose.ui.semantics.liveRegion
import app.urbudget.nativeapp.holdingsIn
import app.urbudget.nativeapp.reportMonthName
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.State
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowLeft
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.FileDownload
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material.icons.outlined.Payments
import androidx.compose.material.icons.automirrored.outlined.ReceiptLong
import androidx.compose.material.icons.outlined.MoreHoriz
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import app.urbudget.nativeapp.AccountChip
import app.urbudget.nativeapp.SheetBar
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.Words
import androidx.compose.ui.platform.testTag
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.AgeView
import app.urbudget.nativeapp.AllocationView
import app.urbudget.nativeapp.InvestIncomeView
import app.urbudget.nativeapp.PerformanceView
import app.urbudget.nativeapp.ReportNote
import app.urbudget.nativeapp.BalanceSheetView
import app.urbudget.nativeapp.orderedHoldings
import app.urbudget.nativeapp.orderedRows
import app.urbudget.nativeapp.RowOrder
import app.urbudget.nativeapp.BalancesView
import app.urbudget.nativeapp.CalendarView
import app.urbudget.nativeapp.CashFlowView
import app.urbudget.nativeapp.CategoryView
import app.urbudget.nativeapp.DrillLine
import app.urbudget.nativeapp.DrillTarget
import app.urbudget.nativeapp.FigureRow
import app.urbudget.nativeapp.FilterGroup
import app.urbudget.nativeapp.ForecastDueRow
import app.urbudget.nativeapp.ForecastRow
import app.urbudget.nativeapp.ForecastView
import app.urbudget.nativeapp.HeatModel
import app.urbudget.nativeapp.IncomeExpenseView
import app.urbudget.nativeapp.IncomeView
import app.urbudget.nativeapp.MonthRange
import app.urbudget.nativeapp.NetWorthView
import app.urbudget.nativeapp.OverTimeView
import app.urbudget.nativeapp.PayeeRow
import app.urbudget.nativeapp.PayeeView
import app.urbudget.nativeapp.allDates
import app.urbudget.nativeapp.ReportColors
import app.urbudget.nativeapp.ReportView
import app.urbudget.nativeapp.SecurityInfo
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.foundation.layout.fillMaxSize
import app.urbudget.nativeapp.RowStyle
import app.urbudget.nativeapp.Tile
import app.urbudget.nativeapp.Tone
import app.urbudget.nativeapp.customRange
import app.urbudget.nativeapp.customTo
import app.urbudget.nativeapp.customToLimits
import app.urbudget.nativeapp.filterIsOn
import app.urbudget.nativeapp.filterToggle
import app.urbudget.nativeapp.FOLD_ROWS
import app.urbudget.nativeapp.foldRows
import app.urbudget.nativeapp.shownRows
import app.urbudget.nativeapp.folds
import app.urbudget.nativeapp.PeriodKind
import app.urbudget.nativeapp.period
import app.urbudget.nativeapp.periodAnchor
import app.urbudget.nativeapp.periodKind
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import java.time.YearMonth

/** Whether the figures on screen belong to an earlier request while a new one loads: they dim and stop taking taps. */
internal val LocalStale = compositionLocalOf { false }

/**
 * How brightly the figures on screen are drawn: dimmed only once new ones have been loading for a
 * moment, so stepping through periods that load quickly never flickers. A state read while
 * drawing, so the fade redraws without recomposing.
 */
internal val LocalDim = staticCompositionLocalOf<State<Float>> { mutableFloatStateOf(1f) }

/** How a report's rows come and go as its figures change: new ones fade in, the rest slide to their places. */
internal fun LazyItemScope.reportItem(): Modifier =
    Modifier.animateItem(fadeInSpec = tween(220), placementSpec = spring(stiffness = Spring.StiffnessMediumLow, visibilityThreshold = IntOffset.VisibilityThreshold),
        fadeOutSpec = tween(140))

/** What a report's rows and charts can ask of the screen. */
@Stable
internal class ReportActions(
    val drill: (DrillTarget) -> Unit,
    val setGroup: (String?) -> Unit,
    val setByGroup: (Boolean) -> Unit,
    val toggleChart: (String) -> Unit,
    val toggleExpand: (String) -> Unit,
    val showAllPayees: () -> Unit,
    /** What the allocation's ring is by: kind, account or currency. */
    val setBy: (String) -> Unit = {},
    /** Opens an account's Holdings page. */
    val openHoldings: ((String) -> Unit)? = null,
    /** Offers the ways to keep an account up to date; with no account, the Investments page. */
    val setUpHoldings: ((String) -> Unit)? = null,
    /** Spending by category in place of by group, on the Category view. */
    val setFlat: (Boolean) -> Unit = {},
    /** Brief 06: opens an account's register (a Balance sheet loan row's "Open register"). */
    val openRegister: ((String) -> Unit)? = null,
    /** Opens a category on its subcategories, on the Category view; null goes back to the list it's in. */
    val setCategory: (String?) -> Unit = {},
)

/**
 * What's picked on a report (a slice, a month, a holding, an open detail), shared by the chart and
 * the list under it, so picking either marks both. A report starts with nothing picked, and again
 * when its period, accounts or grouping change; new figures for the same ones keep what they still
 * have ([keepTo]).
 */
@Stable
internal class ChartPick {
    var key by mutableStateOf<String?>(null)
    var month by mutableStateOf<String?>(null)
    var measure by mutableStateOf("value")
    var security by mutableStateOf<String?>(null)
    var performance by mutableStateOf(false)
    var statement by mutableStateOf(false)
    var account by mutableStateOf<String?>(null)
    /** Brief 06: the loan whose row actions are open; not kept, as an open menu isn't. */
    var loan by mutableStateOf<String?>(null)

    /** All of it as text, to keep or to come back to. */
    fun snapshot(): List<String> =
        listOf(key.orEmpty(), month.orEmpty(), measure, security.orEmpty(), performance.toString(), account.orEmpty(), statement.toString())

    /** Lets go of what new figures no longer have (a month, a part, a holding, a performance to open), keeping the rest. */
    fun keepTo(months: Collection<String>, parts: Collection<String>, securities: Collection<String>, hasPerformance: Boolean) {
        if (month != null && month !in months) { month = null; statement = false }
        if (key != null && key !in parts) key = null
        if (security != null && security !in securities) { security = null; account = null }
        if (performance && !hasPerformance) performance = false
    }

    companion object {
        fun from(saved: List<String>) = ChartPick().apply {
            key = saved.getOrNull(0)?.ifEmpty { null }
            month = saved.getOrNull(1)?.ifEmpty { null }
            measure = saved.getOrNull(2) ?: "value"
            security = saved.getOrNull(3)?.ifEmpty { null }
            performance = saved.getOrNull(4).toBoolean()
            account = saved.getOrNull(5)?.ifEmpty { null }
            statement = saved.getOrNull(6).toBoolean()
        }
        val Saver = listSaver<ChartPick, String>(save = { it.snapshot() }, restore = { from(it) })
    }
}

/** Keeps of a pick what a report view's new figures still have: the months its charts step through, its ring's parts, its holdings. */
internal fun ChartPick.keepTo(view: ReportView) {
    val months = when (view) {
        is OverTimeView -> view.chart.keys
        is CategoryView -> view.months?.chart?.keys.orEmpty()
        is IncomeExpenseView -> view.chart.keys
        is IncomeView -> view.monthly?.keys.orEmpty()
        is CashFlowView -> view.chart.keys
        is NetWorthView -> view.chart.keys
        is BalancesView -> view.chart?.keys.orEmpty()
        is AgeView -> view.chart.keys
        is PerformanceView -> view.value.keys
        is InvestIncomeView -> view.chart?.keys.orEmpty()
        is SavingsView -> view.balance.keys
        is LiquidityView -> view.chart?.keys.orEmpty()
        else -> emptyList()
    }
    val parts = when (view) {
        is CategoryView -> view.rows.map { it.key } + view.slices.map { it.key }
        is PayeeView -> view.map.map { it.key }
        is IncomeView -> view.bars.map { it.key } + view.slices.map { it.key }
        is AllocationView -> view.bars.map { it.key }
        else -> emptyList()
    }
    val securities = when (view) {
        is BalanceSheetView -> view.securities.keys
        is AllocationView -> view.securities.keys
        is InvestIncomeView -> view.securities.keys
        else -> emptySet()
    }
    keepTo(months.toSet(), parts.toSet(), securities, (view as? NetWorthView)?.performance != null || (view as? BalanceSheetView)?.performance != null)
}

/** The same for the forecast, whose chart steps through days. */
internal fun ChartPick.keepTo(view: ForecastView) = keepTo(view.chart.keys.toSet(), emptySet(), emptySet(), false)

/** A pinned point's name as its chart says it ("August 2026", a day), else the key itself made readable. */
internal fun pinnedTitle(keys: List<String>, titles: List<String>, key: String?): String? =
    key?.let { titles.getOrNull(keys.indexOf(it)) ?: reportMonthName(it) }

/**
 * The arrows that step a chart's pin a month at a time, either side of its name; the name clears it.
 * Like the period's arrows over the page, they mirror in Arabic (the chart itself stays left to
 * right). The name slides in from the side its month came from, and a screen reader says the new
 * one once.
 */
@Composable
internal fun PointStepper(keys: List<String>, titles: List<String>, pick: ChartPick) {
    val index = keys.indexOf(pick.month)
    val start = index < 0
    val label = titles.getOrNull(index) ?: stringResource(R.string.inspect_whole_range)
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
        TextButton({ pick.month = keys.getOrNull(if (start) keys.lastIndex else index - 1) }, enabled = keys.isNotEmpty() && index != 0) {
            Icon(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, stringResource(R.string.assistant_previous))
        }
        Column(Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite }, horizontalAlignment = Alignment.CenterHorizontally) {
            SlidingLabel(label, keys.getOrNull(index).orEmpty(), style = MaterialTheme.typography.labelLarge, color = LocalContentColor.current, millis = 160)
            if (!start) TextButton({ pick.month = null }) { Text(stringResource(R.string.inspect_whole_range)) }
        }
        TextButton({ pick.month = keys.getOrNull(index + 1) }, enabled = index < keys.lastIndex) {
            Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, stringResource(R.string.assistant_next))
        }
    }
}

/** A disclosure's chevron: pointing along the line while shut, turning down as it opens (the other way round in Arabic). */
@Composable
internal fun Chevron(open: Boolean, modifier: Modifier = Modifier, tint: Color = ur.text2) {
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val turn by animateFloatAsState(if (open) 0f else if (rtl) 90f else -90f, tween(200, easing = FastOutSlowInEasing), label = "chevron")
    Icon(Icons.Outlined.KeyboardArrowDown, null, modifier.graphicsLayer { rotationZ = turn }, tint = tint)
}

/** What folds or opens a disclosure, as a screen reader says it: "Collapse Details", "Expand Details". */
internal class FoldWords(val collapse: String, val expand: String)

@Composable
internal fun foldWords(title: String) = FoldWords(stringResource(R.string.fold_collapse, title), stringResource(R.string.fold_expand, title))

/** A tap that opens or folds what's under it, saying which to a screen reader (expanded or collapsed, and the action to change it). */
internal fun Modifier.disclosure(open: Boolean, toggle: () -> Unit, words: FoldWords): Modifier =
    clickable(role = Role.Button, onClickLabel = if (open) words.collapse else words.expand, onClick = toggle)
        .semantics { if (open) collapse(words.collapse) { toggle(); true } else expand(words.expand) { toggle(); true } }

/**
 * A line that opens what's under it, its chevron turning as it does; [content] eases open and shut
 * under the line, which stays where it is.
 */
@Composable
internal fun Disclosure(title: String, fold: Fold, content: @Composable ColumnScope.() -> Unit) {
    Column {
        Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).disclosure(fold.open, fold.toggle, foldWords(spokenAmounts(title)))
            .heightIn(min = 48.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Chevron(fold.open, Modifier.size(20.dp), tint = ur.accent)
            Spacer(Modifier.width(6.dp))
            Text(title, Modifier.spokenAmounts(title), color = ur.accent, style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold)
        }
        AnimatedVisibility(fold.open, enter = expandVertically(tween(200, easing = FastOutSlowInEasing)) + fadeIn(tween(200)),
            exit = shrinkVertically(tween(200, easing = FastOutSlowInEasing)) + fadeOut(tween(160))) {
            Column(Modifier.padding(top = 4.dp), verticalArrangement = Arrangement.spacedBy(10.dp), content = content)
        }
    }
}

/**
 * The details opened from a report: a holding's, and the performance behind Net worth or the
 * Balance sheet. [expanded] and [toggle] are the folds of the report they're opened from, so one
 * opened from a month's statement folds in that statement's set. While new figures load (LocalStale)
 * they stay open on the last ones, dimmed, their actions waiting.
 */
@Composable
internal fun ReportInspection(
    view: ReportView?, pick: ChartPick, actions: ReportActions, expanded: Set<String>, toggle: (String) -> Unit,
    useSettings: () -> Unit, export: (List<String>) -> Unit, exportError: String?,
) {
    val stale = LocalStale.current
    val details = when (view) {
        is BalanceSheetView -> view.securities
        is AllocationView -> view.securities
        is InvestIncomeView -> view.securities
        else -> emptyMap()
    }
    pick.security?.let { details[it] }?.let { detail ->
        val account = if (view is AllocationView && view.by == "account") pick.key else pick.account
        HoldingDetails(detail, account, actions.openHoldings) { pick.security = null }
    }
    if (view is BalanceSheetView) pick.loan?.let { id -> LoanRowActions(id, actions.openRegister) { pick.loan = null } }
    val performance = when (view) {
        is BalanceSheetView -> view.performance
        is NetWorthView -> view.performance
        else -> null
    }
    if (pick.performance && performance != null) {
        val child = rememberSaveable(saver = ChartPick.Saver) { ChartPick().apply { month = pick.month } }
        // New figures keep the month picked in here while they still have it.
        LaunchedEffect(performance) { child.keepTo(performance) }
        DetailScreen(stringResource(R.string.reports_performance), stringResource(if (view is BalanceSheetView) R.string.inspect_from_balance else R.string.inspect_from_net_worth),
            { pick.performance = false }, actions = {
                // The report it opens is left as it is now, the performance open, so Back comes back to it.
                InspectionMenu(!stale, { useSettings(); pick.performance = false }, { export(performance.accounts.map { it.key }) })
            }, top = { if (exportError != null) Box(Modifier.padding(horizontal = Gutter)) { FormError(exportError) } }) {
            performanceBody(performance, actions, Folds(expanded, toggle), child)
        }
    }
}

/** The performance page's own actions, under its bar's "…": open the full report with its settings, and export it. */
@Composable
private fun InspectionMenu(enabled: Boolean, useSettings: () -> Unit, export: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        RoundIconButton(Icons.Outlined.MoreHoriz, stringResource(R.string.common_more_actions), { open = true }, enabled = enabled)
        UrMenu(open, { open = false }) {
            UrMenuItem(text = { Text(stringResource(R.string.inspect_settings)) }, onClick = { open = false; useSettings() },
                leadingIcon = { Icon(Icons.Outlined.Tune, null) })
            UrMenuItem(text = { Text(stringResource(R.string.reports_export_csv)) }, onClick = { open = false; export() },
                leadingIcon = { Icon(Icons.Outlined.FileDownload, null) })
        }
    }
}

/** The orders a report's list of accounts can be in: as the budget lists them, by balance, by change, or by name. */
@Composable
private fun accountOrders() = listOf(RowOrder.LISTED to stringResource(R.string.account_label), RowOrder.VALUE to stringResource(R.string.ibkr_value),
    RowOrder.CHANGE to stringResource(R.string.report_change), RowOrder.NAME to stringResource(R.string.name_label))

/** A tap that only counts while the figures are current. */
@Composable
internal fun live(onClick: (() -> Unit)?): (() -> Unit)? = if (LocalStale.current) null else onClick

/**
 * One part of a white card on the grey page. A card's head, rows and foot are separate lazy items,
 * so a long list inside a card still scrolls lazily; the first part rounds the top, the last the bottom.
 */
@Composable
internal fun CardPart(top: Boolean, bottom: Boolean, modifier: Modifier = Modifier, live: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    val dim = LocalDim.current
    val shape = RoundedCornerShape(topStart = if (top) 18.dp else 0.dp, topEnd = if (top) 18.dp else 0.dp,
        bottomStart = if (bottom) 18.dp else 0.dp, bottomEnd = if (bottom) 18.dp else 0.dp)
    Column(modifier.fillMaxWidth().padding(top = if (top) 12.dp else 0.dp).graphicsLayer { alpha = if (live) 1f else dim.value }
        .clip(shape).background(ur.surface), content = content)
}

@Composable
internal fun PanelTitle(title: String, aside: String? = null) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(title, color = ur.text, style = MaterialTheme.typography.titleMedium)
        aside?.let { Text(it, Modifier.spokenAmounts(it), color = ur.muted, style = MaterialTheme.typography.bodySmall) }
    }
}

@Composable
internal fun HelpText(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier.spokenAmounts(text), color = ur.muted, style = MaterialTheme.typography.bodySmall)
}

@Composable
internal fun EmptyText(text: String) {
    Text(text, Modifier.fillMaxWidth().padding(vertical = 18.dp), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
}

/** A card of one part: a title and its chart. */
internal fun LazyListScope.panel(key: String, content: @Composable ColumnScope.() -> Unit) {
    item(key = key, contentType = "panel") {
        CardPart(top = true, bottom = true, reportItem()) { Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp), content = content) }
    }
}

/** A card that opens another page: its name, what's there, and a chevron to it, as a list's rows have. */
internal fun LazyListScope.linkCard(key: String, title: String, subtitle: String? = null, open: () -> Unit) {
    item(key = key, contentType = "link") {
        CardPart(top = true, bottom = true, reportItem()) { FigureRowView(FigureRow(key, title, subtitle = subtitle), open, false) }
    }
}

/** Whether a long list is opened out, and the way to open and close it. */
internal class Fold(val open: Boolean, val toggle: () -> Unit)

/** The lists of a view that are opened out, each by its card's key. */
internal class Folds(private val expanded: Set<String>, private val toggle: (String) -> Unit) {
    fun of(key: String) = Fold("fold:$key" in expanded) { toggle("fold:$key") }

    /**
     * A choice kept with the report's folds, so it lasts as they do (folding the phone, Back from what
     * the report opens): one of [options], [default] while none other is chosen.
     */
    fun choice(key: String, options: List<String>, default: String): Choice {
        val now = options.firstOrNull { it != default && of("$key=$it").open } ?: default
        return Choice(now) { next ->
            if (next != now) {
                if (now != default) of("$key=$now").toggle()
                if (next != default) of("$key=$next").toggle()
            }
        }
    }
}

/** A report's choice ([Folds.choice]): what's chosen, and how to choose another. */
internal class Choice(val value: String, val set: (String) -> Unit)

/**
 * A report list's heading with the order it's in beside it ([SortMenu]). Where the list's own order
 * would only repeat the heading ("By account", "Account"), [nameDefault] false has it say "Sort".
 */
@Composable
internal fun SortedTitle(title: String, aside: String?, options: List<Pair<String, String>>, order: Choice, nameDefault: Boolean = true) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f)) { PanelTitle(title, aside) }
        SortMenu(options, order.value, order.set, Modifier.padding(start = 8.dp), nameDefault)
    }
}

/**
 * A card of rows, each its own lazy item, between an optional head and foot. With a [fold], a list
 * longer than six rows shows six, and the rest behind "Show all": a view leads with its figures
 * and charts, and a long list waits to be asked for.
 */
internal fun <T> LazyListScope.card(
    key: String, rows: List<T>, rowKey: (T) -> Any, rowType: String, fold: Fold? = null,
    head: (@Composable ColumnScope.() -> Unit)? = null, foot: (@Composable ColumnScope.() -> Unit)? = null,
    row: @Composable (T, Boolean) -> Unit,
) {
    val hasFoot = foot != null
    val folding = fold != null && folds(rows.size)
    val shown = if (fold != null) foldRows(rows, fold.open) else rows
    if (head != null) item(key = "$key:head", contentType = "$rowType:head") {
        CardPart(top = true, bottom = rows.isEmpty() && !hasFoot, reportItem()) { Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp), content = head) }
    }
    itemsIndexed(shown, key = { _, r -> "$key:${rowKey(r)}" }, contentType = { _, _ -> rowType }) { i, r ->
        CardPart(top = head == null && i == 0, bottom = !hasFoot && !folding && i == shown.lastIndex, reportItem()) { row(r, i < shown.lastIndex || folding) }
    }
    if (folding && fold != null) item(key = "$key:fold", contentType = "fold") {
        CardPart(top = false, bottom = !hasFoot, reportItem()) {
            FoldText(if (fold.open) stringResource(R.string.ibkr_show_fewer) else stringResource(R.string.show_all_count, Money.count(rows.size.toLong())), fold.toggle)
            if (hasFoot) Hairline(start = 16.dp)
        }
    }
    if (foot != null) item(key = "$key:foot", contentType = "$rowType:foot") {
        CardPart(top = head == null && rows.isEmpty(), bottom = true, reportItem()) { Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp), content = foot) }
    }
}

/** What opens a folded list out, or folds it again. */
@Composable
private fun FoldText(text: String, toggle: () -> Unit, start: Dp = 16.dp) {
    Text(text, Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = toggle).padding(start = start, end = 16.dp, top = 14.dp, bottom = 14.dp),
        color = ur.accent, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
}

/** The headline figures, two to a row; with [lead], the first across the row on its own, larger, the rest two to a row under it. */
internal fun LazyListScope.tileRows(key: String, tiles: List<Tile>, lead: Boolean = false) {
    tileRowsOf(tiles, lead).forEachIndexed { i, pair ->
        item(key = "$key:tiles:$i", contentType = if (lead && i == 0) "lead" else "tiles") {
            val dim = LocalDim.current
            val modifier = reportItem().padding(top = if (i == 0) 12.dp else 10.dp).graphicsLayer { alpha = dim.value }
            if (lead && i == 0) TileCard(pair.single(), modifier.fillMaxWidth(), lead = true) else TilePair(pair, modifier)
        }
    }
}

private fun tileRowsOf(tiles: List<Tile>, lead: Boolean) =
    if (lead && tiles.isNotEmpty()) listOf(tiles.take(1)) + tiles.drop(1).chunked(2) else tiles.chunked(2)

/** The number of lazy items [tileRows] emits. */
internal fun tileRowCount(tiles: List<Tile>, lead: Boolean = false) = tileRowsOf(tiles, lead).size

/**
 * A row of a report's list: its title over a detail line, and its figure. A row that opens its own
 * rows ([FigureRow.expand]) has a chevron that turns as it does; one that opens something else, a
 * chevron to it; one that pins its month on the chart ([pinned]) is marked while it's the one pinned.
 * With a [split] it draws what the figure was made of, and says it in figures while it's pinned.
 */
@Composable
internal fun FigureRowView(row: FigureRow, onClick: (() -> Unit)?, divider: Boolean, expanded: Boolean = false, next: RowStyle? = null, pinned: Boolean? = null, bar: SheetBar? = null,
                           split: SpendingSplit? = null) {
    val click = live(onClick)
    if (row.style == RowStyle.Section) {
        Text(row.title, Modifier.fillMaxWidth().background(ur.surface2).padding(horizontal = 16.dp, vertical = 8.dp),
            color = ur.muted, style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.Bold)
        return
    }
    if (row.style == RowStyle.Note) {
        Column {
            HelpText(row.title, Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp))
            if (divider) Hairline(start = 16.dp)
        }
        return
    }
    val strong = row.style == RowStyle.Total || row.style == RowStyle.Net || row.style == RowStyle.Group
    // A group's own rows (its categories, a section's accounts) sit in under it, quieter, on a line that joins them to it.
    val child = row.style == RowStyle.Child
    val guide = ur.borderStrong
    Column(when {
        child -> Modifier.childGuide(guide, last = next != null && next != RowStyle.Child)
        next == RowStyle.Child && row.expand != null -> Modifier.childGuide(guide, last = false, fromMiddle = true)
        else -> Modifier
    }) {
        val folds = if (row.expand != null) foldWords(Money.own(row.title)) else null
        val pin = if (pinned != null) stringResource(if (pinned) R.string.inspect_whole_range else R.string.period_show_month) else null
        // The pinned row's tint comes and goes as a press's does.
        val wash = if (pinned == null) Color.Transparent else animateColorAsState(if (pinned) ur.accentSoft else Color.Transparent, tween(110), label = "pinned row").value
        val tap = when {
            click == null -> Modifier
            folds != null -> Modifier.disclosure(expanded, click, folds)
            pin != null -> Modifier.clickable(role = Role.Button, onClickLabel = pin, onClick = click).semantics { selected = pinned == true }
            else -> Modifier.clickable(onClick = click)
        }
        Row(Modifier.fillMaxWidth().background(wash).then(tap).heightIn(min = if (child) 44.dp else 50.dp)
            .padding(start = if (child) ChildIndent else 16.dp, end = 16.dp, top = 8.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically) {
            if (row.expand != null) {
                Chevron(expanded, Modifier.size(20.dp))
                Spacer(Modifier.width(4.dp))
            }
            FigureOverDetail(Modifier.weight(1f), wide = split != null, title = {
                Text(Money.own(row.title), color = if (row.style == RowStyle.Muted) ur.muted else if (child) ur.text2 else ur.text,
                    style = if (child) MaterialTheme.typography.bodyMedium else MaterialTheme.typography.bodyLarge,
                    fontWeight = if (strong) FontWeight.Bold else if (child) FontWeight.Normal else FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }, figure = {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (row.value.isNotEmpty()) Text(row.value, Modifier.padding(start = 10.dp).spokenAmounts(row.value),
                        color = when (row.tone) { Tone.Negative -> ur.negative; Tone.Positive -> ur.positive; Tone.None -> if (child) ur.text2 else ur.text },
                        style = (if (child) MaterialTheme.typography.bodyMedium else MaterialTheme.typography.bodyLarge).merge(Tabular),
                        fontWeight = if (strong) FontWeight.Bold else if (child) FontWeight.Medium else FontWeight.SemiBold, maxLines = 1)
                    if (onClick != null && row.expand == null && pinned == null) Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.padding(start = 4.dp).size(18.dp), tint = ur.muted)
                }
            }) {
                row.subtitle?.let { Text(it, Modifier.spokenAmounts(it), color = ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular).copy(lineBreak = LineBreak.Heading), maxLines = 3, overflow = TextOverflow.Ellipsis) }
                split?.let { SplitBar(it, open = pinned != false) }
            }
        }
        if (bar != null) {
            val tint = if (bar.end < bar.zero) ur.negative else if (row.key.startsWith("s:Liabilities:")) reportPalette().color(1) else ur.accent
            val axis = ur.muted
            val plotted = bar.forLayout(LocalLayoutDirection.current == LayoutDirection.Rtl)
            Spacer(Modifier.fillMaxWidth().padding(start = ChildIndent, end = 16.dp, bottom = 6.dp).height(10.dp).drawBehind {
                val zero = size.width * plotted.zero
                drawLine(tint, Offset(zero, center.y), Offset(size.width * plotted.end, center.y), 5.dp.toPx())
                val x = zero.coerceIn(0.5f, size.width.coerceAtLeast(1f) - 0.5f)
                drawLine(axis, Offset(x, 0f), Offset(x, size.height), 1.dp.toPx())
            })
        }
        // A group and its own rows read as one block on their line: no rule between them, only after the last.
        if (divider && next != RowStyle.Child) Hairline(start = 16.dp)
    }
}

/**
 * A row's [title] and [figure] with its [detail] under the title: beside the figure while that's one
 * line, else (or when it's [wide]) beneath both, the row's whole width, rather than wrapped into the title's column.
 */
@Composable
private fun FigureOverDetail(modifier: Modifier, wide: Boolean, title: @Composable () -> Unit, figure: @Composable () -> Unit, detail: @Composable () -> Unit) {
    androidx.compose.ui.layout.Layout(contents = listOf(title, figure, detail), modifier = modifier) { (titles, figures, details), constraints ->
        val width = constraints.maxWidth
        val loose = androidx.compose.ui.unit.Constraints(maxWidth = width)
        val f = figures.first().measure(loose)
        val room = (width - f.width).coerceAtLeast(0)
        val t = titles.first().measure(androidx.compose.ui.unit.Constraints(maxWidth = room))
        val beside = !wide && details.all { it.maxIntrinsicWidth(Int.MAX_VALUE) <= room }
        val under = details.map { it.measure(if (beside) androidx.compose.ui.unit.Constraints(maxWidth = room) else loose) }
        val gap = 2.dp.roundToPx()
        val first = if (beside) t.height else maxOf(t.height, f.height)
        val named = first + under.sumOf { it.height + gap }
        val height = maxOf(named, f.height)
        layout(width, height) {
            var y = (height - named) / 2
            t.placeRelative(0, y + (first - t.height) / 2)
            f.placeRelative(width - f.width, if (beside) (height - f.height) / 2 else y + (first - f.height) / 2)
            y += first
            under.forEach { it.placeRelative(0, y + gap); y += it.height + gap }
        }
    }
}

/**
 * What a month's figure was made of, as a bar in the chart's colours as long as the month beside
 * the longest one; [open], its parts are written out under it. Hidden amounts (AmountPrivacy) leave
 * the bar out, whose length would compare the months.
 */
@Composable
private fun SplitBar(split: SpendingSplit, open: Boolean) {
    val palette = reportPalette()
    Column(Modifier.fillMaxWidth().animateContentSize(tween(220))) {
        if (!AmountPrivacy.hidden) Row(Modifier.fillMaxWidth(split.fraction.coerceIn(.01f, 1f)).padding(top = 5.dp, bottom = 3.dp).height(8.dp).clip(RoundedCornerShape(3.dp))
            .semantics { if (!open && split.spoken.isNotEmpty()) contentDescription = split.spoken }, horizontalArrangement = Arrangement.spacedBy(1.5.dp)) {
            split.parts.forEach { (color, value) -> Box(Modifier.weight(value).fillMaxHeight().background(palette.color(color))) }
        }
        if (open && split.figures.isNotEmpty()) ReadoutFlow(split.figures, Modifier.padding(top = 4.dp, bottom = 2.dp))
    }
}

/** Where a group's own rows start: past the group's chevron and name. */
internal val ChildIndent = 52.dp

/** The line joining a group's own rows to it, under the middle of its chevron. */
private val GuideAt = 26.dp

/**
 * The line down a group's rows: through each of them, ending short of the last one's foot. A
 * group row that opens them starts it under its chevron ([fromMiddle]).
 */
internal fun Modifier.childGuide(color: Color, last: Boolean, fromMiddle: Boolean = false): Modifier = drawBehind {
    val x = if (layoutDirection == LayoutDirection.Rtl) size.width - GuideAt.toPx() else GuideAt.toPx()
    val top = if (fromMiddle) size.height / 2 + 12.dp.toPx() else 0f
    val bottom = if (last) size.height - 16.dp.toPx() else size.height
    if (bottom > top) drawLine(color, Offset(x, top), Offset(x, bottom), 2.dp.toPx(), StrokeCap.Round)
}

/**
 * A table's rows with each section folded on its own, as [card] folds a list: a section of nine or
 * more of its own rows (sources, groups) shows six, then a More row for the rest; its total and
 * the rows outside any section stay. [under] gives the rows shown under one, such as an open group's categories.
 */
private fun foldedSections(key: String, table: List<FigureRow>, folds: Folds, under: (FigureRow) -> List<FigureRow>): List<FigureRow> = buildList {
    fun own(r: FigureRow) = r.style == RowStyle.Plain || r.style == RowStyle.Group || r.style == RowStyle.Muted
    // The table in runs, each from a section's heading to the next.
    val runs = mutableListOf<MutableList<FigureRow>>()
    table.forEach { r -> if (r.style == RowStyle.Section || runs.isEmpty()) runs.add(mutableListOf()); runs.last().add(r) }
    runs.forEachIndexed { i, run ->
        val mine = run.count(::own)
        val fold = "$key:$i"
        val folding = folds(mine)
        val open = folds.of(fold).open
        var place = 0
        run.forEach { r ->
            if (!own(r)) add(r)
            else {
                if (!folding || open || place < FOLD_ROWS) { add(r); addAll(under(r)) }
                if (folding && place == mine - 1) add(FigureRow("more:$key:$i", Words[R.string.show_all_count, Money.count(mine.toLong())], style = RowStyle.More, expand = fold))
                place++
            }
        }
    }
}

/** The style of the row after each, by key: a row knows when a group's own rows follow it, or stop. */
private fun nextStyles(rows: List<FigureRow>): Map<String, RowStyle> = rows.zipWithNext().associate { (a, b) -> a.key to b.style }

/** Lays out a report's body as lazy items. */
internal fun LazyListScope.reportBody(view: ReportView, actions: ReportActions, expanded: Set<String>, payeeQuery: String, onPayeeQuery: (String) -> Unit, payees: List<PayeeRow>,
                                       pick: ChartPick) {
    val folds = Folds(expanded, actions.toggleExpand)
    when (view) {
        is CategoryView -> categoryBody(view, actions, pick, folds)
        is PayeeView -> payeeBody(view, actions, payeeQuery, onPayeeQuery, payees, pick, folds)
        is OverTimeView -> overTimeBody(view, actions, folds, pick)
        is CalendarView -> calendarBody(view, actions, folds)
        is IncomeExpenseView -> incomeExpenseBody(view, actions, expanded, folds, pick)
        is IncomeView -> incomeBody(view, actions, pick, folds)
        is CashFlowView -> cashFlowBody(view, folds, pick)
        is NetWorthView -> netWorthBody(view, folds, pick)
        is BalanceSheetView -> balanceSheetBody(view, folds, pick)
        is BalancesView -> balancesBody(view, actions, folds, pick)
        is AgeView -> ageBody(view, folds, pick)
        is PerformanceView -> performanceBody(view, actions, folds, pick)
        is AllocationView -> allocationBody(view, actions, pick, folds)
        is InvestIncomeView -> investIncomeBody(view, actions, folds, pick)
        is SavingsView -> savingsBody(view, actions, folds, pick)
        is LiquidityView -> liquidityBody(view, pick)
        is DepositsOnlyView -> depositsPart(view.part, actions, folds)
    }
}

/** Where the "All payees" card starts within a payee report's body, for the jump to it. */
internal fun payeeListOffset(view: PayeeView) = tileRowCount(view.tiles) + 1

private fun LazyListScope.categoryBody(v: CategoryView, a: ReportActions, pick: ChartPick, folds: Folds) {
    tileRows("categories", v.tiles)
    val open: (String) -> Unit = { key ->
        if (key != "__other") {
            pick.key = null
            // A group opens its categories; a category its subcategories, or its transactions with none; a subcategory its transactions.
            when {
                v.category != null -> a.drill(DrillTarget(v.centerLabel, "category", v.category, choice = key))
                key in v.deeper -> a.setCategory(key)
                v.group != null || v.flat -> a.drill(DrillTarget(v.rows.firstOrNull { it.key == key }?.label ?: key, "category", key))
                else -> a.setGroup(key)
            }
        }
    }
    val opens: @Composable (String?) -> String = { key ->
        stringResource(when {
            v.category == null && (if (key != null) key in v.deeper else v.deeper.isNotEmpty()) -> R.string.chart_see_subcategories
            v.category != null || v.group != null || v.flat -> R.string.chart_see_transactions
            else -> R.string.chart_see_categories
        })
    }
    // A row in the "Other" slice is picked with it.
    val otherKeys = v.rows.filter { it.color == ReportColors.OTHER }.map { it.key }.toSet()
    // Only a part this view has is picked: one left from another grouping (a group, after Category) marks nothing.
    val chosen = pick.key?.takeIf { k -> v.rows.any { it.key == k } || v.slices.any { it.key == k } }
    fun pickedRow(key: String): Boolean? = chosen?.let { it == key || (it == "__other" && key in otherKeys) }
    card("categories:list", v.rows, { it.key }, "bar", fold = folds.of("categories:list"), head = {
        if (v.category != null) {
            // Back to the list it was opened from: its group's, or every category's.
            OpenPath(v.groupLabel ?: stringResource(R.string.category_all), v.centerLabel) { a.setCategory(null) }
        } else if (v.group != null) OpenPath(stringResource(R.string.reports_all_groups), v.centerLabel) { a.setGroup(null) }
        else {
            PanelTitle(stringResource(if (v.flat) R.string.reports_spending_by_category else R.string.reports_spending_by_group))
            // The groups, or every category on the one ring.
            Segmented(listOf("group" to stringResource(R.string.group_label), "category" to stringResource(R.string.category_label)), if (v.flat) "category" else "group",
                { a.setFlat(it == "category") })
        }
        // The ring opens its slices even while a reload holds its taps back ([opens]), so a link under
        // it at large text keeps its line.
        if (v.rows.isNotEmpty()) Donut(v.slices, v.centerValue, v.centerLabel, chosen, { pick.key = it }, if (LocalStale.current) null else open, Modifier.align(Alignment.CenterHorizontally),
            openLabel = opens(chosen), opens = true)
        else EmptyText(stringResource(R.string.reports_no_spending))
    }, foot = {
        // An open category's transactions, whichever subcategory they're under.
        if (v.category != null) SecondaryButton(stringResource(R.string.chart_see_transactions), live { a.drill(DrillTarget(v.centerLabel, "category", v.category)) } ?: {},
            Modifier.fillMaxWidth().padding(bottom = 4.dp), icon = Icons.AutoMirrored.Outlined.ReceiptLong)
        HelpText(v.help)
    }) { row, divider ->
        BarRowView(row, 0, live { if (pickedRow(row.key) == true) open(row.key) else pick.key = row.key }, pickedRow(row.key), opens(row.key))
        if (divider) Hairline(start = 16.dp)
    }
    v.changes?.let { c ->
        card("categories:changes", c.rows, { it.key }, "diverging", fold = folds.of("categories:changes"), head = {
            PanelTitle(c.title, c.aside)
            if (c.rows.isEmpty()) EmptyText(stringResource(R.string.reports_matched_average))
        }, foot = if (c.rows.isEmpty()) null else ({ ChartLegend(c.legend) })) { row, divider ->
            DivergingRowView(row)
            if (divider) Hairline(start = 16.dp)
        }
    }
    // An open category's months, stacked by subcategory; a pinned one lists its own, each opening its transactions that month.
    v.months?.let { m ->
        val month = pick.month?.takeIf { !m.picked[it].isNullOrEmpty() }
        card("categories:months", month?.let(m.picked::get).orEmpty(), { it.key }, "figure", head = {
            PanelTitle(stringResource(R.string.report_chart_spending_by_month))
            ColumnChart(m.chart, m.legend, pin = pick)
            PointStepper(m.chart.keys, m.chart.titles, pick)
        }) { row, divider -> FigureRowView(row, row.drill?.let { t -> { a.drill(t) } }, divider) }
    }
}

/** Where an open group or category is: the list it was opened from, a tap back to it, then its own name. */
@Composable
private fun OpenPath(back: String, name: String, onBack: () -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f, fill = false).clip(RoundedCornerShape(8.dp)).clickable(role = Role.Button, onClick = onBack).padding(end = 6.dp, top = 2.dp, bottom = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, null, Modifier.size(20.dp), tint = ur.accent)
            Text(Money.own(back), color = ur.accent, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Text("/ ${Money.own(name)}", Modifier.weight(1f, fill = false), color = ur.text, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

private fun LazyListScope.payeeBody(v: PayeeView, a: ReportActions, query: String, onQuery: (String) -> Unit, payees: List<PayeeRow>, pick: ChartPick, folds: Folds) {
    tileRows("payees", v.tiles)
    panel("payees:map") {
        PanelTitle(v.title, v.aside)
        if (v.map.isNotEmpty()) {
            val stale = LocalStale.current
            val open: (app.urbudget.nativeapp.TreemapItem) -> Unit = { if (!stale) { pick.key = null; a.drill(DrillTarget(it.label, "payee", it.key)) } }
            val picked = v.map.firstOrNull { it.key == pick.key }
            Treemap(v.map, picked?.key, { pick.key = it?.key }, open)
            if (v.legend.size > 1) ChartLegend(v.legend, tiles = true)
            picked?.let { item -> PickedPayee(item, if (stale) null else ({ open(item) })) }
        } else EmptyText(stringResource(R.string.reports_no_payees))
        HelpText(v.help)
        v.more?.let { more ->
            Text("$more ↓", Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClick = a.showAllPayees).padding(vertical = 4.dp),
                color = ur.accent, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
        }
    }
    // A search lists everything it finds; the whole list folds.
    card("payees:all", payees, { it.key }, "payee", fold = if (query.isBlank()) folds.of("payees:all") else null, head = {
        PanelTitle(stringResource(R.string.reports_all_payees))
        SearchField(query, onQuery, stringResource(R.string.reports_find_payee))
        if (payees.isEmpty()) EmptyText(stringResource(R.string.reports_no_payees_match))
    }) { p, divider ->
        val click = live { a.drill(DrillTarget(p.label, "payee", p.name)) }
        Column {
            Row(Modifier.fillMaxWidth().then(if (click != null) Modifier.clickable(onClick = click) else Modifier).heightIn(min = 52.dp)
                .padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(p.label, color = ur.text, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(p.detail, Modifier.spokenAmounts(p.detail), color = ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular), maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
                Text(p.amountText, Modifier.padding(start = 10.dp).spokenAmounts(p.amountText), color = ur.text, style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
            }
            if (divider) Hairline(start = 16.dp)
        }
    }
}

private fun LazyListScope.overTimeBody(v: OverTimeView, a: ReportActions, folds: Folds, pick: ChartPick) {
    tileRows("trends", v.tiles)
    panel("trends:chart") {
        PanelTitle(stringResource(R.string.report_chart_spending_by_month))
        Segmented(listOf("groups" to stringResource(R.string.reports_by_group), "total" to stringResource(R.string.report_total)), if (v.byGroup) "groups" else "total", { a.setByGroup(it == "groups") })
        if (v.chart.empty) EmptyText(stringResource(R.string.reports_no_spending))
        else {
            ColumnChart(v.chart, v.legend, pin = pick)
            PointStepper(v.chart.keys, v.chart.titles, pick)
        }
    }
    if (v.chart.empty) return
    // A month's row pins it on the chart, as a tap on the chart does; again, it lets go.
    card("trends:months", v.rows, { it.key }, "month", fold = folds.of("trends:months"), head = { PanelTitle(stringResource(R.string.reports_by_month)) }) { row, divider ->
        val month = row.style != RowStyle.Total
        FigureRowView(row, if (month) ({ pick.month = row.key.takeUnless { pick.month == it } }) else null, divider,
            pinned = if (month) pick.month == row.key else null, split = v.splits[row.key])
    }
    // The pinned month's categories, largest first, each opening its transactions that month (as on the desktop). After the months, so a tap on one leaves it where it is.
    val month = pick.month?.takeIf { !v.monthCategories[it].isNullOrEmpty() }
    if (month != null) card("trends:categories", v.monthCategories[month].orEmpty(), { it.key }, "figure", fold = folds.of("trends:categories"), head = {
        PanelTitle(stringResource(R.string.reports_spending_by_category), pinnedTitle(v.chart.keys, v.chart.titles, month))
    }) { row, divider -> FigureRowView(row, row.drill?.let { t -> { a.drill(t) } }, divider) }
}

/** The payee picked on the map: its figures, and the way to its transactions. */
@Composable
private fun PickedPayee(item: app.urbudget.nativeapp.TreemapItem, open: (() -> Unit)?) {
    val palette = reportPalette()
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(fieldFill()).then(if (open != null) Modifier.clickable(onClick = open) else Modifier)
        .padding(horizontal = 12.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(10.dp).clip(RoundedCornerShape(2.dp)).background(palette.tile(palette.color(item.color))))
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(Money.own(item.label), Modifier.weight(1f), color = ur.text, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(item.valueText, Modifier.padding(start = 8.dp).spokenAmounts(item.valueText), color = ur.text, style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
            }
            Text("${item.detail} · ${item.more}", Modifier.spokenAmounts("${item.detail} · ${item.more}"), color = ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular), maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (open != null) Text(stringResource(R.string.chart_see_transactions), color = ur.accent, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold)
        }
        if (open != null) Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.padding(start = 4.dp).size(20.dp), tint = ur.accent)
    }
}

/** The month calendar: a tap picks a day and says what it spent; a second tap, or the link, opens it. */
@Composable
private fun HeatPanel(heat: HeatModel, drill: (DrillTarget) -> Unit) {
    var day by remember(heat) { mutableIntStateOf(-1) }
    OnTapAway { day = -1 }
    val stale = LocalStale.current
    val open = { i: Int -> if (!stale && heat.spent[i]) drill(DrillTarget(heat.titles[i], "day", heat.days[i], heat.days[i], heat.days[i])) }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(Modifier.fillMaxWidth().heightIn(min = 22.dp), verticalAlignment = Alignment.CenterVertically) {
            val said = if (day in heat.days.indices) stringResource(if (heat.spent[day]) R.string.reports_heat_spent else R.string.reports_heat_nothing, heat.titles[day], heat.amounts[day])
                else stringResource(R.string.reports_heat_help)
            Text(said, Modifier.weight(1f).spokenAmounts(said), color = if (day >= 0) ur.text else ur.muted, style = MaterialTheme.typography.bodySmall)
            if (day in heat.days.indices && heat.spent[day] && !stale) Text(stringResource(R.string.chart_see_transactions),
                Modifier.padding(start = 8.dp).clip(RoundedCornerShape(8.dp)).clickable { open(day) }.padding(4.dp),
                color = ur.accent, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold)
        }
        MonthCalendar(heat, day, { i -> if (i == day) open(i) else day = i })
        HeatLegend()
    }
}

private fun LazyListScope.calendarBody(v: CalendarView, a: ReportActions, folds: Folds) {
    tileRows("calendar", v.tiles)
    panel("calendar:heat") {
        PanelTitle(stringResource(R.string.reports_spending_by_day))
        if (v.heat != null) HeatPanel(v.heat, a.drill) else EmptyText(stringResource(R.string.reports_not_started))
    }
    panel("calendar:weekdays") {
        PanelTitle(stringResource(R.string.reports_by_weekday), stringResource(R.string.reports_average_spent))
        ColumnChart(v.weekdays, height = 200.dp)
    }
    card("calendar:biggest", v.biggest, { it.key }, "day", fold = folds.of("calendar:biggest"), head = {
        PanelTitle(stringResource(R.string.reports_biggest_days))
        if (v.biggest.isEmpty()) EmptyText(stringResource(R.string.reports_no_spending))
    }) { row, divider -> FigureRowView(row, row.drill?.let { t -> { a.drill(t) } }, divider) }
}

private fun LazyListScope.incomeExpenseBody(v: IncomeExpenseView, a: ReportActions, expanded: Set<String>, folds: Folds, pick: ChartPick) {
    tileRows("incomeExpense", v.tiles)
    item(key = "incomeExpense:help", contentType = "help") { HelpText(v.help, Modifier.padding(top = 12.dp, start = 4.dp, end = 4.dp)) }
    panel("incomeExpense:chart") {
        PanelTitle(stringResource(R.string.reports_income_spending_by_month))
        ColumnChart(v.chart, v.legend, pin = pick)
        PointStepper(v.chart.keys, v.chart.titles, pick)
    }
    panel("incomeExpense:rate") {
        PanelTitle(stringResource(R.string.report_budget_surplus_rate), stringResource(R.string.reports_surplus_share))
        LinesChart(v.rate, height = 200.dp, pin = pick)
    }
    panel("incomeExpense:cumulative") {
        PanelTitle(stringResource(R.string.report_cumulative_surplus), stringResource(R.string.reports_surplus_added_up))
        LinesChart(v.cumulative, height = 200.dp, pin = pick)
    }
    // As on iPhone, each section folds on its own: its sources or groups show six of nine or more,
    // its total and the surplus stay in view, and a group opened shows its categories under it.
    val rows = foldedSections("incomeExpense:table", v.table, folds) { r -> if (r.expand != null && r.expand in expanded) v.children[r.expand].orEmpty() else emptyList() }
    val after = nextStyles(rows)
    card("incomeExpense:table", rows, { it.key }, "figure",
        head = { PanelTitle(stringResource(R.string.reports_income_and_spending), stringResource(R.string.reports_select_group)) }) { row, divider ->
        val fold = row.expand?.takeIf { row.style == RowStyle.More }?.let(folds::of)
        if (fold != null) Column {
            FoldText(if (fold.open) stringResource(R.string.ibkr_show_fewer) else row.title, fold.toggle)
            if (divider) Hairline(start = 16.dp)
        } else FigureRowView(row, row.expand?.let { g -> { a.toggleExpand(g) } }, divider && row.style != RowStyle.Section, expanded = row.expand in expanded, next = after[row.key])
    }
    card("incomeExpense:months", v.months, { it.key }, "figure", fold = folds.of("incomeExpense:months"), head = { PanelTitle(stringResource(R.string.reports_by_month), stringResource(R.string.reports_surplus_each_month)) }) { row, divider -> FigureRowView(row, null, divider) }
}

private fun LazyListScope.incomeBody(v: IncomeView, a: ReportActions, pick: ChartPick, folds: Folds) {
    tileRows("income", v.tiles)
    // Only a source this view has is picked.
    val chosen = pick.key?.takeIf { k -> v.bars.any { it.key == k } || v.slices.any { it.key == k } }
    card("income:bars", v.bars, { it.key }, "bar", fold = folds.of("income:bars"), head = {
        PanelTitle(stringResource(R.string.reports_income_from))
        // One source is the whole of it: its row says so, without a full ring.
        if (v.slices.size > 1) Donut(v.slices, v.centerValue, stringResource(R.string.reports_positive_sources), chosen, { pick.key = it }, null, Modifier.align(Alignment.CenterHorizontally))
        else if (v.bars.isEmpty()) EmptyText(stringResource(R.string.reports_no_income))
    }, foot = v.chartHelp?.let { help -> { HelpText(help) } }) { row, divider ->
        BarRowView(row, 0, if (v.slices.size > 1) live { pick.key = if (chosen == row.key) null else row.key } else null, chosen?.let { it == row.key })
        if (divider) Hairline(start = 16.dp)
    }
    v.monthly?.let { chart ->
        panel("income:monthly") {
            PanelTitle(stringResource(R.string.reports_income_by_month))
            ColumnChart(chart, v.legend, pin = pick)
            PointStepper(chart.keys, chart.titles, pick)
        }
    }
    card("income:sources", v.sources, { it.key }, "figure", fold = folds.of("income:sources"), head = { PanelTitle(stringResource(R.string.reports_sources)) }, foot = v.sourcesHelp?.let { help -> { HelpText(help) } }) { row, divider ->
        FigureRowView(row, row.drill?.let { t -> { a.drill(t) } }, divider)
    }
}

private fun LazyListScope.cashFlowBody(v: CashFlowView, folds: Folds, pick: ChartPick) {
    tileRows("cashflow", v.tiles)
    panel("cashflow:chart") {
        PanelTitle(stringResource(R.string.reports_money_in_out_by_month))
        ColumnChart(v.chart, v.legend, pin = pick)
        PointStepper(v.chart.keys, v.chart.titles, pick)
        HelpText(v.help)
    }
    panel("cashflow:running") {
        PanelTitle(stringResource(R.string.report_running_total), stringResource(R.string.reports_net_flow_added_up))
        LinesChart(v.running, height = 200.dp, pin = pick)
    }
    card("cashflow:months", v.months, { it.key }, "figure", fold = folds.of("cashflow:months"), head = { PanelTitle(stringResource(R.string.reports_by_month), stringResource(R.string.reports_net_flow_each_month)) }) { row, divider -> FigureRowView(row, null, divider) }
}

private fun LazyListScope.netWorthBody(v: NetWorthView, folds: Folds, pick: ChartPick) {
    tileRows("networth", v.tiles)
    panel("networth:chart") {
        PanelTitle(stringResource(R.string.reports_assets_debts_net_worth))
        ColumnChart(v.chart, v.legend, pin = pick)
        PointStepper(v.chart.keys, v.chart.titles, pick)
    }
    panel("networth:change") {
        PanelTitle(stringResource(R.string.reports_change_each_month))
        ColumnChart(v.change, v.changeLegend, height = 200.dp, pin = pick)
    }
    // What the report opens, as rows of one card: the investments' performance, and a pinned month's balance sheet.
    val links = listOfNotNull(v.performance?.let { FigureRow("performance", Words[R.string.inspect_view_performance], subtitle = performanceLine(it)) },
        pick.month?.let { FigureRow("statement", Words[R.string.inspect_statement], subtitle = reportMonthName(it)) })
    card("networth:links", links, { it.key }, "link") { row, divider ->
        FigureRowView(row, if (row.key == "performance") ({ pick.performance = true }) else ({ pick.statement = true }), divider)
    }
    val month = pick.month?.takeIf { it in v.monthRows }
    val order = folds.choice("networth:order", listOf(RowOrder.LISTED, RowOrder.VALUE, RowOrder.CHANGE, RowOrder.NAME), RowOrder.LISTED)
    val rows = orderedRows(month?.let { v.monthRows[it] } ?: v.accounts, order.value)
    card("networth:accounts", rows, { it.key }, "figure", fold = folds.of("networth:accounts"),
        head = { SortedTitle(stringResource(R.string.reports_by_account), pinnedTitle(v.chart.keys, v.chart.titles, month) ?: v.dates, accountOrders(), order, nameDefault = false) }) { row, divider ->
        FigureRowView(row, null, divider)
    }
}

/** What the investments did, on the row that opens their performance: the gain and the return. */
private fun performanceLine(p: PerformanceView): String? =
    Money.joined(listOfNotNull(p.tiles.getOrNull(1)?.let { it.label + " " + it.value }, p.tiles.getOrNull(2)?.value)).ifEmpty { null }

/**
 * The Balance sheet: net worth across the page, what's owned and owed under it, the statement (by
 * asset class or by account, in the order chosen), how the investments changed, with their
 * performance a tap away, and the cash, each a card of its own.
 */
internal fun LazyListScope.balanceSheetBody(v: BalanceSheetView, folds: Folds, pick: ChartPick) {
    tileRows("balance", v.tiles, lead = true)
    var visible = true
    val grouping = folds.of("balance:account")
    val order = folds.choice("balance:order", listOf(RowOrder.LISTED, RowOrder.VALUE, RowOrder.CHANGE, RowOrder.NAME), RowOrder.LISTED)
    val statement = shownRows(orderedRows(if (grouping.open) v.byAccount else v.statement, order.value)) { folds.of(it).open }.filter { row ->
        if (row.style == RowStyle.Group) visible = folds.of(row.key).open
        when (row.style) {
            RowStyle.Child, RowStyle.More -> visible
            else -> true
        }
    }
    // A section's "Show all" is one of its rows, on the line that joins them to it.
    val after = nextStyles(statement).mapValues { (_, style) -> if (style == RowStyle.More) RowStyle.Child else style }
    card("balance:statement", statement, { it.key }, "figure", head = {
        // Listed in the statement's own order, the sort says only that it sorts: the switch under it names the grouping.
        SortedTitle(stringResource(R.string.reports_statement), v.dates, if (grouping.open) accountOrders() else listOf(
            RowOrder.LISTED to stringResource(R.string.inspect_asset_class), RowOrder.VALUE to stringResource(R.string.ibkr_value),
            RowOrder.CHANGE to stringResource(R.string.report_change), RowOrder.NAME to stringResource(R.string.name_label)), order, nameDefault = false)
        Segmented(listOf("kind" to stringResource(R.string.reports_by_kind), "account" to stringResource(R.string.reports_by_account)),
            if (grouping.open) "account" else "kind", { if ((it == "account") != grouping.open) grouping.toggle() })
    },
        foot = { HelpText(v.help) }) { row, divider ->
        val fold = row.expand?.takeIf { row.style == RowStyle.More }?.let(folds::of)
        if (fold != null) Column(Modifier.childGuide(ur.borderStrong, last = after[row.key] != RowStyle.Child)) {
            FoldText(if (fold.open) stringResource(R.string.ibkr_show_fewer) else row.title, fold.toggle, start = ChildIndent)
            if (divider) Hairline(start = 16.dp)
        } else if (row.style == RowStyle.Group) {
            val group = folds.of(row.key)
            FigureRowView(row.copy(expand = row.key), group.toggle, divider, group.open, after[row.key], bar = v.bars[row.key])
        } else {
            val id = row.security
            val loan = v.loans[row.key]
            FigureRowView(row, id?.takeIf { it in v.securities }?.let { { pick.account = row.positionAccount; pick.security = it } } ?: loan?.let { { pick.loan = it } },
                divider && row.style != RowStyle.Section, next = after[row.key])
        }
    }
    // How the investments changed: start, money put in, gain and value, what the figures can't say under them, then
    // the way to their performance, which gives the return.
    if (v.performance != null && v.change.isNotEmpty()) {
        val rate = v.performance.tiles.getOrNull(2)?.let { it.label + " " + it.value }
        val rows = v.change + listOfNotNull(v.changeNote?.let { FigureRow("change:note", it, style = RowStyle.Note) }) +
            FigureRow("performance", Words[R.string.inspect_view_performance], subtitle = rate)
        card("balance:change", rows, { it.key }, "figure", head = { FigureTitle(stringResource(R.string.inspect_investment_change), v.changeTotal) }) { row, divider ->
            FigureRowView(row, if (row.key == "performance") ({ pick.performance = true }) else null, divider)
        }
    } else if (v.performance != null) linkCard("balance:performance", Words[R.string.inspect_view_performance], performanceLine(v.performance)) { pick.performance = true }
    // The cash on hand, part by part, and how long the budget's would last.
    if (v.cash.rows.isNotEmpty()) card("balance:cash", v.cash.rows, { it.key }, "figure", head = { FigureTitle(stringResource(R.string.ibkr_cash), v.cash.total) },
        foot = v.cash.note?.let { note -> { HelpText(note) } }) { row, divider ->
        FigureRowView(row, null, divider)
    }
}

/** A card's title with its figure at the line's end, as a section of Accounts has its total. */
@Composable
internal fun FigureTitle(title: String, figure: String) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), color = ur.text, style = MaterialTheme.typography.titleMedium)
        Text(figure, Modifier.padding(start = 12.dp).spokenAmounts(figure), color = ur.text, style = MaterialTheme.typography.titleMedium.merge(Tabular), fontWeight = FontWeight.Bold, maxLines = 1)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AccountChips(chips: List<AccountChip>, toggle: (String) -> Unit) {
    val palette = reportPalette()
    val stale = LocalStale.current
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        chips.forEach { chip ->
            val on = chip.slot != null
            val shape = RoundedCornerShape(17.dp)
            Row(Modifier.heightIn(min = 34.dp).clip(shape).background(if (on) ur.accentSoft else ur.surface2)
                .border(1.dp, if (on) ur.accent.copy(alpha = .35f) else ur.border, shape)
                .clickable(enabled = chip.enabled && !stale) { toggle(chip.id) }.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(10.dp).clip(RoundedCornerShape(2.dp)).background(if (on) palette.color(chip.slot) else Color.Transparent)
                    .border(1.dp, if (on) Color.Transparent else ur.borderStrong, RoundedCornerShape(2.dp)))
                Spacer(Modifier.width(7.dp))
                Text(chip.name, color = if (chip.enabled) ur.text2 else ur.muted, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

private fun LazyListScope.balancesBody(v: BalancesView, a: ReportActions, folds: Folds, pick: ChartPick) {
    tileRows("balances", v.tiles)
    panel("balances:chart") {
        PanelTitle(stringResource(R.string.reports_balances_month_end))
        AccountChips(v.chips, a.toggleChart)
        if (v.chart != null) {
            LinesChart(v.chart, height = 260.dp, pin = pick)
            PointStepper(v.chart.keys, v.chart.titles, pick)
            ChartLegend(v.legend)
        } else EmptyText(stringResource(R.string.reports_choose_accounts))
    }
    card("balances:accounts", v.rows, { it.key }, "figure", fold = folds.of("balances:accounts"), head = { PanelTitle(stringResource(R.string.reports_all_accounts)) }, foot = { HelpText(stringResource(R.string.reports_balances_help)) }) { row, divider ->
        FigureRowView(row, null, divider)
    }
}

private fun LazyListScope.ageBody(v: AgeView, folds: Folds, pick: ChartPick) {
    tileRows("age", v.tiles)
    card("age:months", v.rows, { it.key }, "figure", fold = folds.of("age:months"), head = {
        PanelTitle(stringResource(R.string.reports_cash_age_month_end))
        LinesChart(v.chart, pin = pick)
        PointStepper(v.chart.keys, v.chart.titles, pick)
        HelpText(stringResource(R.string.reports_cash_age_help))
    }) { row, divider ->
        // A month's row pins it on the chart, as a tap on the chart does; again, it lets go.
        FigureRowView(row, { pick.month = row.key.takeUnless { pick.month == it } }, divider, pinned = pick.month == row.key)
    }
}

/** The notes under an investment report, each a notice of its own; one about accounts nothing fills offers the way to set one up. */
private fun LazyListScope.reportNotes(key: String, notes: List<ReportNote>, a: ReportActions) {
    // One card of notes, each on a line of its own, rather than a stack of cards that outweighs the report.
    itemsIndexed(notes, key = { _, note -> "$key:note:${note.key}" }, contentType = { _, _ -> "note" }) { i, note ->
        val setUp = note.setUp?.let { account -> a.setUpHoldings?.let { open -> { open(account) } } }
        CardPart(top = i == 0, bottom = i == notes.lastIndex, reportItem()) {
            Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 12.dp, top = 12.dp, bottom = if (setUp != null) 4.dp else 12.dp)) {
                Icon(Icons.Outlined.Info, null, Modifier.padding(top = 2.dp).size(18.dp), tint = ur.accent)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(note.text, Modifier.spokenAmounts(note.text), style = MaterialTheme.typography.bodyMedium, color = ur.text2)
                    if (setUp != null) TextButton(live(setUp) ?: {}, contentPadding = PaddingValues(horizontal = 0.dp, vertical = 8.dp), enabled = !LocalStale.current) {
                        Text(stringResource(R.string.holdings_set_up), color = ur.accent, fontWeight = FontWeight.Bold)
                    }
                }
            }
            if (i < notes.lastIndex) Hairline(start = 46.dp)
        }
    }
}

private fun LazyListScope.performanceBody(v: PerformanceView, a: ReportActions, folds: Folds, pick: ChartPick) {
    tileRows("performance", v.tiles)
    panel("performance:value") {
        val measureKey = if (pick.measure == "rate" && v.returns == null) "value" else pick.measure
        Segmented(listOfNotNull("value" to stringResource(R.string.ibkr_value), "gain" to stringResource(R.string.ibkr_gain),
            if (v.returns != null) "rate" to stringResource(R.string.ibkr_return) else null), measureKey, { pick.measure = it })
        // Value, gain and return are different units: one plot gives way to the other rather than morphing into it. The month stays.
        Crossfade(measureKey, Modifier.animateContentSize(tween(160)), tween(140), label = "measure") { measure ->
            val series = if (measure == "rate") v.returns else v.cumulative
            if (measure == "value" || series == null) ColumnChart(v.value, v.valueLegend, pin = pick)
            else Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                HelpText(stringResource(R.string.inspect_cumulative))
                LinesChart(series, pin = pick)
            }
        }
        PointStepper(v.value.keys, v.value.titles, pick)
        v.gains?.let { chart ->
            Disclosure(stringResource(R.string.reports_gain_each_month), folds.of("performance:gain")) { ColumnChart(chart, height = 200.dp, pin = pick) }
        }
    }
    val month = pick.month?.takeIf { it in v.monthRows }
    val order = folds.choice("performance:order", listOf(RowOrder.LISTED, RowOrder.VALUE, RowOrder.GAIN, RowOrder.RATE, RowOrder.NAME), RowOrder.LISTED)
    val rows = orderedHoldings(month?.let { v.monthRows[it] } ?: v.accounts, order.value)
    card("performance:accounts", rows, { it.key }, "holding", fold = folds.of("performance:accounts"),
        head = { SortedTitle(stringResource(R.string.reports_by_account), pinnedTitle(v.value.keys, v.value.titles, month), listOf(
            RowOrder.LISTED to stringResource(R.string.account_label), RowOrder.VALUE to stringResource(R.string.ibkr_value), RowOrder.GAIN to stringResource(R.string.ibkr_gain),
            RowOrder.RATE to stringResource(R.string.ibkr_return), RowOrder.NAME to stringResource(R.string.name_label)), order, nameDefault = false) }) { row, divider ->
        HoldingRow(row, divider, grow = false, Modifier, onClick = live(row.open?.let { account -> a.openHoldings?.let { open -> { open(account) } } }))
    }
    v.deposits?.let { depositsPart(it, a, folds) }
    reportNotes("performance", v.notes, a)
}

private fun LazyListScope.allocationBody(v: AllocationView, a: ReportActions, pick: ChartPick, folds: Folds) {
    tileRows("allocation", v.tiles)
    // Only a part this grouping has is picked; its holdings are the rows keyed as its slice is.
    val selected = pick.key?.takeIf { k -> v.bars.any { it.key == k } }
    val order = folds.choice("allocation:order", listOf(RowOrder.VALUE, RowOrder.GAIN, RowOrder.RATE, RowOrder.NAME), RowOrder.VALUE)
    val matches = orderedHoldings(v.holdingsIn(selected), order.value)
    card("allocation:parts", v.bars, { it.key }, "bar", fold = folds.of("allocation:parts"), head = {
        PanelTitle(stringResource(R.string.ibkr_holdings_title), v.asOf)
        Segmented(listOfNotNull("kind" to stringResource(R.string.reports_by_kind), if (v.hasType) "type" to stringResource(R.string.reports_by_security_type) else null, "account" to stringResource(R.string.reports_by_account),
            "currency" to stringResource(R.string.reports_by_currency)), v.by, a.setBy)
        // One part is the whole of it: its row says so, without a full ring.
        if (v.slices.size > 1) Donut(v.slices, v.centerValue, v.centerLabel, selected, { pick.key = it }, null, Modifier.align(Alignment.CenterHorizontally), fixedCenter = true)
    }, foot = { HelpText(stringResource(R.string.reports_todays_holdings)) }) { row, divider ->
        BarRowView(row.copy(note = v.ofParent[row.key] ?: row.note), 0, live { pick.key = if (selected == row.key) null else row.key }, selected?.let { it == row.key })
        if (divider) Hairline(start = 16.dp)
    }
    if (selected != null) panel("allocation:selection") {
        TextButton({ pick.key = null }) { Text(stringResource(R.string.inspect_all_holdings) + " · " + countText(R.plurals.ibkr_holdings, matches.size)) }
    }
    if (matches.isNotEmpty()) card("allocation:holdings", matches, { it.key }, "holding", fold = folds.of("allocation:holdings"), head = {
        SortedTitle(stringResource(if (order.value == RowOrder.VALUE) R.string.reports_largest_holdings else R.string.ibkr_holdings_title),
            if (selected == null) v.holdingsAside else null, listOf(RowOrder.VALUE to stringResource(R.string.ibkr_value), RowOrder.GAIN to stringResource(R.string.ibkr_gain),
                RowOrder.RATE to stringResource(R.string.report_return_on_cost), RowOrder.NAME to stringResource(R.string.ibkr_holding)), order)
        if (selected == null) v.onCost?.let { HelpText(it) }
    }) { row, divider -> HoldingRow(row, divider, grow = false, Modifier, onClick = live { pick.security = row.key.substringAfter(":") }) }
    if (v.prices.isNotEmpty()) card("allocation:prices", v.prices, { it.key }, "figure", fold = folds.of("allocation:prices"), head = { PanelTitle(stringResource(R.string.holdings_prices_from)) }) { row, divider ->
        FigureRowView(row, null, divider)
    }
    v.deposits?.let { depositsPart(it, a, folds) }
    val ledger = v.notes.firstOrNull { it.key == "ledger" }
    val differences = v.notes.filter { it.key.startsWith("ledger:") }
    if (ledger != null) panel("allocation:ledger") {
        if (differences.isEmpty()) HelpText(ledger.text)
        else Disclosure(ledger.text, folds.of("allocation:ledger")) { differences.forEach { HelpText(it.text) } }
    }
    reportNotes("allocation", v.notes.filterNot { it.key == "ledger" || it.key.startsWith("ledger:") }, a)
}

private fun LazyListScope.investIncomeBody(v: InvestIncomeView, a: ReportActions, folds: Folds, pick: ChartPick) {
    tileRows("investIncome", v.tiles)
    v.chart?.let { chart ->
        panel("investIncome:months") {
            PanelTitle(stringResource(R.string.reports_by_month))
            ColumnChart(chart, v.legend, pin = pick)
            PointStepper(chart.keys, chart.titles, pick)
        }
    }
    // A pinned month with nothing in it keeps the card, saying so, so the page doesn't jump as the pin steps past it.
    val month = pick.month?.takeIf { m -> v.chart?.keys?.contains(m) == true }
    val lines = month?.let { v.monthRows[it].orEmpty() } ?: v.lines
    if (lines.isNotEmpty() || month != null) card("investIncome:lines", lines, { it.key }, "figure", head = {
        PanelTitle(stringResource(R.string.ibkr_income_costs), v.chart?.let { pinnedTitle(it.keys, it.titles, month) } ?: v.dates)
        if (lines.isEmpty()) EmptyText(stringResource(R.string.chart_nothing))
    }) { row, divider ->
        FigureRowView(row, null, divider)
    }
    if (v.accounts.isNotEmpty()) {
        val after = nextStyles(v.accounts)
        card("investIncome:accounts", v.accounts, { it.key }, "figure", fold = folds.of("investIncome:accounts"), head = { PanelTitle(stringResource(R.string.reports_by_account)) }) { row, divider ->
            FigureRowView(row, null, divider, next = after[row.key])
        }
    }
    if (v.holdings.isNotEmpty()) card("investIncome:holdings", v.holdings, { it.key }, "figure", fold = folds.of("investIncome:holdings"),
        head = { PanelTitle(stringResource(R.string.reports_by_holding), v.dates) }) { row, divider ->
            val key = row.key.substringAfter(":")
            if (key in v.securities) FigureRowView(row, { pick.security = key }, divider)
            else FigureRowView(row.copy(subtitle = listOfNotNull(row.subtitle, stringResource(R.string.inspect_not_among_current_holdings)).joinToString(" · ")), null, divider)
        }
    v.deposits?.let { depositsPart(it, a, folds) }
    reportNotes("investIncome", v.notes, a)
}

@Composable
private fun ForecastRowView(row: ForecastRow, divider: Boolean, opens: Boolean = false) {
    Column {
        Row(Modifier.fillMaxWidth().heightIn(min = 54.dp).padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                // Two lines, as the detail under it: a planned loan payment's title says so after the loan's name.
                Text(Money.own(row.title), color = ur.text, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(row.detail, Modifier.spokenAmounts(row.detail), color = ur.muted, style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                // Money already due keeps its original date; the row is dated the day it's counted on.
                row.due?.let { Text(it, color = ur.warning, style = MaterialTheme.typography.bodySmall, maxLines = 1) }
            }
            Column(Modifier.padding(start = 10.dp), horizontalAlignment = Alignment.End) {
                Text(row.amount, Modifier.spokenAmounts(row.amount), color = if (row.amountPositive) ur.positive else ur.text, style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
                Text(row.balance, Modifier.spokenAmounts(row.balance), color = if (row.balanceNegative) ur.negative else ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular), maxLines = 1)
            }
            // A row that opens something else (a loan's plan) says so, as other report rows that open do.
            if (opens) Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.padding(start = 4.dp).size(20.dp), tint = ur.muted)
        }
        if (divider) Hairline(start = 16.dp)
    }
}

/** A line of Due now (B02): what it is and since when, the amount, and where the line counts it. */
@Composable
private fun DueNowRowView(row: ForecastDueRow, divider: Boolean) {
    Column {
        Row(Modifier.fillMaxWidth().heightIn(min = 54.dp).padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                // Two lines, as the rows coming up under it: a long payee reads the same in both lists.
                Text(Money.own(row.title), color = ur.text, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(row.due, color = ur.warning, style = MaterialTheme.typography.bodySmall, maxLines = 1)
                Text(row.counted, Modifier.spokenAmounts(row.counted), color = ur.muted, style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            Text(row.amount, Modifier.padding(start = 10.dp).spokenAmounts(row.amount), color = if (row.amountPositive) ur.positive else ur.text,
                style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
        }
        if (divider) Hairline(start = 16.dp)
    }
}

/** The forecast's body: what's known ahead, the line with everyday spending, what's due now, and what's coming up. */
internal fun LazyListScope.forecastBody(
    v: ForecastView?, ahead: Int, setAhead: (Int) -> Unit, error: String?, retry: () -> Unit, editEveryday: () -> Unit, useSuggested: () -> Unit,
    editIncome: () -> Unit, eventsOpen: Boolean, pick: ChartPick, toggleEvents: () -> Unit,
) {
    if (v != null) tileRows("forecast", v.tiles)
    panel("forecast:chart") {
        PanelTitle(stringResource(R.string.reports_balance_ahead))
        Segmented(listOf(3, 6, 12).map { it.toString() to countText(R.plurals.report_months_option, it) }, ahead.toString(), { setAhead(it.toInt()) })
        when {
            v != null -> {
                LinesChart(v.chart, v.legend, height = 260.dp, pin = pick)
                PointStepper(v.chart.keys, v.chart.titles, pick)
                AssumedAmount(stringResource(R.string.reports_everyday_a_month), v.everydayText, stringResource(R.string.reports_change_everyday), editEveryday.takeIf { v.wholeBudget }, "forecast-everyday")
                v.suggestion?.let { TextButton(useSuggested) { Text(it, Modifier.spokenAmounts(it), color = ur.accent, fontWeight = FontWeight.SemiBold) } }
                if (v.help.isNotEmpty()) HelpText(v.help)
                AssumedAmount(stringResource(R.string.reports_income_a_month), v.incomeText, stringResource(R.string.reports_change_income), editIncome.takeIf { v.wholeBudget }, "forecast-income")
                if (v.incomeHelp.isNotEmpty()) HelpText(v.incomeHelp)
                if (!v.wholeBudget) HelpText(stringResource(R.string.reports_whole_budget_only))
            }
            error != null -> {
                FormError(error)
                TextButton(retry) { Text(stringResource(R.string.reports_retry_forecast), color = ur.accent, fontWeight = FontWeight.Bold) }
            }
            else -> DelayedSpinner(Modifier.fillMaxWidth().height(120.dp))
        }
    }
    // Due now and not entered (B02): counted once on the first future day, never backdated into today.
    if (v != null && (v.dueNow.isNotEmpty() || v.incomplete != null)) card("forecast:due", v.dueNow, { it.key }, "due", head = {
        PanelTitle(stringResource(R.string.forecast_due_now), stringResource(R.string.forecast_due_now_detail))
        v.incomplete?.let { HelpText(it) }
    }) { row, divider -> DueNowRowView(row, divider) }
    val events = v?.rows.orEmpty().filter { row -> pick.month == null || row.key.substringAfter(":").substringBefore(":") == pick.month }
    if (v != null) card("forecast:events", events, { it.key }, "event", fold = Fold(eventsOpen, toggleEvents), head = {
        PanelTitle(stringResource(R.string.reports_coming_up), pinnedTitle(v.chart.keys, v.chart.titles, pick.month) ?: v.count)
        v.missing.forEach { Notice(it) }
        if (events.isEmpty()) {
            EmptyText(stringResource(R.string.reports_nothing_ahead))
            if (pick.month == null) HelpText(stringResource(R.string.reports_schedule_more))
        }
    }, foot = { HelpText(v.footnote) }) { row, divider ->
        // A row pins its day on the line, and again lets it go; the pinned day's rows are the only ones shown.
        val date = row.key.substringAfter(":").substringBefore(":")
        val pinned = pick.month == date
        val wash by animateColorAsState(if (pinned) ur.accentSoft else Color.Transparent, tween(110), label = "pinned event")
        // A planned loan payment opens its loan's payoff plan instead (brief 06).
        val loans = LocalLoanActions.current
        val loan = row.loanAccountId?.let { id -> loans?.find?.invoke(id) }
        val opens = loan?.let { a -> loans?.setup?.let { { it(a) } } ?: { loans!!.plan(a) } }
        Box(Modifier.background(wash).clickable(role = Role.Button, onClickLabel = stringResource(when {
            opens != null -> R.string.payoff_open_plan
            pinned -> R.string.inspect_whole_range
            else -> R.string.common_show
        })) {
            if (opens != null) opens() else pick.month = date.takeUnless { pinned }
        }.semantics { selected = pinned }) { ForecastRowView(row, divider, opens = opens != null) }
    }
}

/** An amount the forecast assumes, with Change; without [edit] (some accounts only), shown alone. */
@Composable
private fun AssumedAmount(label: String, amount: String, changeLabel: String, edit: (() -> Unit)?, tag: String) {
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(fieldFill())
        .then(if (edit != null) Modifier.clickable(onClickLabel = changeLabel, onClick = edit) else Modifier)
        .testTag(tag).padding(horizontal = 14.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(label, color = ur.muted, style = MaterialTheme.typography.bodySmall)
            Text(amount, Modifier.spokenAmounts(amount), color = ur.text, style = MaterialTheme.typography.titleMedium.merge(Tabular))
        }
        if (edit != null) Text(stringResource(R.string.common_change), color = ur.accent, fontWeight = FontWeight.SemiBold)
    }
}

// ---------- Sheets ----------

/**
 * The periods a report can cover: a month, quarter or year, which the arrows on the page step
 * through; a run of months; all dates; a month to go to ([onMonth]); or a custom range ([onCustom]).
 */
@Composable
internal fun PeriodSheet(range: MonthRange, earliest: String, onPick: (MonthRange) -> Unit, onMonth: () -> Unit, onCustom: () -> Unit, onDismiss: () -> Unit) {
    val now = remember { YearMonth.now() }
    val today = now.toString()
    val kind = periodKind(range)
    val anchor = periodAnchor(range, today)
    @Composable
    fun choice(label: String, on: Boolean, divider: Boolean, make: () -> MonthRange) =
        ListRow(label, Modifier.semantics { selected = on }, onClick = { onPick(make()) }, chevron = false, divider = divider,
            trailing = if (on) ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null)
    FormDialog(stringResource(R.string.period_title), onDismiss) {
        ListCard {
            choice(stringResource(R.string.period_month), kind == PeriodKind.Month, true) { period(PeriodKind.Month, anchor, today) }
            choice(stringResource(R.string.period_quarter), kind == PeriodKind.Quarter, true) { period(PeriodKind.Quarter, anchor, today) }
            choice(stringResource(R.string.period_year), kind == PeriodKind.Year, false) { period(PeriodKind.Year, anchor, today) }
        }
        HelpText(stringResource(R.string.period_arrows_help), Modifier.padding(horizontal = 4.dp))
        ListCard {
            choice(stringResource(R.string.period_3_months), kind == PeriodKind.Months(3), true) { period(PeriodKind.Months(3), anchor, today) }
            choice(stringResource(R.string.period_6_months), kind == PeriodKind.Months(6), true) { period(PeriodKind.Months(6), anchor, today) }
            choice(stringResource(R.string.period_12_months), kind == PeriodKind.Months(12), true) { period(PeriodKind.Months(12), anchor, today) }
            choice(stringResource(R.string.range_all_dates), kind == PeriodKind.All, false) { allDates(now, earliest) }
        }
        ListCard {
            ListRow(stringResource(R.string.period_go_to_month), onClick = onMonth, divider = true)
            ListRow(stringResource(R.string.period_custom), onClick = onCustom)
        }
    }
}

/** A custom range of whole months; the other periods are in the period's sheet. */
@Composable
internal fun RangeSheet(range: MonthRange, earliest: String, onPick: (MonthRange) -> Unit, onDismiss: () -> Unit) {
    val now = remember { YearMonth.now() }
    var from by remember { mutableStateOf(range.from.ifEmpty { earliest }) }
    var to by remember { mutableStateOf(range.to.ifEmpty { now.toString() }) }
    FormDialog(stringResource(R.string.range_custom), onDismiss, confirm = stringResource(R.string.common_apply), onConfirm = { onPick(customRange(from, to)) }) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            // From after To moves To with it; To's sheet starts at From (Request 65).
            Box(Modifier.weight(1f)) { MonthField(from, { from = it; to = customTo(it, to) }, stringResource(R.string.date_from)) }
            Box(Modifier.weight(1f)) { MonthField(to, { to = it }, stringResource(R.string.date_to), customToLimits(from)) }
        }
        HelpText(stringResource(R.string.reports_range_help))
    }
}

/** A grouped checklist: an empty selection means all, the empty id alone means none. */
@Composable
internal fun MultiFilterSheet(title: String, groups: List<FilterGroup>, selected: Set<String>, onChange: (Set<String>) -> Unit, onDismiss: () -> Unit) {
    var query by remember { mutableStateOf("") }
    val shown = remember(groups, query) {
        val q = query.trim().lowercase()
        if (q.isEmpty()) groups else groups.map { g -> g.copy(items = g.items.filter { it.label.lowercase().contains(q) }) }.filter { it.items.isNotEmpty() }
    }
    val height = screenHeight()
    UrSheet(onDismiss) {
        SheetHeader(title, onDismiss, null, null)
        Row(Modifier.fillMaxWidth().padding(horizontal = Gutter), verticalAlignment = Alignment.CenterVertically) {
            SearchField(query, { query = it }, stringResource(R.string.search_named, title.lowercase()), Modifier.weight(1f))
            TextButton({ onChange(emptySet()) }) { Text(stringResource(R.string.view_all), color = ur.accent, fontWeight = FontWeight.SemiBold) }
            TextButton({ onChange(setOf("")) }) { Text(stringResource(R.string.filter_none), color = ur.accent, fontWeight = FontWeight.SemiBold) }
        }
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = height * .62f), contentPadding = PaddingValues(start = 10.dp, end = 16.dp, top = 6.dp, bottom = 28.dp)) {
            shown.forEach { g ->
                item(key = "g:${g.name}", contentType = "group") {
                    val ids = g.items.map { it.id }
                    val every = ids.all { filterIsOn(selected, it) }
                    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).clickable { onChange(filterToggle(groups, selected, ids, !every)) }.padding(vertical = 2.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(every, { onChange(filterToggle(groups, selected, ids, it)) }, colors = CheckboxDefaults.colors(checkedColor = ur.accent))
                        Text(g.name, color = ur.text, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Bold)
                    }
                }
                items(g.items, key = { "i:${g.name}:${it.id}" }, contentType = { "item" }) { item ->
                    Box(Modifier.padding(start = 24.dp)) { CheckRow(item.label, filterIsOn(selected, item.id), { onChange(filterToggle(groups, selected, listOf(item.id), it)) }) }
                }
            }
            if (shown.isEmpty()) item(key = "none") { Text(stringResource(R.string.nothing_matches), Modifier.padding(16.dp), color = ur.muted) }
        }
    }
}

/** A transaction behind a figure: payee, date · account · category, and its amount. */
@Composable
internal fun DrillLineRow(line: DrillLine, onClick: () -> Unit) {
    Column {
        Row(Modifier.fillMaxWidth().clickable(onClick = onClick).heightIn(min = 56.dp).padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(Money.own(line.payee), color = ur.text, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(line.detail, color = ur.muted, style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            Text(line.amount, Modifier.padding(start = 10.dp).spokenAmounts(line.amount), color = if (line.positive) ur.positive else ur.text,
                style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
        }
        Hairline()
    }
}

/**
 * A Balance sheet loan row's actions (brief 06, 08's open item; Wealth.tsx's "Open in register"):
 * its register, the loan's details and payoff, and recording a payment, as its register's header has.
 */
@Composable
private fun LoanRowActions(accountId: String, openRegister: ((String) -> Unit)?, close: () -> Unit) {
    val loans = LocalLoanActions.current
    // The account as the open budget has it now; one gone since closes the menu.
    val account = loans?.find?.invoke(accountId)
    if (account == null && openRegister == null) return LaunchedEffect(Unit) { close() }
    val open = !(account?.optBoolean("archived") ?: true)
    FormDialog(account?.text("name") ?: stringResource(R.string.payoff_open_register), close, onConfirm = null) {
        ListCard {
            if (openRegister != null) ListRow(stringResource(R.string.payoff_open_register), icon = Icons.AutoMirrored.Outlined.ReceiptLong, divider = account != null,
                onClick = { close(); openRegister(accountId) })
            if (loans != null && account != null) {
                // Without details, each opens the account form at them (App's LoanActions). Named as the
                // register header's button that opens the same planner.
                ListRow(stringResource(R.string.loan_planner), icon = RisingChart, divider = open,
                    onClick = { close(); loans.plan(account) })
                if (open) ListRow(stringResource(R.string.loan_record_payment), icon = Icons.Outlined.Payments, onClick = { close(); loans.record(account) })
            }
        }
    }
}
