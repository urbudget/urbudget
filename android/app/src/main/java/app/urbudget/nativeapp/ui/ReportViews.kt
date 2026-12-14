package app.urbudget.nativeapp.ui

import androidx.compose.ui.unit.IntOffset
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
import androidx.compose.material.icons.outlined.KeyboardArrowDown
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
import app.urbudget.nativeapp.BalancesView
import app.urbudget.nativeapp.CalendarView
import app.urbudget.nativeapp.CashFlowView
import app.urbudget.nativeapp.CategoryView
import app.urbudget.nativeapp.DrillLine
import app.urbudget.nativeapp.DrillTarget
import app.urbudget.nativeapp.FigureRow
import app.urbudget.nativeapp.FilterGroup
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
import app.urbudget.nativeapp.RangePreset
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
import app.urbudget.nativeapp.filterIsOn
import app.urbudget.nativeapp.filterToggle
import app.urbudget.nativeapp.FOLD_ROWS
import app.urbudget.nativeapp.foldRows
import app.urbudget.nativeapp.shownRows
import app.urbudget.nativeapp.folds
import app.urbudget.nativeapp.rangeFor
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
)

/**
 * What's picked on a report's chart (a slice, a tile), shared by the chart and the list under it, so
 * picking either marks both. A report starts with nothing picked, and again whenever its figures change.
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

    companion object {
        val Saver = listSaver<ChartPick, String>(
            save = { listOf(it.key.orEmpty(), it.month.orEmpty(), it.measure, it.security.orEmpty(), it.performance.toString(), it.account.orEmpty(), it.statement.toString()) },
            restore = { saved -> ChartPick().apply {
                key = saved[0].ifEmpty { null }
                month = saved[1].ifEmpty { null }
                measure = saved[2]
                security = saved[3].ifEmpty { null }
                performance = saved[4].toBoolean()
                account = saved[5].ifEmpty { null }
                statement = saved[6].toBoolean()
            } },
        )
    }
}

@Composable
private fun PointStepper(keys: List<String>, titles: List<String>, pick: ChartPick) {
    val index = keys.indexOf(pick.month)
    val start = index < 0
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
        TextButton({ pick.month = keys.getOrNull(if (start) keys.lastIndex else index - 1) }, enabled = keys.isNotEmpty() && index != 0) {
            Icon(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, stringResource(R.string.assistant_previous))
        }
        TextButton({ pick.month = null }, Modifier.weight(1f)) {
            Text(titles.getOrNull(index) ?: stringResource(R.string.inspect_whole_range))
        }
        TextButton({ pick.month = keys.getOrNull(index + 1) }, enabled = index < keys.lastIndex) {
            Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, stringResource(R.string.assistant_next))
        }
    }
}

@Composable
internal fun SecurityDialog(detail: SecurityInfo, account: String?, open: ((String) -> Unit)?, close: () -> Unit) {
    Dialog(onDismissRequest = close, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        LazyColumn(Modifier.fillMaxSize().background(ur.surface), contentPadding = PaddingValues(16.dp)) {
            item {
                TextButton(close) { Text(stringResource(R.string.common_back)) }
                PanelTitle(detail.title)
            }
            if (account == null) items(detail.facts) { FigureRowView(it, null, true) }
            else item { detail.facts.firstOrNull()?.let { HelpText(it.title) } }
            val positions = detail.positions.filter { account == null || account == it.key }
            if (positions.isNotEmpty()) {
                item { PanelTitle(stringResource(R.string.reports_by_account)) }
                items(positions) { row -> FigureRowView(row, open?.let { action -> { action(row.key) } }, true) }
            }
            val payments = detail.payments.filter { account == null || it.key.startsWith(account + ":") }
            if (payments.isNotEmpty()) {
                item { PanelTitle(stringResource(R.string.ibkr_dividends)) }
                items(payments) { FigureRowView(it, null, true) }
            }
        }
    }
}

@Composable
internal fun ReportInspection(
    view: ReportView?, pick: ChartPick, actions: ReportActions, expanded: Set<String>,
    useSettings: () -> Unit, export: (List<String>) -> Unit, exportError: String?,
) {
    val details = when (view) {
        is BalanceSheetView -> view.securities
        is AllocationView -> view.securities
        is InvestIncomeView -> view.securities
        else -> emptyMap()
    }
    pick.security?.let { details[it] }?.let { detail ->
        val account = if (view is AllocationView && view.by == "account") pick.key else pick.account
        SecurityDialog(detail, account, actions.openHoldings) { pick.security = null }
    }
    val performance = when (view) {
        is BalanceSheetView -> view.performance
        is NetWorthView -> view.performance
        else -> null
    }
    if (pick.performance && performance != null) {
        val child = rememberSaveable(saver = ChartPick.Saver) { ChartPick().apply { month = pick.month } }
        Dialog(onDismissRequest = { pick.performance = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            LazyColumn(Modifier.fillMaxSize().background(ur.surface), contentPadding = PaddingValues(16.dp)) {
                item {
                    TextButton({ pick.performance = false }) { Text(stringResource(R.string.common_back)) }
                    PanelTitle(stringResource(R.string.reports_performance), stringResource(
                        if (view is BalanceSheetView) R.string.inspect_from_balance else R.string.net_worth))
                    TextButton({ pick.performance = false; useSettings() }) { Text(stringResource(R.string.inspect_settings)) }
                    TextButton({ export(performance.accounts.map { it.key }) }) { Text(stringResource(R.string.reports_export_csv)) }
                    if (exportError != null) FormError(exportError)
                }
                performanceBody(performance, actions, Folds(expanded, actions.toggleExpand), child)
            }
        }
    }
}

/** A tap that only counts while the figures are current. */
@Composable
private fun live(onClick: (() -> Unit)?): (() -> Unit)? = if (LocalStale.current) null else onClick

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
        aside?.let { Text(it, color = ur.muted, style = MaterialTheme.typography.bodySmall) }
    }
}

@Composable
internal fun HelpText(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier, color = ur.muted, style = MaterialTheme.typography.bodySmall)
}

@Composable
private fun EmptyText(text: String) {
    Text(text, Modifier.fillMaxWidth().padding(vertical = 18.dp), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
}

/** A card of one part: a title and its chart. */
internal fun LazyListScope.panel(key: String, content: @Composable ColumnScope.() -> Unit) {
    item(key = key, contentType = "panel") {
        CardPart(top = true, bottom = true, reportItem()) { Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp), content = content) }
    }
}

/** Whether a long list is opened out, and the way to open and close it. */
internal class Fold(val open: Boolean, val toggle: () -> Unit)

/** The lists of a view that are opened out, each by its card's key. */
internal class Folds(private val expanded: Set<String>, private val toggle: (String) -> Unit) {
    fun of(key: String) = Fold("fold:$key" in expanded) { toggle("fold:$key") }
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

/** The headline figures, two to a row. */
internal fun LazyListScope.tileRows(key: String, tiles: List<Tile>) {
    tiles.chunked(2).forEachIndexed { i, pair ->
        item(key = "$key:tiles:$i", contentType = "tiles") {
            val dim = LocalDim.current
            TilePair(pair, reportItem().padding(top = if (i == 0) 12.dp else 10.dp).graphicsLayer { alpha = dim.value })
        }
    }
}

/** The number of lazy items [tileRows] emits. */
internal fun tileRowCount(tiles: List<Tile>) = (tiles.size + 1) / 2

/** A row of a report's list: its title over a detail line, and its figure. */
@Composable
internal fun FigureRowView(row: FigureRow, onClick: (() -> Unit)?, divider: Boolean, expanded: Boolean = false, next: RowStyle? = null) {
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
        Row(Modifier.fillMaxWidth().then(if (click != null) Modifier.clickable(onClick = click) else Modifier).heightIn(min = if (child) 44.dp else 50.dp)
            .padding(start = if (child) ChildIndent else 16.dp, end = 16.dp, top = 8.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically) {
            if (row.expand != null) {
                Icon(if (expanded) Icons.Outlined.KeyboardArrowDown else Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.size(20.dp), tint = ur.text2)
                Spacer(Modifier.width(4.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(Money.own(row.title), color = if (row.style == RowStyle.Muted) ur.muted else if (child) ur.text2 else ur.text,
                    style = if (child) MaterialTheme.typography.bodyMedium else MaterialTheme.typography.bodyLarge,
                    fontWeight = if (strong) FontWeight.Bold else if (child) FontWeight.Normal else FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                row.subtitle?.let { Text(it, color = ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular), maxLines = 3, overflow = TextOverflow.Ellipsis) }
            }
            if (row.value.isNotEmpty()) Text(row.value, Modifier.padding(start = 10.dp),
                color = when (row.tone) { Tone.Negative -> ur.negative; Tone.Positive -> ur.positive; Tone.None -> if (child) ur.text2 else ur.text },
                style = (if (child) MaterialTheme.typography.bodyMedium else MaterialTheme.typography.bodyLarge).merge(Tabular),
                fontWeight = if (strong) FontWeight.Bold else if (child) FontWeight.Medium else FontWeight.SemiBold, maxLines = 1)
            if (onClick != null && row.expand == null) Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.padding(start = 4.dp).size(18.dp), tint = ur.muted)
        }
        // A group and its own rows read as one block on their line: no rule between them, only after the last.
        if (divider && next != RowStyle.Child) Hairline(start = 16.dp)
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
    }
}

/** Where the "All payees" card starts within a payee report's body, for the jump to it. */
internal fun payeeListOffset(view: PayeeView) = tileRowCount(view.tiles) + 1

private fun LazyListScope.categoryBody(v: CategoryView, a: ReportActions, pick: ChartPick, folds: Folds) {
    tileRows("categories", v.tiles)
    val open: (String) -> Unit = { key ->
        if (key != "__other") {
            pick.key = null
            // A group opens its categories; a category, its transactions.
            if (v.group != null || v.flat) a.drill(DrillTarget(v.rows.firstOrNull { it.key == key }?.label ?: key, "category", key)) else a.setGroup(key)
        }
    }
    // A row in the "Other" slice is picked with it.
    val otherKeys = v.rows.filter { it.color == ReportColors.OTHER }.map { it.key }.toSet()
    fun pickedRow(key: String): Boolean? = pick.key?.let { it == key || (it == "__other" && key in otherKeys) }
    card("categories:list", v.rows, { it.key }, "bar", fold = folds.of("categories:list"), head = {
        if (v.group != null) Row(verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.clip(RoundedCornerShape(8.dp)).clickable { a.setGroup(null) }.padding(end = 6.dp, top = 2.dp, bottom = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, null, Modifier.size(20.dp), tint = ur.accent)
                Text(stringResource(R.string.reports_all_groups), color = ur.accent, style = MaterialTheme.typography.titleMedium)
            }
            Text("/ ${v.centerLabel}", color = ur.text, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        } else {
            PanelTitle(stringResource(if (v.flat) R.string.reports_spending_by_category else R.string.reports_spending_by_group))
            // The groups, or every category on the one ring.
            Segmented(listOf("group" to stringResource(R.string.group_label), "category" to stringResource(R.string.category_label)), if (v.flat) "category" else "group",
                { a.setFlat(it == "category") })
        }
        if (v.rows.isNotEmpty()) Donut(v.slices, v.centerValue, v.centerLabel, pick.key, { pick.key = it }, if (LocalStale.current) null else open, Modifier.align(Alignment.CenterHorizontally),
            openLabel = stringResource(if (v.group != null || v.flat) R.string.chart_see_transactions else R.string.chart_see_categories))
        else EmptyText(stringResource(R.string.reports_no_spending))
    }, foot = { HelpText(v.help) }) { row, divider ->
        BarRowView(row, 0, live { if (pickedRow(row.key) == true) open(row.key) else pick.key = row.key }, pickedRow(row.key))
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
}

private fun LazyListScope.payeeBody(v: PayeeView, a: ReportActions, query: String, onQuery: (String) -> Unit, payees: List<PayeeRow>, pick: ChartPick, folds: Folds) {
    tileRows("payees", v.tiles)
    panel("payees:map") {
        PanelTitle(v.title, v.aside)
        if (v.map.isNotEmpty()) {
            val stale = LocalStale.current
            val open: (app.urbudget.nativeapp.TreemapItem) -> Unit = { if (!stale) { pick.key = null; a.drill(DrillTarget(it.label, "payee", it.key)) } }
            Treemap(v.map, pick.key, { pick.key = it?.key }, open)
            if (v.legend.size > 1) ChartLegend(v.legend, tiles = true)
            v.map.firstOrNull { it.key == pick.key }?.let { item -> PickedPayee(item, if (stale) null else ({ open(item) })) }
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
                    Text(p.detail, color = ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular), maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
                Text(p.amountText, Modifier.padding(start = 10.dp), color = ur.text, style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
            }
            if (divider) Hairline(start = 16.dp)
        }
    }
}

private fun LazyListScope.overTimeBody(v: OverTimeView, a: ReportActions, folds: Folds, pick: ChartPick) {
    tileRows("trends", v.tiles)
    card("trends:months", v.rows, { it.key }, "month", fold = folds.of("trends:months"), head = {
        PanelTitle(stringResource(R.string.report_chart_spending_by_month))
        Segmented(listOf("groups" to stringResource(R.string.reports_by_group), "total" to stringResource(R.string.report_total)), if (v.byGroup) "groups" else "total", { a.setByGroup(it == "groups") })
        ColumnChart(v.chart, v.legend, pin = pick)
        PointStepper(v.chart.keys, v.chart.titles, pick)
    }) { row, divider -> FigureRowView(row, null, divider) }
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
                Text(item.valueText, Modifier.padding(start = 8.dp), color = ur.text, style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
            }
            Text("${item.detail} · ${item.more}", color = ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular), maxLines = 2, overflow = TextOverflow.Ellipsis)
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
            Text(if (day in heat.days.indices) stringResource(if (heat.spent[day]) R.string.reports_heat_spent else R.string.reports_heat_nothing, heat.titles[day], heat.amounts[day])
                else stringResource(R.string.reports_heat_help), Modifier.weight(1f), color = if (day >= 0) ur.text else ur.muted, style = MaterialTheme.typography.bodySmall)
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
    card("income:bars", v.bars, { it.key }, "bar", fold = folds.of("income:bars"), head = {
        PanelTitle(stringResource(R.string.reports_income_from))
        // One source is the whole of it: its row says so, without a full ring.
        if (v.slices.size > 1) Donut(v.slices, v.centerValue, stringResource(R.string.reports_positive_sources), pick.key, { pick.key = it }, null, Modifier.align(Alignment.CenterHorizontally))
        else if (v.bars.isEmpty()) EmptyText(stringResource(R.string.reports_no_income))
    }, foot = v.chartHelp?.let { help -> { HelpText(help) } }) { row, divider ->
        BarRowView(row, 0, if (v.slices.size > 1) live { pick.key = if (pick.key == row.key) null else row.key } else null, pick.key?.let { it == row.key })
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
    if (v.performance != null) panel("networth:performance") {
        TextButton({ pick.performance = true }, enabled = !LocalStale.current) { Text(stringResource(R.string.inspect_view_performance)) }
    }
    if (pick.month != null) panel("networth:statement") {
        TextButton({ pick.statement = true }, enabled = !LocalStale.current) { Text(stringResource(R.string.inspect_statement)) }
    }
    val rows = pick.month?.let { v.monthRows[it] } ?: v.accounts
    card("networth:accounts", rows, { it.key }, "figure", fold = folds.of("networth:accounts"), head = { PanelTitle(stringResource(R.string.reports_by_account), pick.month ?: v.dates) }) { row, divider -> FigureRowView(row, null, divider) }
}

internal fun LazyListScope.balanceSheetBody(v: BalanceSheetView, folds: Folds, pick: ChartPick) {
    tileRows("balance", v.tiles.take(3))
    val details = folds.of("balance:details")
    panel("balance:details") {
        TextButton(details.toggle) { Text(stringResource(if (details.open) R.string.ibkr_show_fewer else R.string.inspect_details)) }
        if (details.open) v.tiles.drop(3).forEach { tile -> PanelTitle(tile.label, tile.value) }
    }
    var visible = true
    val grouping = folds.of("balance:account")
    panel("balance:group") {
        Segmented(listOf("kind" to stringResource(R.string.inspect_asset_class), "account" to stringResource(R.string.reports_by_account)),
            if (grouping.open) "account" else "kind", { if ((it == "account") != grouping.open) grouping.toggle() })
    }
    val statement = shownRows(if (grouping.open) v.byAccount else v.statement) { folds.of(it).open }.filter { row ->
        if (row.style == RowStyle.Group) visible = folds.of(row.key).open
        when (row.style) {
            RowStyle.Child, RowStyle.More -> visible
            RowStyle.Note -> row.key != "note:Assets:0" || v.performance == null
            else -> true
        }
    }
    val signed = v.bars.values.any { it < 0f }
    // A section's "Show all" is one of its rows, on the line that joins them to it.
    val after = nextStyles(statement).mapValues { (_, style) -> if (style == RowStyle.More) RowStyle.Child else style }
    card("balance:statement", statement, { it.key }, "figure", head = { PanelTitle(stringResource(R.string.reports_statement), v.statementAside); HelpText(v.dates) },
        foot = { HelpText(v.help) }) { row, divider ->
        val fold = row.expand?.takeIf { row.style == RowStyle.More }?.let(folds::of)
        if (fold != null) Column(Modifier.childGuide(ur.borderStrong, last = after[row.key] != RowStyle.Child)) {
            FoldText(if (fold.open) stringResource(R.string.ibkr_show_fewer) else row.title, fold.toggle, start = ChildIndent)
            if (divider) Hairline(start = 16.dp)
        } else if (row.style == RowStyle.Group) {
            val group = folds.of(row.key)
            FigureRowView(row.copy(expand = row.key), group.toggle, false, group.open, after[row.key])
            val value = v.bars[row.key] ?: 0f
            val tint = if (value < 0) ur.negative else ur.accent
            Spacer(Modifier.fillMaxWidth().padding(horizontal = 16.dp).height(6.dp).drawBehind {
                val origin = if (signed) size.width / 2 else 0f
                drawLine(tint, Offset(origin, 0f), Offset(origin + (size.width - origin) * value, 0f), 5.dp.toPx())
            })
        } else {
            val id = row.security
            FigureRowView(row, id?.takeIf { it in v.securities }?.let { { pick.account = row.positionAccount; pick.security = it } }, divider && row.style != RowStyle.Section, next = after[row.key])
        }
    }
    if (v.performance != null) {
        val change = folds.of("balance:change")
        panel("balance:change") {
            TextButton(change.toggle) { Text(stringResource(R.string.inspect_investment_change)) }
            if (change.open) {
                v.change.forEach { FigureRowView(it, null, false) }
                TextButton({ pick.performance = true }, enabled = !LocalStale.current) { Text(stringResource(R.string.inspect_view_performance)) }
            }
        }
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
    }) { row, divider -> FigureRowView(row, { pick.month = row.key.takeUnless { pick.month == it } }, divider) }
}

/** The notes under an investment report, each a notice of its own; one about accounts nothing fills offers the way to set one up. */
private fun LazyListScope.reportNotes(key: String, notes: List<ReportNote>, a: ReportActions) {
    items(notes, key = { "$key:note:${it.key}" }, contentType = { "note" }) { note ->
        val setUp = note.setUp?.let { account -> a.setUpHoldings?.let { open -> { open(account) } } }
        Notice(note.text, Modifier.padding(top = 12.dp), tone = "info", action = if (setUp != null) stringResource(R.string.holdings_set_up) else null, onAction = setUp)
    }
}

private fun LazyListScope.performanceBody(v: PerformanceView, a: ReportActions, folds: Folds, pick: ChartPick) {
    tileRows("performance", v.tiles)
    panel("performance:value") {
        Segmented(listOf("value" to stringResource(R.string.ibkr_value), "gain" to stringResource(R.string.ibkr_gain),
            "rate" to stringResource(R.string.ibkr_return)), pick.measure, { pick.measure = it })
        val series = if (pick.measure == "rate") v.returns else v.cumulative
        if (pick.measure == "value" || series == null) ColumnChart(v.value, v.valueLegend, pin = pick)
        else {
            HelpText(stringResource(R.string.inspect_cumulative))
            LinesChart(series, pin = pick)
        }
        PointStepper(v.value.keys, v.value.titles, pick)
        v.gains?.let { chart ->
            val gain = folds.of("performance:gain")
            TextButton(gain.toggle) { Text(stringResource(R.string.reports_gain_each_month)) }
            if (gain.open) ColumnChart(chart, height = 200.dp, pin = pick)
        }
    }
    val rows = pick.month?.let { v.monthRows[it] } ?: v.accounts
    card("performance:accounts", rows, { it.key }, "holding", fold = folds.of("performance:accounts"), head = { PanelTitle(stringResource(R.string.reports_by_account)) }) { row, divider ->
        HoldingRow(row, divider, grow = false, Modifier, onClick = live(row.open?.let { account -> a.openHoldings?.let { open -> { open(account) } } }))
    }
    reportNotes("performance", v.notes, a)
}

private fun LazyListScope.allocationBody(v: AllocationView, a: ReportActions, pick: ChartPick, folds: Folds) {
    tileRows("allocation", v.tiles)
    val selected = pick.key
    val matches = v.holdings.mapNotNull { row ->
        if (selected == null) return@mapNotNull row
        val detail = v.securities[row.key.substringAfter(":")] ?: return@mapNotNull null
        if (v.by == "account") {
            val position = detail.positions.firstOrNull { it.key == selected } ?: return@mapNotNull null
            row.copy(line = position.subtitle, value = position.value, gain = null, rate = null, share = null, bar = 0f)
        } else row.takeIf { selected == when (v.by) {
            "type" -> detail.type
            "currency" -> detail.currency
            else -> detail.kind
        } }
    }
    card("allocation:parts", v.bars, { it.key }, "bar", fold = folds.of("allocation:parts"), head = {
        PanelTitle(stringResource(R.string.ibkr_holdings_title), v.asOf)
        Segmented(listOf("kind" to stringResource(R.string.reports_by_kind), "type" to stringResource(R.string.inspect_type), "account" to stringResource(R.string.reports_by_account),
            "currency" to stringResource(R.string.reports_by_currency)), v.by, a.setBy)
        // One part is the whole of it: its row says so, without a full ring.
        if (v.slices.size > 1) Donut(v.slices, v.centerValue, v.centerLabel, pick.key, { pick.key = it }, null, Modifier.align(Alignment.CenterHorizontally), fixedCenter = true)
    }, foot = { HelpText(stringResource(R.string.reports_todays_holdings)) }) { row, divider ->
        BarRowView(row, 0, live { pick.key = if (pick.key == row.key) null else row.key }, pick.key?.let { it == row.key })
        if (divider) Hairline(start = 16.dp)
    }
    if (selected != null) panel("allocation:selection") {
        TextButton({ pick.key = null }) { Text(stringResource(R.string.inspect_all_holdings) + " · " + countText(R.plurals.ibkr_holdings, matches.size)) }
    }
    if (matches.isNotEmpty()) card("allocation:holdings", matches, { it.key }, "holding", fold = folds.of("allocation:holdings"), head = {
        PanelTitle(stringResource(R.string.reports_largest_holdings), if (selected == null) v.holdingsAside else null)
        if (selected == null) v.onCost?.let { HelpText(it) }
    }) { row, divider -> HoldingRow(row, divider, grow = false, Modifier, onClick = live { pick.security = row.key.substringAfter(":") }) }
    if (v.prices.isNotEmpty()) card("allocation:prices", v.prices, { it.key }, "figure", fold = folds.of("allocation:prices"), head = { PanelTitle(stringResource(R.string.holdings_prices_from)) }) { row, divider ->
        FigureRowView(row, null, divider)
    }
    reportNotes("allocation", v.notes, a)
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
    val lines = pick.month?.let { v.monthRows[it] } ?: v.lines
    if (lines.isNotEmpty()) card("investIncome:lines", lines, { it.key }, "figure", head = { PanelTitle(stringResource(R.string.ibkr_income_costs), pick.month ?: v.dates) }) { row, divider ->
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
    reportNotes("investIncome", v.notes, a)
}

@Composable
private fun ForecastRowView(row: ForecastRow, divider: Boolean) {
    Column {
        Row(Modifier.fillMaxWidth().heightIn(min = 54.dp).padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(Money.own(row.title), color = ur.text, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(row.detail, color = ur.muted, style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            Column(Modifier.padding(start = 10.dp), horizontalAlignment = Alignment.End) {
                Text(row.amount, color = if (row.amountPositive) ur.positive else ur.text, style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
                Text(row.balance, color = if (row.balanceNegative) ur.negative else ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular), maxLines = 1)
            }
        }
        if (divider) Hairline(start = 16.dp)
    }
}

/** The forecast's body: what's known ahead, the line with everyday spending, and what's coming up. */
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
                v.suggestion?.let { TextButton(useSuggested) { Text(it, color = ur.accent, fontWeight = FontWeight.SemiBold) } }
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
    val events = v?.rows.orEmpty().filter { row -> pick.month == null || row.key.substringAfter(":").substringBefore(":") == pick.month }
    if (v != null) card("forecast:events", events, { it.key }, "event", fold = Fold(eventsOpen, toggleEvents), head = {
        PanelTitle(stringResource(R.string.reports_coming_up), pick.month ?: v.count)
        if (events.isEmpty()) {
            EmptyText(stringResource(R.string.reports_nothing_ahead))
            if (pick.month == null) HelpText(stringResource(R.string.reports_schedule_more))
        }
    }, foot = { HelpText(v.footnote) }) { row, divider ->
        val date = row.key.substringAfter(":").substringBefore(":")
        Box(Modifier.clickable { pick.month = date.takeUnless { pick.month == date } }) { ForecastRowView(row, divider) }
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
            Text(amount, color = ur.text, style = MaterialTheme.typography.titleMedium.merge(Tabular))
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
            choice(stringResource(R.string.range_all_dates), kind == PeriodKind.All, false) { rangeFor(RangePreset.All, now, earliest) }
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
            Box(Modifier.weight(1f)) { MonthField(from, { from = it }, stringResource(R.string.date_from)) }
            Box(Modifier.weight(1f)) { MonthField(to, { to = it }, stringResource(R.string.move_to_label)) }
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
            Text(line.amount, Modifier.padding(start = 10.dp), color = if (line.positive) ur.positive else ur.text,
                style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
        }
        Hairline()
    }
}
