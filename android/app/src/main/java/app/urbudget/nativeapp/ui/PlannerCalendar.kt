package app.urbudget.nativeapp.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.ScrollableDefaults
import androidx.compose.foundation.gestures.ScrollableState
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.CalendarMonth
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.FilterList
import androidx.compose.material.icons.outlined.GridOn
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.ShoppingCart
import androidx.compose.material.icons.outlined.UnfoldLess
import androidx.compose.material.icons.outlined.UnfoldMore
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.PathOperation
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.IntrinsicMeasurable
import androidx.compose.ui.layout.IntrinsicMeasureScope
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasurePolicy
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.ScrollAxisRange
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.horizontalScrollAxisRange
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.coerceAtLeast
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.BudgetPlan
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.MonthLimits
import app.urbudget.nativeapp.PlanCalendar
import app.urbudget.nativeapp.PlanCell
import app.urbudget.nativeapp.PlanEditing
import app.urbudget.nativeapp.PlanGroup
import app.urbudget.nativeapp.PlanLine
import app.urbudget.nativeapp.PlanPeriods
import app.urbudget.nativeapp.PlanRow
import app.urbudget.nativeapp.PlanShow
import app.urbudget.nativeapp.PlanTotal
import app.urbudget.nativeapp.PlannerRules
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.compactApart
import app.urbudget.nativeapp.compactMoney
import app.urbudget.nativeapp.monthAbbrev
import kotlin.math.floor
import kotlin.math.min

/*
 * The Budget calendar (Request 73): every category's months in a grid, the names standing at the
 * start while the months scroll sideways together. Each row draws only the months in view, so a
 * budget of many categories over three years scrolls as a short one does.
 */

// ---------- The months, side by side ----------

/**
 * Where the grid's months are scrolled to, for the header and every row at once: kept in months, not
 * pixels, so a phone that unfolds (wider squares, more of them) stays on the month it was on.
 */
@Stable
internal class GridScroll {
    private var at by mutableFloatStateOf(0f)
    private var room by mutableFloatStateOf(0f)
    private var count by mutableIntStateOf(0)
    var cell by mutableFloatStateOf(1f)
        private set
    private var placed: String? = null
    private val max: Float get() = (count - room / cell).coerceAtLeast(0f)
    private val month: Float get() = at.coerceIn(0f, max)
    val offset: Float get() = month * cell
    val range = ScrollAxisRange({ offset }, { max * cell })
    val state = ScrollableState { delta ->
        val was = month
        at = (was + delta / cell).coerceIn(0f, max)
        (at - was) * cell
    }
    /** The months at least partly in view. */
    val shown: IntRange by derivedStateOf(structuralEqualityPolicy()) {
        val first = floor(month).toInt()
        first..min(count - 1, floor(month + room / cell - .001f).toInt())
    }

    fun size(cell: Float, room: Float, count: Int) { this.cell = cell; this.room = room; this.count = count }
    /** Opens a [period] on this month with the one before it in view, or at its start without this month; once, so coming back to it stays put. */
    fun place(period: String, current: Int) { if (placed != period) { placed = period; at = (current - 1f).coerceAtLeast(0f) } }
    fun monthAt(x: Float): Int = floor((offset + x) / cell).toInt().coerceIn(0, (count - 1).coerceAtLeast(0))
    fun by(delta: Float) { state.dispatchRawDelta(delta) }
    suspend fun reveal(from: Int, through: Int) {
        val left = from * cell; val right = (through + 1) * cell
        val move = when { left < offset -> left - offset; right > offset + room -> min(right - offset - room, left - offset); else -> 0f }
        if (move != 0f) state.animateScrollBy(move)
    }
}

/**
 * A row's months, each [content] one thing a square's width, those in view alone: they slide as one with
 * every other row's. The one at [now], this month, stands on a tint that runs down the whole grid.
 */
@Composable
private fun MonthStrip(scroll: GridScroll, now: Int, modifier: Modifier = Modifier, content: @Composable (Int) -> Unit) {
    val shown = scroll.shown
    val tint = ur.accent.copy(alpha = .08f)
    Layout({ for (i in shown) key(i) { content(i) } }, modifier.clip(RectangleShape).drawBehind {
        if (now !in scroll.shown) return@drawBehind
        val start = now * scroll.cell - scroll.offset
        drawRect(tint, Offset(if (layoutDirection == LayoutDirection.Ltr) start else size.width - start - scroll.cell, 0f), Size(scroll.cell, size.height))
    }, remember(scroll) { StripPolicy(scroll) })
}

/** The row's names say how tall it is: the squares fill it, and ask for nothing themselves. */
private class StripPolicy(private val scroll: GridScroll) : MeasurePolicy {
    override fun MeasureScope.measure(measurables: List<Measurable>, constraints: Constraints): MeasureResult {
        val width = scroll.cell.toInt()
        val placed = measurables.map { it.measure(Constraints.fixed(width, constraints.maxHeight)) }
        return layout(constraints.maxWidth, constraints.maxHeight) {
            val first = scroll.shown.first
            placed.forEachIndexed { k, square -> square.placeRelative(((first + k) * scroll.cell - scroll.offset).toInt(), 0) }
        }
    }
    override fun IntrinsicMeasureScope.minIntrinsicWidth(measurables: List<IntrinsicMeasurable>, height: Int) = 0
    override fun IntrinsicMeasureScope.maxIntrinsicWidth(measurables: List<IntrinsicMeasurable>, height: Int) = 0
    override fun IntrinsicMeasureScope.minIntrinsicHeight(measurables: List<IntrinsicMeasurable>, width: Int) = 0
    override fun IntrinsicMeasureScope.maxIntrinsicHeight(measurables: List<IntrinsicMeasurable>, width: Int) = 0
}

// ---------- Colours and marks ----------

/** A state's colour: the app's own for a category's Available, and a grey for a month with no target. */
@Composable
internal fun planColor(cell: PlanCell): Color = when (cell) {
    PlanCell.Overspent -> ur.negative
    PlanCell.Underfunded -> ur.warning
    PlanCell.Overfunded -> ur.accent
    PlanCell.Funded -> ur.positive
    PlanCell.Snoozed -> ur.snooze
    PlanCell.None, PlanCell.Empty -> ur.muted.copy(alpha = .55f)
}

/** The corner of a square whose month has a change not applied yet: the top one at its end. */
private fun DrawScope.changedCorner(ltr: Boolean): Path {
    val side = 9.dp.toPx()
    val x = if (ltr) size.width else 0f
    return Path().apply { moveTo(x, 0f); lineTo(if (ltr) x - side else side, 0f); lineTo(x, side); close() }
}

/** The mark of a change not applied yet: a square's corner, on its own beside words. */
@Composable
internal fun ChangedMark(modifier: Modifier = Modifier) {
    val color = ur.accent
    val ltr = LocalLayoutDirection.current == LayoutDirection.Ltr
    Box(modifier.size(9.dp).drawBehind { drawPath(changedCorner(ltr), color) })
}

private val SquareCorner = 7.dp
private val SquareShape = RoundedCornerShape(SquareCorner)

/** How a square looks, whatever stands in it. */
private data class SquareLook(val cell: PlanCell, val planned: Boolean, val solid: Boolean, val changed: Boolean, val color: Color, val mark: Color, val outline: Color,
                              /** The moon in it, and its colour. */
                              val moon: Color?)

/**
 * The squares' pictures. A grid has hundreds of squares and only a few looks, so each look is drawn once
 * at the size it's shown and stamped from then on: rounded shapes drawn anew for every square took twice
 * as long as the rest of a frame together. Only used while drawing, which is one thread's work.
 */
private object SquareArt {
    private data class Fit(val look: SquareLook, val size: Size, val ltr: Boolean, val density: Float)
    private val kept = object : LinkedHashMap<Fit, ImageBitmap>(32, .75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Fit, ImageBitmap>?) = size > 64
    }

    fun DrawScope.stamp(look: SquareLook) {
        if (size.width < 1f || size.height < 1f) return
        drawImage(kept.getOrPut(Fit(look, size, layoutDirection == LayoutDirection.Ltr, density)) {
            ImageBitmap(size.width.toInt(), size.height.toInt()).also { CanvasDrawScope().draw(this, layoutDirection, Canvas(it), size) { paint(look) } }
        })
    }

    private fun DrawScope.paint(look: SquareLook) {
        val ltr = layoutDirection == LayoutDirection.Ltr
        val corner = CornerRadius(SquareCorner.toPx())
        val round = Path().apply { addRoundRect(RoundRect(Rect(Offset.Zero, size), corner)) }
        fun within(part: Path) = Path.combine(PathOperation.Intersect, round, part)
        if (look.cell == PlanCell.Empty) {
            val line = 1.dp.toPx()
            drawRoundRect(look.outline, Offset(line, line), Size(size.width - line * 2, size.height - line * 2), CornerRadius(6.dp.toPx()),
                style = Stroke(line, pathEffect = PathEffect.dashPathEffect(floatArrayOf(3.dp.toPx(), 3.dp.toPx()))))
        } else if (look.solid) drawPath(round, look.color, alpha = if (look.cell == PlanCell.None) (if (look.planned) .22f else .4f) else if (look.planned) .5f else 1f)
        else {
            drawPath(round, look.color, alpha = if (look.planned) .08f else .16f)
            val wide = 3.dp.toPx()
            val start = if (ltr) 0f else size.width - wide
            drawPath(within(Path().apply { addRect(Rect(start, 0f, start + wide, size.height)) }), look.color, alpha = if (look.planned) .5f else 1f)
        }
        if (look.planned && look.cell != PlanCell.Empty) clipPath(round) { hatch(if (look.solid) Color.White.copy(alpha = .3f) else look.color.copy(alpha = if (look.cell == PlanCell.None) .16f else .14f)) }
        if (look.moon != null) moon(look.moon)
        if (look.changed) drawPath(within(changedCorner(ltr)), look.mark)
    }

    /** A crescent in the middle: a circle with another taken out of it. */
    private fun DrawScope.moon(color: Color) {
        val r = minOf(6.dp.toPx(), size.minDimension * .36f)
        fun circle(at: Offset, radius: Float) = Path().apply { addOval(Rect(at, radius)) }
        val whole = circle(center, r)
        drawPath(Path.combine(PathOperation.Difference, whole, circle(center + Offset(r * .5f, -r * .42f), r * .86f)), color)
    }

    /** Fine lines across a planned month's square, as the desktop's are. */
    private fun DrawScope.hatch(color: Color) {
        var x = -size.height
        while (x < size.width) {
            drawLine(color, Offset(x, size.height), Offset(x + size.height, 0f), 1.dp.toPx())
            x += 6.dp.toPx()
        }
    }
}

/**
 * A square's fill: its state's colour, tinted behind a figure with a solid edge at its start, or solid
 * with none ([solid]); lighter for a later month, which is planned rather than happened. Ringed while [lit],
 * with the moon in it while its month is [asleep].
 */
@Composable
private fun Modifier.square(cell: PlanCell, planned: Boolean, solid: Boolean, changed: Boolean, lit: Boolean, asleep: Boolean = false): Modifier {
    val look = SquareLook(cell, planned, solid, changed, planColor(cell), ur.accent, ur.borderStrong,
        if (!asleep) null else if (solid && !planned) (if (ur.dark) ur.bg else Color.White) else ur.snooze)
    val ring = ur.text
    return drawBehind {
        with(SquareArt) { stamp(look) }
        if (lit) ring(ring)
    }
}

/** The ring round what's being changed. */
private fun DrawScope.ring(color: Color) {
    val line = 2.dp.toPx()
    drawRoundRect(color, Offset(line / 2, line / 2), Size(size.width - line, size.height - line), CornerRadius(SquareCorner.toPx() - line / 2), style = Stroke(line))
}

/** A square's colour as the legend shows it. */
@Composable
private fun Swatch(cell: PlanCell, planned: Boolean = false, changed: Boolean = false, solid: Boolean) {
    Box(Modifier.size(width = 24.dp, height = 18.dp).square(cell, planned, solid, changed, false, asleep = cell == PlanCell.Snoozed))
}

// ---------- The page ----------

/** A row of the grid as the list draws it. */
private sealed interface GridLine {
    val key: String
    data class Group(val group: PlanGroup) : GridLine { override val key get() = "group:${group.name}" }
    data class Category(val line: PlanLine, val group: String) : GridLine { override val key get() = "category:${line.id}" }
    data class Total(val total: PlanTotal, val last: Boolean) : GridLine { override val key get() = "total:${total.kind}" }
}

/** Months being marked with a long press and a drag along a category's row. */
private data class Mark(val categoryId: String, val start: Int, val at: Int) {
    val first get() = minOf(start, at)
    val last get() = maxOf(start, at)
}

/** The narrowest a square gets at the ordinary text size, and how tall the rows are. */
private val SquareWidth = 58.dp
private val RowHeight = 46.dp

@Composable
internal fun BudgetCalendar(view: PlannerView, list: LazyListState, scroll: GridScroll, page: PageState<BudgetPlan>, foot: Dp, crowded: Boolean, docked: Boolean, back: () -> Unit) {
    val state = view.state
    val editor = state.editor
    val editing = editor?.categoryId?.ifEmpty { null }
    // Told from the months drawn, here and below: a period just chosen shows the last one's until its own have come.
    val trim = view.plan.months.let { it.firstOrNull()?.month to it.lastOrNull()?.month } == PlanPeriods.of(PlanPeriods.presets.first(), view.current)
    val calendar = remember(view.plan, view.saved, view.groups, state.filter, editing, trim) {
        PlanCalendar.of(view.groups, view.plan, view.saved.takeIf { view.changed }, state.filter, editing, trim)
    }
    val lines = remember(calendar, state.folded) {
        buildList {
            calendar.groups.forEach { group ->
                add(GridLine.Group(group))
                if (group.name !in state.folded) group.categories.forEach { add(GridLine.Category(it, group.name)) }
            }
            calendar.totals.forEachIndexed { i, total -> add(GridLine.Total(total, i == calendar.totals.lastIndex)) }
        }
    }
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    var mark by remember { mutableStateOf<Mark?>(null) }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val low = maxHeight < ShortRoom
        val wide = maxWidth
        val scale = density.fontScale.coerceIn(1f, 1.6f)
        val names = (maxWidth * .3f).coerceIn(104.dp, 220.dp) * scale.coerceAtMost(1.25f)
        val months = (maxWidth - names - GridEdge).coerceAtLeast(SquareWidth)
        val least = SquareWidth * scale
        val count = calendar.months.size
        // Every month when they fit; otherwise as many as do and half of the next, which says there's more.
        val cell = if (least * count <= months) minOf(months / count, 116.dp) else months / (floor(months / least - .5f).coerceAtLeast(1f) + .5f)
        with(density) { scroll.size(cell.toPx(), months.toPx(), count) }
        val drawn = "${calendar.months.firstOrNull()?.month} ${calendar.months.lastOrNull()?.month}"
        scroll.place(drawn, calendar.current)
        LaunchedEffect(editor, editor?.from, editor?.end) {
            if (editor == null) return@LaunchedEffect
            val from = calendar.months.indexOfFirst { it.month == editor.from }
            val through = calendar.months.indexOfLast { it.month <= editor.end }
            if (from >= 0) scroll.reveal(from, maxOf(from, through))
        }
        // The row being changed stays in view over the panel at the page's foot.
        val target = if (editor?.kind == PlanEditing.Income) "total:${PlanTotal.Kind.Income}" else editing?.let { "category:$it" }
        LaunchedEffect(target, foot) { if (target != null && !docked) list.reveal(target, lines.indexOfFirst { it.key == target }) }
        val fit = count * scroll.cell
        CompositionLocalProvider(LocalFigures provides rememberTextMeasurer(256)) { GlassTop(Modifier.fillMaxSize().scrollable(scroll.state, Orientation.Horizontal, reverseDirection = ScrollableDefaults.reverseDirection(direction, Orientation.Horizontal, false))
            .semantics { horizontalScrollAxisRange = scroll.range }, soft = false, top = { // The months stand on the grid's own edge.
            // A phone on its side has no height to spare: the choices stand on the title's line.
            PhoneTopBar(stringResource(R.string.budget_calendar), onBack = back) { if (low && !crowded) Box(Modifier.width(wide * .64f)) { CalendarChoices(view, calendar) } }
            AnimatedVisibility(!low && !crowded, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) { CalendarChoices(view, calendar) }
            Row(Modifier.fillMaxWidth().height(44.dp).padding(end = GridEdge), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.width(names).padding(start = 8.dp)) { FoldAll(calendar, state) }
                MonthStrip(scroll, calendar.current, Modifier.weight(1f).fillMaxHeight()) { i ->
                    val month = calendar.months[i]
                    MonthHead(month.month, now = i == calendar.current, lit = editor != null && month.month >= editor.from && month.month <= editor.end || state.days == month.month,
                        open = if (month.empty) null else ({ view.showDays(month.month) }))
                }
            }
            PageProgress(page)
        }) {
            val room = glassRoom(list)
            LazyColumn(Modifier.fillMaxSize().heldBack(page).testTag("planner-grid"), list, PaddingValues(top = room, bottom = foot + footRoom())) {
                page.error?.let { item(key = "error") { PageError(it, page.retry, Modifier.padding(Gutter)) } }
                if (calendar.groups.isEmpty()) item(key = "empty") {
                    val said = when (state.filter) {
                        "attention" -> R.string.no_category_is_underfunded_or_overspent_in_this
                        "targets" -> R.string.no_category_has_a_target_in_this_period
                        else -> R.string.budget_empty_title
                    }
                    Text(stringResource(said), Modifier.fillMaxWidth().background(ur.surface).padding(horizontal = Gutter, vertical = 28.dp), color = ur.muted,
                        style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center)
                }
                items(lines, { it.key }, { it::class }) { line ->
                    Box(pageItem()) {
                        when (line) {
                            is GridLine.Group -> GroupRow(calendar, line.group, state.show, scroll, names, folded = line.group.name in state.folded) {
                                state.folded = if (line.group.name in state.folded) state.folded - line.group.name else state.folded + line.group.name
                            }
                            is GridLine.Category -> {
                                val id = line.line.id
                                val lit = when {
                                    mark?.categoryId == id -> mark!!.let { calendar.months[it.first].month to calendar.months[it.last].month }
                                    editing == id && editor?.kind == PlanEditing.Month -> editor.from to editor.end
                                    else -> null
                                }
                                CategoryRow(calendar, line.line, state.show, scroll, names, lit,
                                    view.currency, canMark = line.line.plannable, mark = { mark = it }, marked = {
                                        val done = mark
                                        mark = null
                                        if (done != null && done.first != done.last) view.edit(id, calendar.months[done.first].month, calendar.months[done.last].month)
                                    }, open = if (line.line.opens) ({ view.openPlan(id, fromCalendar = true) }) else null) { view.edit(id, it) }
                            }
                            is GridLine.Total -> TotalRow(calendar, line.total, scroll, names, view.currency, line.last,
                                editing = editor?.takeIf { it.kind == PlanEditing.Income && line.total.kind == PlanTotal.Kind.Income }?.from) { view.editIncome(it) }
                        }
                    }
                }
                item(key = "legend") { Box(pageItem()) { CalendarNotes(view, calendar) } }
            }
        } }
        // A drag that marks months goes on past the ones in view: near an edge the months slide under it.
        val marking = mark != null
        if (marking && fit > scroll.cell) LaunchedEffect(Unit) {
            while (true) { withFrameNanos {}; val m = mark ?: break; GridDrag.follow(scroll, m, calendar.current, density.density) { mark = it } }
        }
    }
}

/** The finger's place along the row while months are being marked. */
private object GridDrag {
    var x = 0f
    var room = 0f
    fun follow(scroll: GridScroll, mark: Mark, current: Int, density: Float, set: (Mark) -> Unit) {
        val edge = 34f * density
        val step = 7f * density
        if (x > room - edge) scroll.by(step) else if (x < edge) scroll.by(-step) else return
        val at = scroll.monthAt(x).coerceAtLeast(current + 1)
        if (at != mark.at) set(mark.copy(at = at))
    }
}

/** The room kept at the grid's end edge. */
private val GridEdge = 6.dp

/** Scrolls so the item [key] is whole between the page's top and what stands over its foot. */
private suspend fun LazyListState.reveal(key: String, index: Int) {
    if (index < 0) return
    val info = layoutInfo
    val item = info.visibleItemsInfo.firstOrNull { it.key == key }
    val end = info.viewportEndOffset - info.afterContentPadding
    when {
        item == null -> animateScrollToItem(index, -end / 3)
        item.offset < 0 -> animateScrollBy(item.offset.toFloat())
        item.offset + item.size > end -> animateScrollBy((item.offset + item.size - end).toFloat())
    }
}

// ---------- What the calendar shows ----------

/** The calendar's choices, each a chip with its menu: the months, what the squares show, which categories, and how everyday spending is planned. */
@Composable
private fun CalendarChoices(view: PlannerView, calendar: PlanCalendar) {
    val state = view.state
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = Gutter, vertical = 5.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        PeriodChip(view)
        ChoiceChip(Icons.Outlined.GridOn, stringResource(R.string.show_in_each_square), PlanShow.entries.map { MenuChoice(it.name, showName(it)) }, state.show.name) { state.show = PlanShow.valueOf(it) }
        ChoiceChip(Icons.Outlined.FilterList, stringResource(R.string.show_categories), PlanCalendar.filters.map { f ->
            MenuChoice(f, stringResource(when (f) { "targets" -> R.string.with_targets; "attention" -> R.string.bank_needs_attention; else -> R.string.view_all }),
                (calendar.counts[f] ?: 0).takeIf { f != "all" }, enabled = f == "all" || (calendar.counts[f] ?: 0) > 0)
        }, state.filter, active = state.filter != "all") { state.filter = it }
        if (view.saved.usual.isNotEmpty()) SpendingChip(state)
    }
}

@Composable
internal fun showName(show: PlanShow): String = stringResource(when (show) {
    PlanShow.Target -> R.string.target_label
    PlanShow.Available -> R.string.budget_available
    PlanShow.Assigned -> R.string.budget_assigned
    PlanShow.Spending -> R.string.report_spending
    PlanShow.Status -> R.string.status_label
})

/** How later months count everyday spending, for the calendar and every category's plan alike. */
@Composable
internal fun SpendingChip(state: PlannerState) =
    ChoiceChip(Icons.Outlined.ShoppingCart, stringResource(R.string.plan_everyday_spending), listOf(MenuChoice("targets", stringResource(R.string.as_targets_ask)),
        MenuChoice("usual", stringResource(R.string.as_recent_months_went))), state.spending, active = state.spending != "targets") { state.spending = it }

/** In a row that slides sideways: what's just been chosen is slid into view, with the row's margin beside it. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun Modifier.revealed(choice: Any?, chosen: Boolean): Modifier {
    val requester = remember { BringIntoViewRequester() }
    val size = remember { arrayOf(IntSize.Zero) }
    val margin = with(LocalDensity.current) { Gutter.toPx() }
    LaunchedEffect(choice, chosen) {
        if (!chosen) return@LaunchedEffect
        withFrameNanos {} // Its new words are laid out by then.
        requester.bringIntoView(Rect(-margin, 0f, size[0].width + margin, size[0].height.toFloat()))
    }
    return bringIntoViewRequester(requester).onSizeChanged { size[0] = it }
}

internal data class MenuChoice(val id: String, val label: String, val count: Int? = null, val enabled: Boolean = true)

/** A chip that says what's chosen and opens the choices, with [title] what the choice is for. */
@Composable
internal fun ChoiceChip(icon: ImageVector, title: String, choices: List<MenuChoice>, selected: String, active: Boolean = false, choose: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    var picked by remember { mutableStateOf(false) }
    val chosen = choices.firstOrNull { it.id == selected }?.label.orEmpty()
    Box(Modifier.revealed(selected, active || picked).semantics { contentDescription = title; stateDescription = chosen }) {
        FilterPill(chosen, active, { open = true }, icon)
        UrMenu(open, { open = false }) {
            MenuTitle(title)
            choices.forEach { choice -> MenuLine(choice, choice.id == selected) { open = false; picked = true; choose(choice.id) } }
        }
    }
}

@Composable
private fun MenuTitle(text: String) = Text(text, Modifier.padding(start = 18.dp, end = 18.dp, top = 8.dp, bottom = 4.dp).semantics { heading() }, color = ur.muted, style = MaterialTheme.typography.labelMedium)

@Composable
private fun MenuLine(choice: MenuChoice, chosen: Boolean, pick: () -> Unit) =
    UrMenuItem(text = { Text(choice.label, fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Normal) }, enabled = choice.enabled || chosen, trailingIcon = {
        Row(verticalAlignment = Alignment.CenterVertically) {
            choice.count?.let { Text("$it", color = ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular)) }
            if (chosen) Icon(Icons.Outlined.Check, null, Modifier.padding(start = 6.dp), tint = ur.accent)
        }
    }, onClick = pick)

/** The months shown: a period by name, or a first and last month chosen, up to three years. */
@Composable
internal fun PeriodChip(view: PlannerView) {
    val state = view.state
    var open by remember { mutableStateOf(false) }
    var picking by remember { mutableStateOf<String?>(null) }
    val title = stringResource(R.string.period_title)
    val chosen = periodName(state.preset)
    val (from, through) = view.period
    Box(Modifier.semantics { contentDescription = title; stateDescription = chosen }) {
        FilterPill(if (state.preset == PlanPeriods.CUSTOM) stringResource(R.string.from_to_through, shortMonthLabel(from), shortMonthLabel(through)) else chosen, false, { open = true }, Icons.Outlined.CalendarMonth)
        UrMenu(open, { open = false }) {
            MenuTitle(title)
            PlanPeriods.presets.forEach { preset -> MenuLine(MenuChoice(preset, periodName(preset)), preset == state.preset) { open = false; state.preset = preset } }
            if (state.preset == PlanPeriods.CUSTOM) MenuLine(MenuChoice(PlanPeriods.CUSTOM, chosen), true) { open = false }
            MenuDivider()
            listOf("from" to (R.string.date_from to from), "through" to (R.string.date_through to through)).forEach { (which, end) ->
                UrMenuItem(text = { Text(stringResource(end.first)) }, trailingIcon = { Text(shortMonthLabel(end.second), color = ur.accent, style = MaterialTheme.typography.bodyMedium) },
                    onClick = { open = false; picking = which })
            }
        }
    }
    picking?.let { which ->
        MonthPickerSheet(if (which == "from") from else through, { month ->
            picking = null
            state.choose(if (which == "from") PlanPeriods.from(month, view.period) else PlanPeriods.through(month, view.period))
        }, MonthLimits()) { picking = null }
    }
}

@Composable
private fun periodName(preset: String): String = stringResource(when (preset) {
    "next12" -> R.string.next_12_months
    "thisYear" -> R.string.this_year
    "nextYear" -> R.string.month_next_year
    "last12" -> R.string.range_last_12_months
    PlanPeriods.CUSTOM -> R.string.months_you_chose
    else -> R.string.last_3_months_and_the_next_12
})

/** Folds every group, or opens them all. */
@Composable
private fun FoldAll(calendar: PlanCalendar, state: PlannerState) {
    val names = calendar.groups.map { it.name }
    val all = names.isNotEmpty() && names.all { it in state.folded }
    IconButton({ state.folded = if (all) emptySet() else names.toSet() }) {
        Icon(if (all) Icons.Outlined.UnfoldMore else Icons.Outlined.UnfoldLess, stringResource(if (all) R.string.common_expand_all else R.string.common_collapse_all), Modifier.size(22.dp), tint = ur.text2)
    }
}

/** A month at the top of its column, this month in the accent colour: a tap shows it day by day. */
@Composable
private fun MonthHead(month: String, now: Boolean, lit: Boolean, open: (() -> Unit)?) {
    val fill by animateColorAsState(if (lit) ur.accentSoft else Color.Transparent, label = "month")
    val spoken = if (open != null) stringResource(R.string.show_month_day_by_day, monthLabel(month)) else monthLabel(month)
    Column(Modifier.fillMaxSize().padding(horizontal = 1.5.dp, vertical = 2.dp).clip(SquareShape).background(fill)
        .then(if (open != null) Modifier.clickable(role = Role.Button, onClick = open) else Modifier).clearAndSetSemantics { contentDescription = spoken; heading() },
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
        Text(monthAbbrev(month), color = if (now) ur.accent else ur.text, fontSize = 13.sp, lineHeight = 16.sp, fontWeight = if (now) FontWeight.ExtraBold else FontWeight.SemiBold, maxLines = 1)
        Text(month.take(4), color = if (now) ur.accent else ur.muted, fontSize = 10.sp, lineHeight = 12.sp, style = Tabular, maxLines = 1)
    }
}

@Composable
private fun GroupRow(calendar: PlanCalendar, group: PlanGroup, show: PlanShow, scroll: GridScroll, names: Dp, folded: Boolean, fold: () -> Unit) {
    val turn by animateFloatAsState(if (folded) (if (LocalLayoutDirection.current == LayoutDirection.Ltr) -90f else 90f) else 0f, label = "fold")
    val said = stringResource(if (folded) R.string.common_expand_all else R.string.common_collapse_all)
    Column(Modifier.fillMaxWidth().background(ur.surface2)) {
        Hairline()
        Row(Modifier.fillMaxWidth().heightIn(min = 42.dp).height(IntrinsicSize.Min).clickable(role = Role.Button, onClickLabel = said, onClick = fold).padding(end = GridEdge), verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.width(names).padding(start = 6.dp, end = 4.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Outlined.KeyboardArrowDown, null, Modifier.size(20.dp).rotate(turn), tint = ur.muted)
                Spacer(Modifier.width(2.dp))
                Text(Money.own(group.name), Modifier.semantics { heading() }, color = ur.text, fontSize = 14.sp, lineHeight = 17.sp, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            MonthStrip(scroll, calendar.current, Modifier.weight(1f).fillMaxHeight()) { i ->
                if (show == PlanShow.Status) {
                    val worst = PlannerRules.worst(group.categories.map { it.cells[i] })
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        if (worst != PlanCell.Empty) Box(Modifier.fillMaxWidth().padding(horizontal = 4.dp).height(5.dp).clip(RoundedCornerShape(3.dp))
                            .background(planColor(worst).copy(alpha = if (calendar.months[i].planned) .5f else 1f)))
                    }
                } else {
                    val (now, was) = remember(calendar, group, show, i) { calendar.total(group, show, i) }
                    val said = compactMoney((now ?: 0).toDouble())
                    Box(Modifier.fillMaxSize().figure(now, was, calendar.months[i].planned, strong = true, tone = show == PlanShow.Available)
                        .semantics { if (now != null) contentDescription = spokenAmounts(said) })
                }
            }
        }
        Hairline()
    }
}

/** Lays out the grid's figures: one for them all, which has most of them already (the same amounts come again and again). */
private val LocalFigures = staticCompositionLocalOf<TextMeasurer> { error("The calendar lays out its figures") }

private val Figure = Tabular.merge(TextStyle(fontSize = 13.sp, lineHeight = 16.sp, fontWeight = FontWeight.Medium))
private val StrongFigure = Figure.copy(fontWeight = FontWeight.Bold)
private val FormerFigure = Tabular.merge(TextStyle(fontSize = 10.sp, lineHeight = 12.sp, textDecoration = TextDecoration.LineThrough))

/**
 * An amount in the grid, compact, with what it was before the changes under it once they move it. It's
 * drawn into what it stands in, which says it in full to a screen reader: a grid has hundreds.
 */
@Composable
private fun Modifier.figure(now: Long?, was: Long?, planned: Boolean, strong: Boolean = false, tone: Boolean = false, muted: Boolean = false): Modifier {
    val figures = LocalFigures.current
    val moved = now != null && was != null && now != was
    val text = when { now == null -> "—"; moved -> compactApart(now, was!!); else -> compactMoney(now.toDouble()) }
    val before = if (moved) compactApart(was!!, now!!) else null
    val color = when { now == null || muted -> ur.muted; tone && now < 0 -> ur.negative; planned && !moved -> ur.text2; else -> ur.text }
    val faint = ur.muted
    val ltr = LocalLayoutDirection.current == LayoutDirection.Ltr
    return drawBehind {
        val main = figures.measure(text, if (moved || strong) StrongFigure else Figure, softWrap = false, maxLines = 1)
        val under = before?.let { figures.measure(it, FormerFigure, softWrap = false, maxLines = 1) }
        // Centred beside the square's edge, which stands at its start.
        val middle = size.width / 2 + (if (ltr) 1.dp else (-1).dp).toPx()
        val top = (size.height - main.size.height - (under?.size?.height ?: 0)) / 2
        drawText(main, color, Offset(middle - main.size.width / 2f, top))
        if (under != null) drawText(under, faint, Offset(middle - under.size.width / 2f, top + main.size.height))
    }
}

@Composable
private fun CategoryRow(calendar: PlanCalendar, line: PlanLine, show: PlanShow, scroll: GridScroll, names: Dp, lit: Pair<String, String>?, currency: String, canMark: Boolean,
                        mark: (Mark) -> Unit, marked: () -> Unit, open: (() -> Unit)?, edit: (String) -> Unit) {
    val fill by animateColorAsState(if (lit != null) ur.accentSoft else Color.Transparent, label = "row")
    val openPlan = stringResource(R.string.open_its_plan)
    Row(Modifier.fillMaxWidth().background(ur.surface).heightIn(min = RowHeight).height(IntrinsicSize.Min).padding(end = GridEdge), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width(names).fillMaxHeight().padding(horizontal = 3.dp, vertical = 1.5.dp).clip(SquareShape).background(fill)
            .then(if (open != null) Modifier.clickable(role = Role.Button, onClickLabel = openPlan, onClick = open) else Modifier).padding(start = 9.dp, end = 4.dp, top = 5.dp, bottom = 5.dp),
            contentAlignment = Alignment.CenterStart) {
            Text(Money.own(line.name), color = ur.text, fontSize = 14.sp, lineHeight = 17.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        val haptics = LocalHapticFeedback.current
        val ltr = LocalLayoutDirection.current == LayoutDirection.Ltr
        MonthStrip(scroll, calendar.current, Modifier.weight(1f).fillMaxHeight().then(if (!canMark) Modifier else Modifier.pointerInput(calendar, line.id, ltr) {
            // A long press and a drag along the row's later months marks them, to change or snooze together.
            var started: Mark? = null
            fun along(x: Float) = if (ltr) x else size.width - x
            detectDragGesturesAfterLongPress(onDragStart = { at ->
                val i = scroll.monthAt(along(at.x))
                GridDrag.x = along(at.x); GridDrag.room = size.width.toFloat()
                started = if (i > calendar.current) Mark(line.id, i, i) else null
                started?.let { haptics.performHapticFeedback(HapticFeedbackType.LongPress); mark(it) }
            }, onDragEnd = { if (started != null) marked() }, onDragCancel = { if (started != null) marked() }) { change, _ ->
                change.consume()
                val from = started ?: return@detectDragGesturesAfterLongPress
                GridDrag.x = along(change.position.x)
                val i = scroll.monthAt(GridDrag.x).coerceAtLeast(calendar.current + 1)
                if (i != from.at) { haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove); started = from.copy(at = i).also(mark) }
            }
        })) { i ->
            val month = calendar.months[i]
            Square(calendar, line, i, show, currency, lit != null && month.month >= lit.first && month.month <= lit.second) { edit(month.month) }
        }
    }
}

/** A category in a month: what's chosen for the squares, in its state's colour. */
@Composable
private fun Square(calendar: PlanCalendar, line: PlanLine, i: Int, show: PlanShow, currency: String, lit: Boolean, edit: () -> Unit) {
    val month = calendar.months[i]
    val row = month.rows[line.id]
    val was = calendar.was[i]?.rows?.get(line.id)
    val cell = line.cells[i]
    val moved = PlannerRules.moved(show, row, was, line.card)
    val language = languageKey() // The words are only written when a screen reader asks: again in a new language.
    val value = if (row == null) 0L else PlannerRules.figure(show, row, line.card)
    val asleep = PlannerRules.asleep(show, row)
    val none = show == PlanShow.Target && value == 0L && row?.hasTarget != true && !moved
    Box(Modifier.fillMaxSize().padding(horizontal = 1.5.dp, vertical = 1.5.dp).square(cell, month.planned, show == PlanShow.Status, moved, lit, asleep)
        .then(if (row == null || asleep || show == PlanShow.Status) Modifier else Modifier.figure(if (none) null else value, was?.let { PlannerRules.figure(show, it, line.card) }, month.planned,
            strong = show == PlanShow.Available && value < 0, tone = show == PlanShow.Available, muted = value == 0L))
        .then(if (row != null) Modifier.clip(SquareShape).clickable(role = Role.Button, onClick = edit) else Modifier)
        .clearAndSetSemantics { language.let { contentDescription = spokenSquare(calendar, line, i, row, was, currency) } })
}

/** A square as a screen reader says it: its category, month and state, its figures, and what its target was before a change. */
private fun spokenSquare(calendar: PlanCalendar, line: PlanLine, i: Int, row: PlanRow?, was: PlanRow?, currency: String): String {
    val month = calendar.months[i]
    val name = monthLabel(month.month)
    val state = PlannerRules.words(line.cells[i], month.planned)
    if (row == null) return Words[R.string.name_month_state, line.name, name, state]
    fun amount(cents: Long) = money(cents, currency)
    val target = amount(row.monthTarget).let { if (was != null && was.monthTarget != row.monthTarget) Words[R.string.amount_was_was, it, amount(was.monthTarget)] else it }
    return spokenAmounts(Words[if (line.card) R.string.name_month_state_target_target_assigned_assigned_2 else R.string.name_month_state_target_target_assigned_assigned,
        line.name, name, state, target, amount(row.assigned), amount(if (line.card) row.activity else row.spending), amount(row.available)])
}

/** A row of the month's totals over every category, whatever the calendar shows. */
@Composable
private fun TotalRow(calendar: PlanCalendar, total: PlanTotal, scroll: GridScroll, names: Dp, currency: String, last: Boolean, editing: String?, editIncome: (String) -> Unit) {
    val first = total.kind == PlanTotal.Kind.Targets
    val income = total.kind == PlanTotal.Kind.Income
    val label = stringResource(when (total.kind) {
        PlanTotal.Kind.Targets -> R.string.funding_targets
        PlanTotal.Kind.Assigned -> R.string.budget_assigned
        PlanTotal.Kind.Spending -> R.string.report_spending
        PlanTotal.Kind.Income -> R.string.report_income
        PlanTotal.Kind.Unassigned -> R.string.category_unassigned
    })
    Column(Modifier.fillMaxWidth().padding(top = if (first) 14.dp else 0.dp).background(ur.surface)) {
        if (first) Hairline()
        Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min).padding(end = GridEdge), verticalAlignment = Alignment.CenterVertically) {
            Text(label, Modifier.width(names).padding(start = 12.dp, end = 4.dp, top = 6.dp, bottom = 6.dp), color = if (total.kind == PlanTotal.Kind.Unassigned) ur.text else ur.text2,
                fontSize = 14.sp, lineHeight = 17.sp, fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis)
            MonthStrip(scroll, calendar.current, Modifier.weight(1f).height(44.dp)) { i ->
                val month = calendar.months[i]
                val value = total.values[i]
                val was = total.was[i]
                val opens = income && !month.empty && month.month >= calendar.plan.currentMonth
                val spoken = stringResource(R.string.search_answer_balance_of, "$label, ${monthLabel(month.month)}", value?.let { money(it, currency) } ?: "—")
                val ring = ur.text
                val mark = ur.accent
                val ltr = LocalLayoutDirection.current == LayoutDirection.Ltr
                val name = if (month.planned) stringResource(R.string.income_expected_in_month, monthLabel(month.month)) else stringResource(R.string.expected_income)
                val fill = ur.surface2
                Box(Modifier.fillMaxSize().padding(1.5.dp).drawBehind {
                    if (opens) drawRoundRect(fill, cornerRadius = CornerRadius(SquareCorner.toPx()))
                    if (value != null && was != null && value != was) drawPath(changedCorner(ltr), mark)
                    if (editing == month.month) ring(ring)
                }.figure(value, was, month.planned, strong = total.kind == PlanTotal.Kind.Unassigned, tone = total.kind == PlanTotal.Kind.Unassigned)
                    .then(if (opens) Modifier.clip(SquareShape).clickable(role = Role.Button, onClickLabel = name) { editIncome(month.month) } else Modifier)
                    .clearAndSetSemantics { contentDescription = spokenAmounts(spoken) })
            }
        }
        if (last) Hairline()
    }
}

/** What the squares show and how to use them, and which colour is which. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun CalendarNotes(view: PlannerView, calendar: PlanCalendar) {
    val show = view.state.show
    Column(Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val solid = show == PlanShow.Status
            val items = buildList {
                add(Triple(PlanCell.Funded, false, R.string.target_funded))
                add(Triple(PlanCell.Underfunded, false, R.string.view_underfunded))
                add(Triple(PlanCell.Overspent, false, R.string.category_overspent))
                add(Triple(PlanCell.Overfunded, false, R.string.view_overfunded))
                // Snoozed is named only where a month is.
                if (calendar.anySnoozed) add(Triple(PlanCell.Snoozed, false, R.string.category_snoozed))
                add(Triple(PlanCell.None, false, R.string.no_target))
                if (calendar.anyEmpty) add(Triple(PlanCell.Empty, false, R.string.not_in_the_budget_yet))
                add(Triple(PlanCell.Funded, true, R.string.later_months_planned_from_the_targets))
            }
            items.forEach { (cell, planned, words) -> Key(stringResource(words)) { Swatch(cell, planned, solid = solid) } }
            if (view.changed) Key(stringResource(R.string.changed_not_applied_yet)) { ChangedMark() }
        }
        val said = listOfNotNull(
            stringResource(when (show) {
                PlanShow.Target -> R.string.each_square_shows_the_month_s_target
                PlanShow.Available -> R.string.each_square_shows_available_at_the_end_of_the
                PlanShow.Assigned -> R.string.each_square_shows_what_s_assigned_in_the_month
                PlanShow.Spending -> R.string.each_square_shows_the_spending_in_the_month
                PlanShow.Status -> R.string.each_square_shows_only_how_the_month_stands_by
            }),
            stringResource(R.string.plan_tap_a_square),
            if (view.saved.expectedIncome == null && view.saved.incomeChanges.isEmpty()) stringResource(R.string.plan_tap_income) else null,
            stringResource(R.string.plan_later_months_planned),
            calendar.began?.let { stringResource(R.string.your_budget_starts_in_month_so_the_months_before, monthLabel(it)) },
        )
        said.forEach { Text(it, color = ur.muted, style = MaterialTheme.typography.bodySmall) }
    }
}

@Composable
internal fun Key(words: String, mark: @Composable () -> Unit) {
    Row(Modifier.semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
        mark()
        Text(words, color = ur.text2, style = MaterialTheme.typography.bodySmall)
    }
}
