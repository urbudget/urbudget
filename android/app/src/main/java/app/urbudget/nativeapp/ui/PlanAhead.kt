package app.urbudget.nativeapp.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.BudgetPlan
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.PlanDay
import app.urbudget.nativeapp.PlanDayFigure
import app.urbudget.nativeapp.PlanDayItem
import app.urbudget.nativeapp.PlanDays
import app.urbudget.nativeapp.PlanEdit
import app.urbudget.nativeapp.PlanEditing
import app.urbudget.nativeapp.PlanOutlook
import app.urbudget.nativeapp.PlanRow
import app.urbudget.nativeapp.PlanSay
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.barLabel
import app.urbudget.nativeapp.detail
import app.urbudget.nativeapp.monthAbbrev
import kotlinx.coroutines.delay
import org.json.JSONObject
import java.time.YearMonth

/*
 * The months ahead on a phone (Requests 72 and 73), made for one: a sentence that says how they stand, a
 * bar for what each month leaves, and under them only what's different this year. Sliding along the
 * bars, or swiping the page, opens a month. An open Fold has the year on one side and the month on the
 * other. What's changed comes up over the page's foot (PlanAheadEditors.kt), the bars still in view.
 */

@Composable
internal fun PlanAhead(view: PlannerView, layout: PlanLayout, page: PageState<BudgetPlan>, /** Where the half that lies on a table begins. */ table: Dp?, room: Dp, back: () -> Unit,
                       foot: @Composable (Modifier, over: Dp, clear: Boolean) -> Unit) {
    val state = view.state
    val editor = state.editor
    val direction = LocalLayoutDirection.current
    // The month beside the year until one is picked: the one the year's sentence is about when it opens.
    val beside = rememberSaveable { view.plan.outlook.month ?: view.plan.outlook.months.firstOrNull()?.month.orEmpty() }
    // Where the months were scrolled to, for coming back to them from a category's own page.
    val places = rememberSaveableStateHolder()
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val height = maxHeight
        val bar = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
        // The sentence and the bars go in the page, and scroll with it, where they'd leave it no room.
        val scrolls = table == null && (largeText() || height < 540.dp)
        if (layout is PlanLayout.Sides) {
            val months = view.plan.outlook.months
            val month = state.at?.takeIf { at -> months.any { it.month == at } } ?: months.firstOrNull { it.month == beside }?.month ?: months.firstOrNull()?.month
            Row(Modifier.fillMaxSize()) {
                Column(Modifier.width(layout.split.list).fillMaxHeight()) {
                    PlanTop(view, null, view.leave)
                    Box(Modifier.weight(1f)) {
                        val head = rememberFoldingHead().takeIf { !scrolls }
                        UnderHead(head, { PlanHead(view, null, month, Modifier.padding(horizontal = Gutter), folds = head) }) {
                            PlanYearPage(view, page, head = scrolls, lit = month, foot = room)
                        }
                        foot(Modifier.matchParentSize(), 0.dp, true)
                    }
                }
                Spacer(Modifier.width(layout.split.gap))
                // What's being changed stands over the page, which keeps its place and lights what the change did.
                Box(Modifier.weight(1f).fillMaxHeight()) {
                    AnimatedContent(state.focus, Modifier.fillMaxSize().then(if (editor != null) Modifier.clearAndSetSemantics {} else Modifier), transitionSpec = { deeper(targetState != null, direction) }, label = "side") { focus ->
                        val category = focus?.let(view.categories::get)
                        if (category != null) CategoryPlanPage(view, category, rememberLazyListState(), rememberLazyListState(), page, 0.dp, null) { state.focus = null }
                        else places.SaveableStateProvider(focus ?: "months") { PlanMonths(view, page, month, head = scrolls) }
                    }
                    AnimatedContent(editor, Modifier.fillMaxSize(), transitionSpec = { deeper(targetState != null, direction) }, label = "editor", contentKey = { it != null }) { open ->
                        if (open != null) CompositionLocalProvider(LocalSheetPane provides true, LocalEditorRoom provides height - bar) {
                            Box(Modifier.fillMaxSize().background(ur.bg).pointerInput(Unit) {}.navigationBarsPadding().testTag("planner-panel")) { UrSheet({ if (open.typing) open.typing = false else view.cancel() }) { PlanAheadEditor(view, open) } }
                        }
                    }
                }
            }
        } else {
            var panel by remember { mutableStateOf(0.dp) }
            val over = if (editor != null) panel else 0.dp
            AnimatedContent(state.focus, Modifier.fillMaxSize(), transitionSpec = { deeper(targetState != null, direction) }, label = "planner") { focus ->
                val category = focus?.let(view.categories::get)
                if (category != null) CategoryPlanPage(view, category, rememberLazyListState(), rememberLazyListState(), page, maxOf(over, room), null, back)
                else places.SaveableStateProvider(focus ?: "months") { Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
                    if (table == null) {
                        PlanTop(view, state.at, back)
                        val head = rememberFoldingHead().takeIf { !scrolls }
                        UnderHead(head, { PlanHead(view, state.at, state.at, Modifier.padding(horizontal = Gutter), folds = head) }, Modifier.weight(1f)) {
                            PlanPager(view, page, year = true, head = scrolls, first = null, maxOf(over, room))
                        }
                    } else {
                        // Standing on a table: the bars on the half to look at, the page on the half to touch.
                        Column(Modifier.fillMaxWidth().height(table), horizontalAlignment = Alignment.CenterHorizontally) {
                            PlanTop(view, state.at, back)
                            PlanHead(view, state.at, state.at, Modifier.weight(1f).padding(horizontal = Gutter).padding(bottom = 12.dp), fills = true)
                        }
                        PlanPager(view, page, year = true, head = scrolls, first = null, maxOf(over, room), Modifier.weight(1f))
                    }
                } }
            }
            PlanAheadSheet(view, editor, Modifier.align(Alignment.BottomCenter).navigationBarsPadding(), max = (if (table != null) height - table else height - 56.dp) - bar, flat = table != null) { panel = it }
            foot(Modifier.matchParentSize(), over, editor == null)
        }
    }
}

/** [page] under [top], which folds as it scrolls; with no [head], the page has the bars in it. */
@Composable
private fun UnderHead(head: FoldingHead?, top: @Composable () -> Unit, modifier: Modifier = Modifier, page: @Composable () -> Unit) {
    if (head == null) Box(modifier) { page() } else CompositionLocalProvider(LocalFoldingHead provides head) { FoldingPage(head, modifier, top, page) }
}

/** The head over the page, for its lists to say how far they've scrolled. */
private val LocalFoldingHead = staticCompositionLocalOf<FoldingHead?> { null }

@Composable
private fun PlanTop(view: PlannerView, month: String?, back: () -> Unit) = PhoneTopBar(month?.let { monthLabel(it) } ?: stringResource(R.string.plan_ahead), onBack = back) {
    RoundIconButton(Icons.Outlined.Add, stringResource(R.string.save_up_for_something), { view.open(PlanEditing.Save, "") }, tint = ur.accent)
}

// ---------- The sentence and the bars ----------

/** How the months ahead stand, or [month], in a sentence. */
@Composable
private fun PlanSaid(view: PlannerView, month: String?, modifier: Modifier = Modifier, folds: FoldingHead? = null) {
    val masked = amountsMasked()
    val say = remember(view.plan, view.categories, month, view.currency, masked, languageKey()) { PlanSay.of(view.plan, month, view.currency, view::name) }
    PlanSentence(say, waiting = view.trial != null, modifier = modifier, folds = folds) { act ->
        when (act) {
            is PlanSay.Act.Cover -> view.add(PlanEdit.Raise(act.gap.categoryId, act.gap.from, act.gap.month, act.gap.perMonth))
            PlanSay.Act.Income -> view.editIncome(view.current)
        }
    }
}

/** The sentence for [month], or for them all, over a card of the bars with [lit] in the light; [fills]: the bars take what height is left. [folds]: it gets smaller as the page scrolls. */
@Composable
private fun PlanHead(view: PlannerView, month: String?, lit: String?, modifier: Modifier = Modifier, fills: Boolean = false, folds: FoldingHead? = null) {
    val outlook = view.plan.outlook
    val masked = amountsMasked()
    val accent = ur.accent; val good = ur.positive; val low = ur.warning
    val bars = remember(view.plan, view.categories, masked, languageKey(), accent, good, low) {
        outlook.months.map { m ->
            val value = m.left ?: m.planned
            PlanBar(m.month, value, if (m.left == null) accent else if (value < 0) low else good, barLabel(value), PlanSay.of(view.plan, m.month, view.currency, view::name).title,
                warns = m.verdict == PlanOutlook.Verdict.Short)
        }
    }
    val at = outlook.months.indexOfFirst { it.month == lit }.takeIf { it >= 0 }
    val picked = { i: Int, done: Boolean -> view.state.sliding = !done; pick(view, outlook.months[i].month) }
    val dropped = { view.state.sliding = false }
    Column(modifier.widthIn(max = ReadableWidth), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        PlanSaid(view, month, folds = folds)
        ListCard(if (fills) Modifier.weight(1f, fill = false) else Modifier) {
            Column(Modifier.padding(start = 12.dp, end = 12.dp, top = 11.dp, bottom = 8.dp)) {
                Box(Modifier.foldsAway(folds).padding(bottom = 8.dp)) { BarsCaption(view, month) }
                if (fills) BoxWithConstraints(Modifier.weight(1f, fill = false)) { PlanBars(bars, at?.let { it..it }, height = (maxHeight - BarNames).coerceIn(80.dp, 260.dp), fades = month != null, drop = dropped) { _, to, done -> picked(to, done) } }
                else PlanBars(bars, at?.let { it..it }, fades = month != null, folds = folds, drop = dropped) { _, to, done -> picked(to, done) }
            }
        }
    }
}

/** A month picked on the bars. What's being changed goes along to it; beside the year, it takes the place of a category's own page. */
private fun pick(view: PlannerView, month: String) {
    val state = view.state
    if (state.at == month && state.focus == null) return
    val editing = state.editor?.takeIf { it.kind == PlanEditing.Month && state.focus == null }?.categoryId
    if (editing != null) view.edit(editing, month) else { if (state.editor != null) view.cancel(); state.focus = null; state.at = month }
}

/** What the bars are, and what's left to assign by the month: "Left over each month", "$2,400 unassigned by May". */
@Composable
private fun BarsCaption(view: PlannerView, month: String?) {
    val outlook = view.plan.outlook
    val known = outlook.usual.income != null || outlook.months.any { it.left != null }
    val by = month ?: view.plan.months.lastOrNull { it.planned }?.month
    val free = by?.let { view.plan.month(it)?.unassigned }
    BesideOrUnder(Modifier.fillMaxWidth(), gap = 8.dp, startLines = 1, start = {
        Text(stringResource(if (known) R.string.left_over_each_month else R.string.planned_each_month), color = ur.text, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold)
    }) {
        if (by != null && free != null) stringResource(R.string.amount_unassigned_by_month, Money.trimmed(free - free % 100, view.currency), monthAbbrev(by)).let {
            Text(it, Modifier.spokenAmounts(it), color = if (free < 0) ur.negative else ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular), maxLines = 1)
        }
    }
}

// ---------- The pages ----------

/** The year, then each month, a swipe apart; beside the year ([year] false) there are only the months, on [first] until one is picked. */
@Composable
private fun PlanPager(view: PlannerView, page: PageState<BudgetPlan>, year: Boolean, head: Boolean, first: String?, foot: Dp, modifier: Modifier = Modifier) {
    val state = view.state
    val months = view.plan.outlook.months
    val lead = if (year) 1 else 0
    val shown = state.at ?: first
    val target = months.indexOfFirst { it.month == shown }.let { if (it < 0) 0 else it + lead }
    val pager = rememberPagerState(target) { months.size + lead }
    // A finger's swipe says which page it's on; anything else moves the pages here.
    var swiped by remember { mutableStateOf(false) }
    LaunchedEffect(pager) { pager.interactionSource.interactions.collect { if (it is DragInteraction.Start) swiped = true } }
    val turn by rememberUpdatedState { at: Int ->
        val month = months.getOrNull(at - lead)?.month
        if (month != shown) {
            // Swiping away from what's being changed is being done with it.
            if (state.editor != null) view.cancel()
            state.at = month
        }
    }
    // A swipe owns the pager until it settles. Its predicted destination can change
    // repeatedly, including on a canceled swipe. Only the final page changes the plan.
    LaunchedEffect(pager) {
        snapshotFlow { swiped && !pager.isScrollInProgress }.collect { settled ->
            if (settled) {
                swiped = false
                turn(pager.settledPage)
            }
        }
    }
    // A bar selection is direct navigation. Never blank the page or scroll through
    // intermediate months. While scrubbing the bars, wait for the finger to rest.
    LaunchedEffect(target, state.sliding) {
        if (state.sliding) delay(RestsAfter)
        if (!swiped && pager.settledPage != target) pager.scrollToPage(target)
    }
    val folding = LocalFoldingHead.current
    if (folding != null) {
        LaunchedEffect(folding, pager, months) { snapshotFlow { pager.currentPage }.collect { folding.front = if (it < lead) "" else months.getOrNull(it - lead)?.month } }
        LaunchedEffect(folding, pager) { snapshotFlow { pager.settledPage }.collect { withFrameNanos { }; folding.openIfRoomy() } }
    }
    HorizontalPager(pager, modifier.fillMaxWidth().testTag("plan-pages"), key = { if (it < lead) "year" else months[it - lead].month }) { at ->
        val month = months.getOrNull(at - lead)
        if (month == null) PlanYearPage(view, page, head, lit = null, foot) else PlanMonthPage(view, page, month, head, bars = year, foot)
    }
}

/** How long a finger sliding along the bars rests on a month before its page shows. */
private const val RestsAfter = 140L

/** The far side: a month, and the ones either side of it. */
@Composable
private fun PlanMonths(view: PlannerView, page: PageState<BudgetPlan>, month: String?, head: Boolean) {
    val months = view.plan.outlook.months
    val at = months.indexOfFirst { it.month == month }
    if (month != null) Column(Modifier.fillMaxSize()) {
        PhoneTopBar(center = { Text(monthLabel(month), Modifier.semantics { heading() }, color = ur.text, style = MaterialTheme.typography.titleLarge, maxLines = 1) },
            leading = { RoundIconButton(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, stringResource(R.string.month_previous), { view.state.at = months[at - 1].month }, enabled = at > 0) }) {
            RoundIconButton(Icons.AutoMirrored.Outlined.KeyboardArrowRight, stringResource(R.string.month_next), { view.state.at = months[at + 1].month }, enabled = at in 0 until months.lastIndex)
        }
        val folds = rememberFoldingHead().takeIf { !head }
        UnderHead(folds, { PlanSaid(view, month, Modifier.padding(horizontal = Gutter).padding(bottom = 4.dp), folds) }, Modifier.weight(1f)) {
            PlanPager(view, page, year = false, head, first = month, 0.dp)
        }
    }
}

/** A page's list, its rows up to a readable width. [head]: the bars are in it, which come back into view at its top when the window turns too low for them over it. */
@Composable
private fun PlanPageList(page: PageState<BudgetPlan>, /** Its month, or none for them all. */ month: String, head: Boolean, foot: Dp, tag: String, content: LazyListScope.() -> Unit) {
    val list = rememberLazyListState()
    LocalFoldingHead.current?.let { over -> DisposableEffect(over, month, list) { over.put(month, list); onDispose { over.drop(month, list) } } }
    LaunchedEffect(head) { if (head && list.firstVisibleItemIndex <= 1 && list.firstVisibleItemScrollOffset == 0) list.scrollToItem(0) }
    LazyColumn(Modifier.fillMaxSize().testTag(tag), list, PaddingValues(start = Gutter, end = Gutter, top = 4.dp, bottom = foot + footRoom()), horizontalAlignment = Alignment.CenterHorizontally) {
        page.error?.let { item(key = "error") { PageError(it, page.retry) } }
        content()
    }
}

/** How many of a month's differences show before the rest fold away. */
private const val MostNotes = 4

/** Every month: only what's different, and what a usual one comes to. [lit]: the month open beside it. */
@Composable
private fun PlanYearPage(view: PlannerView, page: PageState<BudgetPlan>, head: Boolean, lit: String?, foot: Dp) {
    val state = view.state
    val outlook = view.plan.outlook
    // The months whose every difference shows.
    var unfolded by rememberSaveable { mutableStateOf(emptyList<String>()) }
    class Line(val month: String, val note: PlanOutlook.Note?, val first: Boolean, val more: Int = 0)
    val lines = remember(outlook, unfolded) {
        outlook.months.flatMap { m ->
            val notes = m.notes.filter { !it.told }
            val all = notes.size <= MostNotes || m.month in unfolded
            val shown = if (all) notes else notes.take(MostNotes - 1)
            shown.mapIndexed { i, note -> Line(m.month, note, first = i == 0) } + if (all) emptyList() else listOf(Line(m.month, null, first = false, more = notes.size - shown.size))
        }
    }
    val different = stringResource(R.string.whats_different)
    val usual = stringResource(R.string.a_usual_month)
    PlanPageList(page, "", head, foot, "plan-year") {
        if (head) item(key = "head") { PlanHead(view, null, lit) }
        rowsHeading("different", different)
        if (lines.isEmpty()) item(key = "same") { CardRow(first = true, last = true) { Text(stringResource(R.string.every_month_looks_the_same), Modifier.padding(16.dp), color = ur.text2, style = MaterialTheme.typography.bodyMedium) } }
        lines.forEachIndexed { i, line ->
            item(key = "${line.month} ${if (line.note == null) "more" else line.note.categoryId ?: "income"}", contentType = line.note == null) {
                CardRow(i == 0, i == lines.lastIndex, Modifier.litWhenChanged(line.note, on = lit == line.month)) {
                    if (line.note != null) PlanNoteRow(line.note, line.month, line.first, view.currency, view::name) { pick(view, line.month) }
                    else Text(countText(R.plurals.widget_more_bills, line.more), Modifier.fillMaxWidth().clickable(role = Role.Button) { unfolded = unfolded + line.month }.heightIn(min = 44.dp).wrapContentHeight().padding(start = 68.dp, end = 16.dp),
                        color = ur.accent, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
                }
            }
        }
        rowsHeading("usual-heading", usual)
        item(key = "usual") {
            val spending = view.plan.usual.isNotEmpty() || state.spending == "usual"
            ListCard(pageItem().widthIn(max = ReadableWidth)) {
                PlanFigureRow(buildList {
                    add(PlanAmountFigure(stringResource(R.string.schedules_coming_in), outlook.usual.income?.let(view::money) ?: "–") { view.editIncome(view.current) })
                    add(PlanAmountFigure(stringResource(R.string.planned_amount_label), view.money(outlook.usual.planned)))
                    outlook.usual.left?.let { add(PlanAmountFigure(stringResource(R.string.left_over), view.money(it), if (it < 0) ur.warning else ur.positive)) }
                })
                if (spending) {
                    Hairline(start = 16.dp)
                    BesideOrUnder(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), start = { Text(stringResource(R.string.plan_everyday_spending), color = ur.text, style = MaterialTheme.typography.bodyMedium) }) { SpendingChip(state) }
                }
            }
        }
    }
}

/** A month: what comes in and what's planned, then what's different and every category, or its days. [bars]: its page has them, rather than the year beside it. */
@Composable
private fun PlanMonthPage(view: PlannerView, page: PageState<BudgetPlan>, month: PlanOutlook.Month, head: Boolean, bars: Boolean, foot: Dp) {
    val state = view.state
    val days = if (state.byDay) rememberDays(view, month.month, view.plan.steps) else null
    val rows = view.plan.month(month.month)?.rows.orEmpty()
    val notes = remember(month) { month.notes.filter { it.categoryId != null }.associateBy { it.categoryId!! } }
    val categories = remember(rows, notes, view.groups, state.untargeted) { MonthCategories.of(view.groups, rows, notes, month, view.categories, state.untargeted) }
    val different = stringResource(R.string.different_in_month, Money.monthName(YearMonth.parse(month.month)))
    PlanPageList(page, month.month, head, foot, "plan-month") {
        if (head) item(key = "head") { if (bars) PlanHead(view, month.month, month.month) else PlanSaid(view, month.month) }
        item(key = "figures") {
            ListCard(pageItem().padding(top = 12.dp).widthIn(max = ReadableWidth)) {
                PlanFigureRow(listOf(
                    // With no income yet, the budget's own is asked for first.
                    PlanAmountFigure(stringResource(R.string.schedules_coming_in), month.income?.let(view::money) ?: "–") { view.editIncome(if (month.income == null) view.current else month.month) },
                    PlanAmountFigure(stringResource(R.string.planned_amount_label), view.money(month.planned))))
            }
        }
        item(key = "show") {
            Segmented(listOf("categories" to stringResource(R.string.budget_template), "days" to stringResource(R.string.day_by_day)), if (state.byDay) "days" else "categories", { state.byDay = it == "days" },
                pageItem().padding(top = 14.dp).widthIn(max = ReadableWidth))
        }
        if (days != null) dayByDay(view, days)
        else {
            fun group(key: String, title: String, all: List<JSONObject>) {
                rowsHeading("group:$key", title)
                all.forEachIndexed { i, category ->
                    val id = category.text("id")
                    item(key = "category:$id", contentType = "category") {
                        val row = rows.getValue(id)
                        val open = state.editor?.let { it.kind == PlanEditing.Month && it.categoryId == id && it.from == month.month } == true
                        CardRow(i == 0, i == all.lastIndex, Modifier.litWhenChanged(row, on = open)) { PlanCategoryRow(category.text("name"), month.month, row, notes[id], view) { view.edit(id, month.month) } }
                    }
                }
            }
            if (categories.different.isNotEmpty()) group("different", different, categories.different)
            categories.groups.forEach { (name, all) -> group(name, Money.own(name), all) }
            if (categories.quiet > 0 || state.untargeted) item(key = "untargeted") {
                Text(if (state.untargeted) stringResource(R.string.hide_categories_without_a_target) else countText(R.plurals.show_count_without_a_target, categories.quiet),
                    pageItem().padding(top = 10.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button) { state.untargeted = !state.untargeted }.padding(horizontal = 14.dp, vertical = 12.dp),
                    color = ur.accent, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

/** A month's categories: what's different first, then the rest in their groups, less those that ask for nothing and have nothing, which are counted. */
private class MonthCategories(val different: List<JSONObject>, val groups: List<Pair<String, List<JSONObject>>>, val quiet: Int) {
    companion object {
        fun of(groups: List<Pair<String, List<JSONObject>>>, rows: Map<String, PlanRow>, notes: Map<String, PlanOutlook.Note>, month: PlanOutlook.Month, categories: Map<String, JSONObject>, untargeted: Boolean): MonthCategories {
            val different = month.notes.mapNotNull { it.categoryId }.filter { it in rows }.mapNotNull(categories::get)
            val rest = groups.map { (name, all) -> name to all.filter { it.text("id") in rows && it.text("id") !in notes } }
            fun quiet(category: JSONObject) = rows.getValue(category.text("id")).let { it.monthTarget == 0L && it.assigned == 0L && it.snoozedUntil == null }
            return MonthCategories(different, rest.map { (name, all) -> name to if (untargeted) all else all.filterNot(::quiet) }.filter { it.second.isNotEmpty() }, rest.sumOf { (_, all) -> all.count(::quiet) })
        }
    }
}

/** A category in a month: what differs or what it has, and what it's given. */
@Composable
private fun PlanCategoryRow(name: String, month: String, row: PlanRow, note: PlanOutlook.Note?, view: PlannerView, open: () -> Unit) {
    val detail = note?.detail(month, view.currency, row = true) ?: if (row.available != 0L) stringResource(R.string.available_amount, view.money(row.available)) else null
    val color = when {
        note == null -> if (row.available < 0) ur.negative else ur.muted
        note.kind == PlanOutlook.Note.Kind.Short || note.kind == PlanOutlook.Note.Kind.Snoozed -> noteColor(note)
        else -> ur.muted
    }
    val asleep = row.snoozedUntil != null && row.assigned == 0L
    val words = @Composable { modifier: Modifier ->
        Column(modifier, verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Text(Money.own(name), color = ur.text, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (detail != null) Text(detail, Modifier.spokenAmounts(detail), color = color, style = MaterialTheme.typography.bodySmall.merge(Tabular), maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
    val value = @Composable {
        if (asleep) Icon(Icons.Filled.Bedtime, stringResource(R.string.category_snoozed), Modifier.size(18.dp), tint = ur.snooze)
        else view.money(row.assigned).let {
            Text(it, Modifier.spokenAmounts(it), color = if (row.assigned == 0L) ur.muted else ur.text, style = MaterialTheme.typography.bodyMedium.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
        }
    }
    val line = Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = open).semantics(mergeDescendants = true) {}.heightIn(min = 52.dp).padding(horizontal = 16.dp, vertical = 8.dp)
    if (largeText()) Column(line, verticalArrangement = Arrangement.spacedBy(4.dp)) { words(Modifier); value() }
    else Row(line, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) { words(Modifier.weight(1f)); value() }
}

// ---------- Day by day ----------

private fun LazyListScope.dayByDay(view: PlannerView, page: PageState<PlanDays>) {
    val days = page.value
    page.error?.let { item(key = "days-error") { PageError(it, page.retry, Modifier.padding(top = 12.dp)) } }
    if (days == null) {
        if (page.error == null) item(key = "days-waiting") { DelayedSpinner(Modifier.fillMaxWidth().height(240.dp)) }
        return
    }
    if (days.noIncome) item(key = "days-income") { PlanIncomeAsk(view, pageItem().padding(top = 12.dp, bottom = 12.dp).widthIn(max = ReadableWidth)) }
    val balances = days.days.mapNotNull { it.balance }
    if (balances.isNotEmpty()) item(key = "days-figures") {
        Column(pageItem().padding(top = 12.dp).widthIn(max = ReadableWidth)) {
            ListCard {
                PlanFigureRow(listOf(
                    PlanAmountFigure(stringResource(R.string.report_lowest_point), view.money(balances.min()), if (balances.min() < 0) ur.negative else null),
                    PlanAmountFigure(stringResource(R.string.balance_at_the_end), view.money(balances.last()), if (balances.last() < 0) ur.negative else null)))
                if (!amountsMasked()) PlanBalanceLine(days, Modifier.padding(start = 12.dp, end = 12.dp, bottom = 10.dp))
            }
            Text(stringResource(R.string.your_budget_accounts_balance_with_whats_scheduled), Modifier.padding(start = 4.dp, end = 4.dp, top = 8.dp, bottom = 12.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall)
        }
    }
    val dated = days.days.flatMap { day -> day.items.mapIndexed { i, item -> Triple(day, item, i) } }
    val spread = days.figures.firstOrNull { it.note == PlanDayFigure.Note.Spread }
    dated.forEachIndexed { at, (day, item, i) ->
        item(key = "${day.date} $i", contentType = "day") { CardRow(at == 0, at == dated.lastIndex && spread == null) { PlanDayRow(view, day, item, first = i == 0, last = i == day.items.lastIndex) } }
    }
    if (spread != null) item(key = "days-spread") {
        CardRow(first = dated.isEmpty(), last = true) {
            ListRow(stringResource(spread.label), subtitle = stringResource(R.string.spread_evenly_over_the_days).replaceFirstChar { it.titlecase(Money.interfaceLocale) }, value = view.money(spread.amount))
        }
    }
}

/** Something dated in a month: its day, what it is, and the balance after it. */
@Composable
private fun PlanDayRow(view: PlannerView, day: PlanDay, item: PlanDayItem, first: Boolean, last: Boolean) {
    val balance = day.balance?.takeIf { last }
    val amount = if (item.amount > 0) Money.signed(item.amount, view.currency) else view.money(item.amount)
    val after = balance?.let { stringResource(R.string.balance_amount, view.money(it)) }
    val spoken = listOfNotNull(Money.dayMonth(day.date), item.name, amount, after).joinToString(", ")
    Row(Modifier.fillMaxWidth().clearAndSetSemantics { contentDescription = spokenAmounts(spoken) }.heightIn(min = 52.dp).padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(Money.count(day.date.takeLast(2).toLong()), Modifier.widthIn(min = 32.dp).alpha(if (first) 1f else 0f), color = ur.accent, style = MaterialTheme.typography.titleMedium.merge(Tabular), fontWeight = FontWeight.SemiBold)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Text(Money.own(item.name), color = ur.text, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (after != null) Text(after, color = if (balance < 0) ur.negative else ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular))
        }
        Text(amount, color = if (item.amount > 0) ur.positive else ur.text, style = MaterialTheme.typography.bodyMedium.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
    }
}
