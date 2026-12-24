package app.urbudget.nativeapp.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.outlined.AutoAwesome
import androidx.compose.material.icons.outlined.Category
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.KeyboardArrowUp
import androidx.compose.material.icons.outlined.Repeat
import androidx.compose.material.icons.outlined.Savings
import androidx.compose.material.icons.outlined.TrackChanges
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.BudgetPlan
import app.urbudget.nativeapp.ColumnSeries
import app.urbudget.nativeapp.LegendItem
import app.urbudget.nativeapp.LineOverlay
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.PlanAmounts
import app.urbudget.nativeapp.PlanEdit
import app.urbudget.nativeapp.PlanEditing
import app.urbudget.nativeapp.PlanEntry
import app.urbudget.nativeapp.PlanExpectedLine
import app.urbudget.nativeapp.PlanFigures
import app.urbudget.nativeapp.PlanMonth
import app.urbudget.nativeapp.PlanPeriods
import app.urbudget.nativeapp.PlanRow
import app.urbudget.nativeapp.PlanShow
import app.urbudget.nativeapp.PlanSnooze
import app.urbudget.nativeapp.PlanSteps
import app.urbudget.nativeapp.PlanUsual
import app.urbudget.nativeapp.PlannerRules
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Readout
import app.urbudget.nativeapp.ReportColors
import app.urbudget.nativeapp.barLabel
import app.urbudget.nativeapp.columnModel
import app.urbudget.nativeapp.compactMoney
import app.urbudget.nativeapp.expectedLines
import app.urbudget.nativeapp.monthAbbrev
import app.urbudget.nativeapp.shiftMonth
import org.json.JSONArray
import org.json.JSONObject

/*
 * A category's plan (Request 72): its months over the period with the later ones planned from its
 * target, whether they run short and what covers it, and its changes ahead. Beside the grid a month is
 * changed in the grid's own editor, and every change is one not applied yet, as there. On a phone it
 * opens on its year as bars, a tap or a slide from changing a month or several, and each change is
 * saved at once.
 */

/** A month of the plan with the category in it, and what it was before the changes. */
private data class CategoryMonth(val month: PlanMonth, val row: PlanRow, val was: PlanRow?)

@Composable
internal fun CategoryPlanPage(view: PlannerView, category: JSONObject, list: LazyListState, side: LazyListState, page: PageState<BudgetPlan>, foot: Dp, beside: Split?, back: () -> Unit) {
    val id = category.text("id")
    val state = view.state
    val plan = view.plan
    val card = PlannerRules.isCard(category)
    val months = remember(plan, view.saved, id) { plan.months.mapNotNull { m -> m.rows[id]?.let { CategoryMonth(m, it, if (view.changed) view.saved.row(m.month, id) else null) } } }
    val pick = remember(id) { ChartPick() }
    val treatment = rememberPage(view.vm, "planner:treatment", id, view.budget) {
        view.vm.await("forecastTreatment", forecastTreatmentParams(id, view.today, null)).getOrThrow()
    }.value
    LaunchedEffect(id) { list.scrollToItem(0); side.scrollToItem(0) }
    val first: LazyListScope.() -> Unit = {
        page.error?.let { item(key = "error") { PageError(it, page.retry) } }
        val notice = { item(key = "notice") { Box(pageItem()) { PlanNotice(view, category, months.lastOrNull()?.month?.month) } } }
        if (view.pocket) {
            if (months.isNotEmpty()) item(key = "year") { Box(pageItem()) { CategoryYear(view, category, months) } }
            notice()
            if (PlannerRules.plannable(category)) item(key = "ways") { Box(pageItem()) { PlanWays(view, id) } }
        } else {
            item(key = "figures") { Box(pageItem()) { PlanFigureCard(view, category, card) } }
            notice()
            if (months.isNotEmpty()) item(key = "chart") { Box(pageItem()) { PlanChart(view, months, pick) } }
            if (PlannerRules.plannable(category)) item(key = "tools") { Box(pageItem()) { PlanToolList(view, id) } }
        }
        val changes = view.base.changes[id].orEmpty()
        val snoozes = view.base.snoozes[id].orEmpty()
        if (changes.isNotEmpty() || snoozes.isNotEmpty()) item(key = "changes") { Box(pageItem()) { ChangesAhead(view, id, snoozes, changes) } }
    }
    val second: LazyListScope.() -> Unit = {
        if (!view.pocket) planMonths(view, category, months, card, pick)
        view.saved.usualFor(id)?.let { item(key = "recent") { Box(pageItem()) { RecentMonths(view, category, it) } } }
        item(key = "expected") { Box(pageItem()) { ExpectedSpending(view, id, treatment) } }
    }
    GlassTop(Modifier.fillMaxSize(), top = {
        val at = view.planned.indexOfFirst { it.text("id") == id }
        PhoneTopBar(category.text("name"), onBack = back) {
            RoundIconButton(Icons.Outlined.KeyboardArrowUp, stringResource(R.string.previous_category), { view.switchTo(view.planned[at - 1].text("id")) }, enabled = at > 0)
            RoundIconButton(Icons.Outlined.KeyboardArrowDown, stringResource(R.string.next_category), { view.switchTo(view.planned[at + 1].text("id")) }, enabled = at >= 0 && at < view.planned.lastIndex)
        }
        if (!view.pocket) Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = Gutter, vertical = 5.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PeriodChip(view)
            CategoryChip(view, id)
        }
        PageProgress(page)
    }) {
        val padding = @Composable { room: Dp -> PaddingValues(start = Gutter, end = Gutter, top = room + 8.dp, bottom = foot + footRoom()) }
        val gap = Arrangement.spacedBy(12.dp)
        if (beside == null) {
            val room = glassRoom(list)
            LazyColumn(Modifier.fillMaxSize().heldBack(page).testTag("planner-category"), list, padding(room), verticalArrangement = gap) { first(); second() }
        } else {
            val room = glassRoom(list, side)
            Row(Modifier.fillMaxSize().heldBack(page)) {
                LazyColumn((if (beside.hinge) Modifier.width(beside.list) else Modifier.weight(1f)).fillMaxHeight().testTag("planner-category"), list, padding(room), verticalArrangement = gap) { first() }
                if (beside.hinge) Spacer(Modifier.width(beside.gap))
                LazyColumn(Modifier.weight(1f).fillMaxHeight(), side, padding(room), verticalArrangement = gap) { second() }
            }
        }
    }
}

// ---------- A phone's ----------

/** Its year as bars: where Available ends each month for one that keeps money, else what its target asks for. A tap changes a month, a slide several. */
@Composable
private fun CategoryYear(view: PlannerView, category: JSONObject, months: List<CategoryMonth>) {
    val id = category.text("id")
    val plannable = PlannerRules.plannable(category)
    val keeps = !plannable || months.mapTo(HashSet()) { it.row.available }.size > 1
    val short = view.plan.shortfall(id)?.month
    val masked = amountsMasked()
    val good = if (keeps) ur.positive else ur.accent; val low = ur.negative
    val bars = remember(months, short, masked, languageKey(), view.currency, good, low) {
        months.map { (month, row) ->
            val value = if (keeps) row.available else row.monthTarget
            PlanBar(month.month, value, if (value < 0) low else good, barLabel(value), PlannerRules.words(PlannerRules.cell(row), true) + ", " + view.money(value), warns = short == month.month, asleep = row.snoozedUntil != null)
        }
    }
    // The months a finger is sliding over, or those being changed.
    var marking by remember { mutableStateOf<IntRange?>(null) }
    val editor = view.state.editor?.takeIf { it.kind == PlanEditing.Month && it.categoryId == id }
    val editing = editor?.let { e -> months.indexOfFirst { it.month.month == e.from }.takeIf { it >= 0 }?.let { from -> from..months.indexOfLast { it.month.month <= e.end }.coerceAtLeast(from) } }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        ListCard {
            Column(Modifier.padding(start = 12.dp, end = 12.dp, top = 11.dp, bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(if (keeps) R.string.available_at_the_end_of_each_month else R.string.target_each_month), color = ur.text, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold)
                PlanBars(bars, marking ?: editing, height = 150.dp, drop = { marking = null }) { from, to, done ->
                    val range = minOf(from, to)..maxOf(from, to)
                    if (done) { marking = null; view.edit(id, months[range.first].month.month, months[range.last].month.month) } else marking = range
                }
            }
        }
        if (plannable) Text(stringResource(R.string.tap_a_month_to_change_it_or_slide_across), Modifier.padding(horizontal = 4.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall)
    }
}

/** Saving up for something in it, and the target itself. */
@Composable
private fun PlanWays(view: PlannerView, id: String) = ListCard {
    if (view.base.addsUp(id, shiftMonth(view.current, 1))) ListRow(stringResource(R.string.save_up_for_something), icon = Icons.Outlined.Savings, onClick = { view.open(PlanEditing.Save, id) }, divider = true)
    ListRow(stringResource(R.string.target_edit), icon = Icons.Outlined.TrackChanges, onClick = { view.cancel(); view.editTarget(id) })
}

// ---------- Beside the grid ----------

/** Goes to another category's plan: the app's own picker, over the categories that have one. */
@Composable
private fun CategoryChip(view: PlannerView, id: String) {
    var picking by remember { mutableStateOf(false) }
    FilterPill(stringResource(R.string.category_label), false, { picking = true }, Icons.Outlined.Category)
    if (picking) {
        val offered = remember(view.budget, view.planned) {
            JSONObject(view.budget, view.budget.keys().asSequence().toList().toTypedArray()).put("categories", JSONArray(view.planned))
        }
        CategoryPickerSheet(offered, view.summary, view.current, id, stringResource(R.string.category_choose_a), onPick = { picking = false; if (it != id) view.switchTo(it) }) { picking = false }
    }
}

/** What the later months come to, each with how the changes not applied yet move it. */
@Composable
private fun PlanFigureCard(view: PlannerView, category: JSONObject, card: Boolean) {
    val id = category.text("id")
    val now = remember(view.plan, id) { PlanFigures.of(view.plan, id) }
    val was = remember(view.saved, view.changed, id) { if (view.changed) PlanFigures.of(view.saved, id) else null }
    val plannable = PlannerRules.plannable(category)
    val words = if (plannable) rememberTargetWords(view.vm, view.budget, id, view.current) else null
    ListCard {
        BoxWithConstraints(Modifier.fillMaxWidth().padding(16.dp)) {
            val across = if (maxWidth >= 300.dp * androidx.compose.ui.platform.LocalDensity.current.fontScale) 2 else 1
            val figures = buildList<@Composable (Modifier) -> Unit> {
                add { m ->
                    PlanFigure(stringResource(R.string.target_now), if (plannable) view.money(view.plan.target(id, view.current)) else stringResource(if (card) R.string.follows_the_card else R.string.no_target), m, note = words)
                }
                add { m -> PlanFigure(stringResource(R.string.assigned_in_later_months), view.money(now.assigned), m, was?.let { now.assigned - it.assigned }, view = view) }
                add { m ->
                    PlanFigure(stringResource(if (card) R.string.activity_in_later_months else R.string.spending_in_later_months), view.money(if (card) -now.spending else now.spending), m,
                        was?.let { if (card) it.spending - now.spending else now.spending - it.spending }, lessIsBetter = !card, view = view)
                }
                add { m ->
                    PlanFigure(now.lowestMonth?.let { stringResource(R.string.lowest_available_month, shortMonthLabel(it)) } ?: stringResource(R.string.lowest_available), view.money(now.lowest), m,
                        was?.let { now.lowest - it.lowest }, negative = now.lowest < 0, view = view)
                }
                add { m -> PlanFigure(stringResource(R.string.available_at_the_end), view.money(now.end), m, was?.let { now.end - it.end }, negative = now.end < 0, view = view) }
            }
            Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                figures.chunked(across).forEach { line ->
                    Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                        line.forEach { it(Modifier.weight(1f)) }
                        repeat(across - line.size) { Spacer(Modifier.weight(1f)) }
                    }
                }
            }
        }
    }
}

/** A figure and how the changes move it: green the better way (less, for spending), red the worse; neither while amounts are hidden. */
@Composable
private fun PlanFigure(label: String, value: String, modifier: Modifier, delta: Long? = null, note: String? = null, negative: Boolean = false, lessIsBetter: Boolean = false, view: PlannerView? = null) {
    val masked = amountsMasked()
    Column(modifier.semantics(mergeDescendants = true) {}) {
        Text(label, color = ur.muted, style = MaterialTheme.typography.bodySmall)
        Rolling(value) { Text(it, Modifier.spokenAmounts(it), color = if (negative) ur.negative else ur.text, style = MaterialTheme.typography.titleMedium.merge(Tabular), fontWeight = FontWeight.Bold, maxLines = 1) }
        if (note != null) Text(note, color = ur.muted, style = MaterialTheme.typography.bodySmall)
        if (view != null && delta != null && delta != 0L) {
            val said = stringResource(R.string.change_with_the_changes, if (masked) view.money(delta) else Money.signed(delta, view.currency))
            Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                ChangedMark(Modifier.padding(top = 5.dp))
                Text(said, Modifier.spokenAmounts(said), color = if (masked) ur.muted else if (delta < 0 != lessIsBetter) ur.negative else ur.positive, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

/**
 * Whether the target covers what's expected. When a later month would end short, two ways to cover
 * it: a phone's button saves one, with Undo; beside the grid each is shown in the plan first, then kept.
 */
@Composable
private fun PlanNotice(view: PlannerView, category: JSONObject, last: String?) {
    val id = category.text("id")
    val state = view.state
    val covering = state.covering
    // While a way is being looked at, the shortfall is told as it was.
    val short = (if (covering != null) view.base else view.plan).shortfall(id)
    val why = PlannerRules.notPlanned(category)
    when {
        why != null -> Notice(why, tone = "info", action = if (PlannerRules.isCard(category) || PlannerRules.isLoan(category)) null else stringResource(R.string.target_create), onAction = { view.editTarget(id) })
        short != null -> {
            val covers = short.perMonth > 0
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(ur.warningSoft).padding(16.dp).testTag("planner-shortfall"), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                val said = stringResource(R.string.in_month_available_would_be_amount_short, monthLabel(short.month), view.money(short.amount))
                Text(said, Modifier.spokenAmounts(said), color = ur.warning, style = MaterialTheme.typography.titleSmall)
                val how = if (covers) stringResource(R.string.amount_more_a_month_from_from_covers_it, view.money(short.perMonth), monthLabel(short.from)) else stringResource(R.string.raise_its_target_before_then_to_cover_it)
                Text(how, Modifier.spokenAmounts(how), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                if (covers) {
                    val until = PlanEdit.Raise(id, short.from, short.month, short.perMonth)
                    val on = PlanEdit.Raise(id, short.from, null, short.perMonth)
                    val untilWords = stringResource(R.string.cover_it_from_to_month, monthAbbrev(short.from), monthAbbrev(short.month))
                    val onWords = stringResource(R.string.raise_it_from_from_on, monthAbbrev(short.from))
                    // A change being typed isn't replaced by one looked at.
                    val look = { way: PlanEdit -> if (view.pocket) view.add(way) else { view.cancel(); state.covering = way } }
                    if (covering == null) EvenOrStacked(Modifier.fillMaxWidth()) {
                        SecondaryButton(onWords, { look(on) })
                        PrimaryButton(untilWords, { look(until) })
                    } else {
                        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            FilterPill(untilWords, covering == until, { state.covering = until })
                            FilterPill(onWords, covering == on, { state.covering = on })
                        }
                        Outcome(view, id)
                        KeepButtons(view)
                    }
                }
            }
        }
        last != null && last > view.current -> Text(stringResource(R.string.its_target_covers_everything_expected_through, monthLabel(last)), Modifier.padding(horizontal = 4.dp), color = ur.positive, style = MaterialTheme.typography.bodyMedium)
    }
}

/** Available at the end of each month, planned ones lighter, with the month's target as a line; a bar picked lights its month in the list. */
@Composable
private fun PlanChart(view: PlannerView, months: List<CategoryMonth>, pick: ChartPick) {
    val available = stringResource(R.string.budget_available)
    val target = stringResource(R.string.target_label)
    val overspent = stringResource(R.string.category_overspent)
    val short = stringResource(R.string.runs_short)
    val planned = stringResource(R.string.later_months_planned_from_the_targets)
    val label = stringResource(R.string.available_at_the_end_of_each_month_with_the)
    // Written out again when amounts are hidden or shown.
    val masked = amountsMasked()
    val model = remember(months, languageKey(), masked, view.currency) {
        fun series(key: String, name: String, color: Int, of: (CategoryMonth) -> Long) = ColumnSeries(key, name, color, months.map { of(it) / 100.0 })
        val drawn = columnModel(label, months.map { it.month.month }, listOf(
            series("available", available, ReportColors.POSITIVE) { if (it.month.planned) 0 else maxOf(0, it.row.available) },
            series("planned", planned, ReportColors.PLANNED_POSITIVE) { if (it.month.planned) maxOf(0, it.row.available) else 0 },
            series("overspent", overspent, ReportColors.NEGATIVE) { if (it.month.planned) 0 else minOf(0, it.row.available) },
            series("short", short, ReportColors.PLANNED_NEGATIVE) { if (it.month.planned) minOf(0, it.row.available) else 0 },
        ), { view.money(Math.round(it * 100)) }, { compactMoney(it * 100) }, null, line = LineOverlay(target, ReportColors.INK, months.map { it.row.monthTarget / 100.0 }), current = null)
        // The four are one figure, the month's Available: said once, with its target.
        drawn.copy(readouts = months.map { m ->
            val color = if (m.row.available < 0) (if (m.month.planned) ReportColors.PLANNED_NEGATIVE else ReportColors.NEGATIVE) else if (m.month.planned) ReportColors.PLANNED_POSITIVE else ReportColors.POSITIVE
            listOf(Readout(available, view.money(m.row.available), color), Readout(target, view.money(m.row.monthTarget), ReportColors.INK, line = true))
        })
    }
    ListCard {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(stringResource(R.string.available_each_month), color = ur.text, style = MaterialTheme.typography.titleMedium)
            ColumnChart(model, height = 190.dp, pin = pick)
            if (!masked) {
                val palette = reportPalette()
                @OptIn(ExperimentalLayoutApi::class)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    val items = buildList {
                        add(LegendItem(available, ReportColors.POSITIVE))
                        if (months.any { it.month.planned && it.row.available > 0 }) add(LegendItem(planned, ReportColors.PLANNED_POSITIVE))
                        if (months.any { !it.month.planned && it.row.available < 0 }) add(LegendItem(overspent, ReportColors.NEGATIVE))
                        if (months.any { it.month.planned && it.row.available < 0 }) add(LegendItem(short, ReportColors.PLANNED_NEGATIVE))
                        add(LegendItem(target, ReportColors.INK, line = true))
                    }
                    items.forEach { Key(it.label) { LegendKey(palette.color(it.color), it.line) } }
                }
            }
        }
    }
}

/** Three ways to change the plan that aren't a month of it. */
@Composable
private fun PlanToolList(view: PlannerView, id: String) {
    val adds = view.base.addsUp(id, shiftMonth(view.current, 1))
    ListCard {
        ListRow(stringResource(R.string.change_the_target_from_a_month), icon = Icons.Outlined.Repeat, onClick = { view.open(PlanEditing.Change, id) }, divider = adds)
        if (adds) {
            ListRow(stringResource(R.string.add_a_one_off), icon = Icons.Outlined.AutoAwesome, onClick = { view.open(PlanEditing.OneOff, id) }, divider = true)
            ListRow(stringResource(R.string.save_up_for_something), icon = Icons.Outlined.Savings, onClick = { view.open(PlanEditing.Save, id) })
        }
    }
}

// ---------- Its months ----------

private fun LazyListScope.planMonths(view: PlannerView, category: JSONObject, months: List<CategoryMonth>, card: Boolean, pick: ChartPick) {
    val id = category.text("id")
    val plannable = PlannerRules.plannable(category)
    // What the figures at the rows' end are.
    if (months.isNotEmpty()) item(key = "months-head") {
        Text(stringResource(R.string.budget_available), pageItem().fillMaxWidth().padding(start = 4.dp, end = 36.dp).offset(y = 8.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.End)
    }
    months.forEachIndexed { i, m ->
        item(key = "month:${m.month.month}", contentType = "month") {
            // One card over them all: they stand together with no gap between.
            val shape = RoundedCornerShape(topStart = if (i == 0) 18.dp else 0.dp, topEnd = if (i == 0) 18.dp else 0.dp, bottomStart = if (i == months.lastIndex) 18.dp else 0.dp, bottomEnd = if (i == months.lastIndex) 18.dp else 0.dp)
            Box(pageItem().joined(i > 0).clip(shape).background(ur.surface)) {
                val editor = view.state.editor
                val lit = editor != null && editor.kind == PlanEditing.Month && m.month.month >= editor.from && m.month.month <= editor.end || pick.month == m.month.month
                MonthRow(view, m, card, now = m.month.month == view.current, lit = lit, opens = plannable && m.month.planned || m.row.snooze != null, last = i == months.lastIndex) { view.edit(id, m.month.month) }
            }
        }
    }
    if (months.isNotEmpty()) item(key = "months-notes") {
        Column(pageItem().padding(horizontal = 4.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (view.changed) Key(stringResource(R.string.changed_not_applied_yet)) { ChangedMark() }
            val first = view.plan.months.indexOfFirst { !it.empty }
            listOfNotNull(if (plannable) stringResource(R.string.plan_tap_later_month) else null, stringResource(R.string.plan_later_months_planned),
                if (first > 0 && view.state.preset != PlanPeriods.presets.first()) stringResource(R.string.your_budget_starts_in_month_so_the_months_before, monthLabel(view.plan.months[first].month)) else null)
                .forEach { Text(it, color = ur.muted, style = MaterialTheme.typography.bodySmall) }
        }
    }
}

/** A list spaced for its cards sets [on] rows of one card back against the row before. */
private fun Modifier.joined(on: Boolean): Modifier = if (!on) this else layout { measurable, constraints ->
    val placed = measurable.measure(constraints)
    val up = 12.dp.roundToPx()
    layout(placed.width, (placed.height - up).coerceAtLeast(0)) { placed.place(0, -up) }
}

/** A month of the plan: its state's colour at the start, its target and spending, and its Available; what the changes move is marked, with what it was. */
@Composable
private fun MonthRow(view: PlannerView, m: CategoryMonth, card: Boolean, now: Boolean, lit: Boolean, opens: Boolean, last: Boolean, open: () -> Unit) {
    val cell = PlannerRules.cell(m.row)
    val color = planColor(cell)
    val planned = m.month.planned
    val fill by animateColorAsState(if (lit) ur.accentSoft else Color.Transparent, label = "month")
    val was = m.was
    val moved = was != null && (was.available != m.row.available || was.monthTarget != m.row.monthTarget || was.spending != m.row.spending || was.snoozedUntil != m.row.snoozedUntil)
    // The moon for a snoozed month's target, which asks for nothing.
    val asleep = PlannerRules.asleep(PlanShow.Target, m.row)
    val ltr = LocalLayoutDirection.current == LayoutDirection.Ltr
    val said = PlannerRules.words(cell, planned)
    Column(Modifier.background(fill).clickable(role = Role.Button, onClick = open).semantics(mergeDescendants = true) { contentDescription = said }) {
        Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).drawBehind {
            val edge = 4.dp.toPx()
            drawRect(color, Offset(if (ltr) 0f else size.width - edge, 0f), Size(edge, size.height), alpha = if (planned) .5f else 1f)
        }.padding(start = 16.dp, end = 12.dp, top = 9.dp, bottom = 9.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(shortMonthLabel(m.month.month), color = if (now) ur.accent else ur.text, style = MaterialTheme.typography.bodyLarge, fontWeight = if (now) FontWeight.Bold else FontWeight.Medium)
                    if (moved) ChangedMark()
                }
                val target = view.money(m.row.monthTarget)
                val spent = view.money(if (card) m.row.activity else m.row.spending)
                val line = listOfNotNull(stringResource(R.string.search_answer_balance_of, stringResource(R.string.target_label), target).takeIf { !asleep && (m.row.hasTarget || m.row.monthTarget != 0L) },
                    stringResource(R.string.search_answer_balance_of, stringResource(if (card) R.string.budget_activity else R.string.report_spending), spent)).joinToString(" · ")
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (asleep) {
                        Icon(Icons.Filled.Bedtime, null, Modifier.size(13.dp), tint = ur.snooze)
                        Text(stringResource(R.string.category_snoozed), Modifier.padding(start = 4.dp), color = ur.snooze, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold)
                        Text(" · ", color = ur.muted, style = MaterialTheme.typography.bodySmall)
                    }
                    Rolling(line) { Text(it, Modifier.spokenAmounts(it), color = ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular)) }
                }
                if (was != null && was.monthTarget != m.row.monthTarget) {
                    val before = stringResource(R.string.search_answer_balance_of, stringResource(R.string.target_label), stringResource(R.string.was_amount, view.money(was.monthTarget)))
                    Text(before, Modifier.spokenAmounts(before), color = ur.accent, style = MaterialTheme.typography.bodySmall.merge(Tabular))
                }
            }
            Column(Modifier.padding(start = 10.dp), horizontalAlignment = Alignment.End) {
                Rolling(view.money(m.row.available), align = Alignment.CenterEnd) {
                    Text(it, Modifier.spokenAmounts(it), color = if (m.row.available < 0) ur.negative else ur.text, style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
                }
                if (was != null && was.available != m.row.available) {
                    val before = view.money(was.available)
                    Text(before, Modifier.spokenAmounts(before), color = ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular).merge(TextStyle(textDecoration = TextDecoration.LineThrough)), maxLines = 1)
                }
            }
            if (opens) Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.padding(start = 4.dp).size(20.dp), tint = ur.muted) else Spacer(Modifier.width(24.dp))
        }
        if (!last) Hairline(start = 16.dp)
    }
}

// ---------- Changes ahead, recent months, what's expected ----------

/** The months snoozed, and the changes from later months, saved and not applied yet: a change for some months only is one, with the change that puts the target back. */
@Composable
private fun ChangesAhead(view: PlannerView, id: String, snoozes: List<PlanSnooze>, entries: List<PlanEntry>) {
    Column {
        CardHeading(stringResource(R.string.target_changes_ahead))
        ListCard {
            snoozes.forEachIndexed { i, snooze ->
                val said = if (snooze.through == snooze.from) stringResource(R.string.only_month, monthLabel(snooze.from))
                    else stringResource(R.string.from_to_through, shortMonthLabel(snooze.from), shortMonthLabel(snooze.through))
                val color = if (snooze.removed) ur.muted else ur.snooze
                Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 16.dp, end = 6.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(said, color = if (snooze.removed) ur.muted else ur.text, style = MaterialTheme.typography.bodyLarge, textDecoration = if (snooze.removed) TextDecoration.LineThrough else null)
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            Icon(Icons.Filled.Bedtime, null, Modifier.size(13.dp), tint = color)
                            Text(stringResource(R.string.category_snoozed), color = color, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold)
                        }
                        if (snooze.pending && view.marks) NotApplied()
                    }
                    if (snooze.removed) Text(stringResource(R.string.assistant_removed), Modifier.padding(end = 10.dp), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
                    else TextButton({ view.snooze(id, snooze.from, snooze.through, false) }, contentPadding = PaddingValues(horizontal = 10.dp)) {
                        Text(stringResource(R.string.end_snooze), color = ur.accent, fontWeight = FontWeight.SemiBold)
                    }
                }
                if (i < snoozes.lastIndex || entries.isNotEmpty()) Hairline(start = 16.dp)
            }
            entries.forEachIndexed { i, entry ->
                val through = entry.through
                val said = when (through) {
                    null -> monthLabel(entry.from)
                    entry.from -> stringResource(R.string.only_month, monthLabel(entry.from))
                    else -> stringResource(R.string.from_to_through, shortMonthLabel(entry.from), shortMonthLabel(through))
                }
                // A month or a few: what each asks for, without "Each month" under "Only March".
                val words = if (through != null && view.base.addsUp(id, entry.from)) null else targetWords(entry.words)
                Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 16.dp, end = 6.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(said, color = if (entry.removed) ur.muted else ur.text, style = MaterialTheme.typography.bodyLarge, textDecoration = if (entry.removed) TextDecoration.LineThrough else null)
                        if (words != null && !entry.removed) Text(words, color = ur.muted, style = MaterialTheme.typography.bodySmall)
                        if ((entry.pending || entry.removed) && view.marks) NotApplied()
                    }
                    if (entry.removed) Text(stringResource(R.string.assistant_removed), Modifier.padding(end = 10.dp), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
                    else {
                        val amount = view.money(entry.amount)
                        Text(amount, Modifier.spokenAmounts(amount), color = ur.text, style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold)
                        TextButton({ view.remove(id, entry) }, contentPadding = PaddingValues(horizontal = 10.dp)) { Text(stringResource(R.string.common_remove), color = ur.accent, fontWeight = FontWeight.SemiBold) }
                    }
                }
                if (i < entries.lastIndex) Hairline(start = 16.dp)
            }
        }
    }
}

/** By a change that isn't saved yet. */
@Composable
private fun NotApplied() = Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
    ChangedMark()
    Text(stringResource(R.string.not_applied), color = ur.accent, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold)
}

/** What it usually spends against its target, and raising the target to it; how later months count everyday spending is chosen here too. */
@Composable
private fun RecentMonths(view: PlannerView, category: JSONObject, usual: PlanUsual) {
    val id = category.text("id")
    val next = shiftMonth(view.current, 1)
    val raise = PlanAmounts.usualTarget(usual.amount)
    val masked = amountsMasked()
    val scale = usual.months.maxOfOrNull { maxOf(it.spent, it.target) }?.coerceAtLeast(1) ?: 1
    Column {
        CardHeading(stringResource(R.string.recent_months))
        ListCard {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                BesideOrUnder(Modifier.fillMaxWidth(), start = {
                    Column {
                        Text(stringResource(R.string.usually_spends), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                        val amount = view.money(usual.amount)
                        Text(amount, Modifier.spokenAmounts(amount), color = ur.text, style = MaterialTheme.typography.titleMedium.merge(Tabular), fontWeight = FontWeight.Bold)
                    }
                }) { if (usual.overRunning > 0) Text(if (usual.overRunning == 1) stringResource(R.string.over_its_target_last_month) else countText(R.plurals.over_its_target_count_months_running, usual.overRunning), color = ur.warning, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold) }
                if (PlannerRules.plannable(category) && view.base.addsUp(id, next) && raise > view.base.target(id, next))
                    SecondaryButton(stringResource(R.string.raise_the_target_to_amount, view.money(raise)), { view.add(PlanEdit.Target(id, next, null, raise)) }, Modifier.fillMaxWidth())
                val label = stringResource(R.string.plan_everyday_spending)
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(label, color = ur.muted, style = MaterialTheme.typography.bodySmall)
                    Segmented(listOf("targets" to stringResource(R.string.as_targets_ask), "usual" to stringResource(R.string.as_recent_months_went)), view.state.spending, { view.state.spending = it }, Modifier.semantics { contentDescription = label })
                }
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    usual.months.forEach { m ->
                        val over = m.target > 0 && m.spent > m.target
                        val track = ur.zeroSoft; val bar = if (over) ur.warning else ur.positive; val tick = ur.text
                        val ltr = LocalLayoutDirection.current == LayoutDirection.Ltr
                        Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(shortMonthLabel(m.month), Modifier.weight(1f), color = ur.text, style = MaterialTheme.typography.bodyMedium)
                                val spent = view.money(m.spent)
                                Text(spent, Modifier.spokenAmounts(spent), color = if (over) ur.warning else ur.text, style = MaterialTheme.typography.bodyMedium.merge(Tabular), fontWeight = FontWeight.SemiBold)
                                val target = if (m.target > 0) " / " + view.money(m.target) else " / —"
                                Text(target, Modifier.spokenAmounts(target), color = ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular))
                            }
                            // The bars are a chart: hidden with the amounts.
                            if (!masked) Box(Modifier.fillMaxWidth().height(8.dp).clip(RoundedCornerShape(4.dp)).drawBehind {
                                drawRect(track)
                                val w = size.width * (m.spent.coerceAtLeast(0).toFloat() / scale)
                                drawRect(bar, Offset(if (ltr) 0f else size.width - w, 0f), Size(w, size.height))
                                if (m.target > 0) { val x = size.width * (m.target.toFloat() / scale); drawRect(tick, Offset((if (ltr) x else size.width - x) - 1.dp.toPx(), 0f), Size(2.dp.toPx(), size.height)) }
                            })
                        }
                    }
                }
            }
        }
    }
}

/** What's expected to go out of it from today, and how the Forecast counts its target where there's a choice. */
@Composable
private fun ExpectedSpending(view: PlannerView, id: String, treatment: JSONObject?) {
    val lines = remember(view.plan, id) { view.plan.expectedLines(id) }
    val field = treatment?.takeIf { !it.optBoolean("stale") && (it.optBoolean("offer") || it.text("saved").isNotEmpty() && it.text("suppressed").isNotEmpty()) }
    if (lines.isEmpty() && field == null) return
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        CardHeading(stringResource(R.string.expected_from_today))
        if (field != null) {
            val saved = field.text("saved").ifEmpty { "automatic" }
            ForecastTreatmentField(field, PlanSteps.treatment(view.state.steps, id) ?: saved, view.currency) { view.treat(id, it, saved) }
        }
        if (lines.isNotEmpty()) ListCard {
            lines.forEachIndexed { i, line ->
                val at = when (line.kind) {
                    PlanExpectedLine.Kind.Rest -> stringResource(R.string.rest_of_month, monthLabel(view.current))
                    PlanExpectedLine.Kind.EachMonth -> stringResource(R.string.each_month)
                    PlanExpectedLine.Kind.Month -> monthLabel(line.item.date.take(7))
                    PlanExpectedLine.Kind.Dated -> Money.date(line.item.date)
                }
                ListRow(at, subtitle = Money.own(PlannerRules.expectedWords(line.item)), value = view.money(line.item.amount), divider = i < lines.lastIndex)
            }
        }
    }
}
