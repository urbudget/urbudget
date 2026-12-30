package app.urbudget.nativeapp.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.filled.Error
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathMeasure
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.PlanDays
import app.urbudget.nativeapp.PlanOutlook
import app.urbudget.nativeapp.PlanSay
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.better
import app.urbudget.nativeapp.detail
import app.urbudget.nativeapp.monthAbbrev
import app.urbudget.nativeapp.named
import app.urbudget.nativeapp.value
import kotlin.math.abs
import kotlin.math.roundToInt

/*
 * What a phone's planner is made of (PlanAhead.kt): the sentence that says how the months ahead stand,
 * the year as bars, and the rows under them. The words are PlanOutlook.kt's.
 */

/** From this text size on, what stands side by side stands one under the other. */
@Composable
internal fun largeText(): Boolean = LocalDensity.current.fontScale >= 1.5f

// ---------- The sentence ----------

/** Keep the sentence mounted as months change. The pager already follows the gesture. [folds]: with it folded, only the first of it is left, a size smaller. */
@Composable
internal fun PlanSentence(say: PlanSay, waiting: Boolean, modifier: Modifier = Modifier, folds: FoldingHead? = null, act: (PlanSay.Act) -> Unit) {
    val title = MaterialTheme.typography.headlineSmall.copy(fontWeight = FontWeight.Bold)
    val detail = MaterialTheme.typography.bodyMedium
    val part = rememberFoldingPart(folds)
    val ltr = LocalLayoutDirection.current == LayoutDirection.Ltr
    Layout({
        Text(say.title, Modifier.graphicsLayer {
            val size = 1f - (1f - FoldedTitle) * (folds?.amount ?: 0f)
            scaleX = size; scaleY = size; transformOrigin = TransformOrigin(if (ltr) 0f else 1f, 0f)
        }.spokenAmounts(say.title).semantics { heading() }.testTag("plan-sentence"), color = ur.text, style = title)
        Box(Modifier.graphicsLayer { alpha = (1f - (folds?.amount ?: 0f) * 1.7f).coerceAtLeast(0f) }) { PlanSentenceRest(say, waiting, detail, act) }
    }, modifier.fillMaxWidth().clipToBounds()) { (first, rest), constraints ->
        val loose = constraints.copy(minHeight = 0)
        val words = first.measure(loose); val more = rest.measure(loose)
        val gap = 4.dp.roundToPx()
        // Room for the usual sentence, so the bars stay where they are from month to month.
        val room = (title.lineHeight.toPx() + detail.lineHeight.toPx() * 2).roundToInt() + gap
        val height = part.height(folds, maxOf(room, words.height + gap + more.height), (words.height * FoldedTitle).roundToInt())
        layout(constraints.maxWidth, height) {
            words.placeRelative(0, 0)
            more.placeRelative(0, (words.height * (1f - (1f - FoldedTitle) * (folds?.amount ?: 0f))).roundToInt() + gap)
        }
    }
}

/** How large the sentence's first line is with the head folded, beside its usual size. */
private const val FoldedTitle = .76f

/** What's behind it, and what to do about it. */
@Composable
private fun PlanSentenceRest(say: PlanSay, waiting: Boolean, detail: TextStyle, act: (PlanSay.Act) -> Unit) {
    val words = @Composable { Text(Money.unbroken(say.detail), Modifier.spokenAmounts(say.detail), color = ur.text2, style = detail) }
    val todo = say.act
    val least = with(LocalDensity.current) { 170.dp.roundToPx() }
    if (todo == null) words() else BesideOrUnder(Modifier.fillMaxWidth(), gap = 12.dp, fits = { it >= least }, start = words) {
        PrimaryButton(stringResource(if (todo is PlanSay.Act.Income) R.string.add_income else R.string.cover_it), { act(todo) }, enabled = !waiting || todo is PlanSay.Act.Income)
    }
}

// ---------- The bars ----------

/** A month in a row of bars: [label] over it where it isn't the one before it again, [words] for TalkBack after the month. */
@Immutable
internal data class PlanBar(val month: String, val value: Long, val color: Color, val label: String, val words: String, /** A category runs short. */ val warns: Boolean = false, val asleep: Boolean = false)

/** The room the months' names and marks take under them. */
internal val BarNames = 40.dp

/** How tall the bars are where nothing says otherwise, and in a folded head, where they stand without their figures. */
internal val BarsHeight = 118.dp
private val FoldedBars = 34.dp

/**
 * Twelve months as bars from one line, below it where a month goes under. A tap picks a month and a
 * finger slid along reads each in turn: [pick] hears where it came down, where it is, and when it's let
 * go; an up-and-down drag is left to the page. The months [lit] stand on a light that slides to the next.
 * They get shorter as the head they're in [folds], and lose their figures.
 */
@Composable
internal fun PlanBars(bars: List<PlanBar>, lit: IntRange?, modifier: Modifier = Modifier, height: Dp = BarsHeight, /** The others step back while one is picked. */ fades: Boolean = false, folds: FoldingHead? = null,
                      drop: () -> Unit = {}, pick: (from: Int, to: Int, done: Boolean) -> Unit) {
    if (bars.isEmpty()) return
    val density = LocalDensity.current
    val masked = amountsMasked()
    val haptics = LocalHapticFeedback.current
    val ltr = LocalLayoutDirection.current == LayoutDirection.Ltr
    val measurer = rememberTextMeasurer()
    val choose by rememberUpdatedState(pick)
    val dropped by rememberUpdatedState(drop)
    val marks = bars.any { it.warns || it.asleep }
    BoxWithConstraints(modifier.fillMaxWidth().testTag("plan-bars")) {
        val column = maxWidth / bars.size
        // Every figure, and every month, as large as the longest of them fits.
        fun fitted(texts: List<String>, room: Dp): TextUnit {
            val style = TextStyle(fontSize = 11.sp, fontWeight = FontWeight.SemiBold)
            val widest = texts.maxOf { measurer.measure(it, style, softWrap = false, maxLines = 1).size.width }
            val px = with(density) { room.toPx() }
            return if (widest > px) (11f * px / widest).sp else 11.sp
        }
        val figure = remember(bars, column, density) { fitted(bars.map { it.label }, column * .97f) }
        val names = remember(bars, column, density) {
            // Their numbers, where a language's short names are too long to read that small.
            val short = bars.map { monthAbbrev(it.month) }
            if (fitted(short, column * .92f).value * density.fontScale < 8.5f) bars.map { Money.count(it.month.takeLast(2).toLong()) } else short
        }
        val month = remember(names, column, density) { fitted(names, column * .92f) }

        // Hidden, a bar says how its month stands by its colour alone: all are as tall.
        val values = bars.map { if (masked) 1L else it.value }
        val top = maxOf(values.max(), 0L); val bottom = minOf(values.min(), 0L)
        val line = with(density) { figure.toDp() } * 1.35f
        val over = line + 3.dp; val under = if (bottom < 0) line + 3.dp else 0.dp
        val unit = (height - over - under) / maxOf(1L, top - bottom).toFloat()
        // With nothing in any month they stand at the foot, not under the figures' room at the top.
        val zero = if (top == bottom) height else over + unit * top.toFloat()
        // Folded: the same bars, in all of a lower strip.
        val low = if (top == bottom) FoldedBars else FoldedBars * (top.toFloat() / (top - bottom))
        val squash = FoldedBars / (height - over - under)
        val part = rememberFoldingPart(folds)
        fun between(open: Float, folded: Float) = open + (folded - open) * (folds?.amount ?: 0f)

        // They grow from the line the first time they show, and from what they were after that.
        val grown = remember { Animatable(0f) }
        LaunchedEffect(Unit) { grown.animateTo(1f, spring(dampingRatio = .82f, stiffness = 260f)) }
        val move = spring<Float>(dampingRatio = .86f, stiffness = 320f)
        val ground = animateFloatAsState(with(density) { zero.toPx() }, move, label = "ground")
        val sizes = bars.mapIndexed { i, bar -> key(bar.month) { animateFloatAsState(with(density) { maxOf(4.dp, unit * abs(values[i]).toFloat()).toPx() } * if (values[i] < 0) -1 else 1, move, label = "bar") } }
        val colors = bars.map { bar -> key(bar.month) { animateColorAsState(bar.color, tween(260), label = "color") } }
        val steps = bars.indices.map { i -> animateFloatAsState(if (fades && lit != null && i !in lit) .42f else 1f, tween(200), label = "step") }
        val lightAt = animateFloatAsState((lit?.first ?: 0).toFloat(), spring(dampingRatio = .86f, stiffness = 520f), label = "light")
        val lightWide = animateFloatAsState((lit?.count() ?: 1).toFloat(), spring(dampingRatio = .86f, stiffness = 520f), label = "light")
        val lightOn = animateFloatAsState(if (lit == null) 0f else 1f, tween(200), label = "light")
        val accent = ur.accent; val edge = ur.border
        Column(Modifier.drawBehind {
            val wide = size.width / bars.size
            val w = wide * lightWide.value
            val x = wide * lightAt.value
            drawRoundRect(accent, Offset(if (ltr) x else size.width - x - w, 0f), Size(w, size.height), CornerRadius(9.dp.toPx()), alpha = .13f * lightOn.value)
        }) {
            Box(Modifier.fillMaxWidth().layout { measurable, constraints ->
                val tall = part.height(folds, height.roundToPx(), FoldedBars.roundToPx())
                val box = measurable.measure(constraints.copy(minHeight = tall, maxHeight = tall))
                layout(box.width, tall) { box.place(0, 0) }
            }) {
                Canvas(Modifier.fillMaxSize()) {
                    val wide = size.width / bars.size
                    val w = maxOf(4.dp.toPx(), wide * .62f)
                    val corner = CornerRadius(minOf(5.dp.toPx(), w / 2))
                    bars.indices.forEach { i ->
                        val tall = sizes[i].value.let { between(it, maxOf(3.dp.toPx(), abs(it) * squash) * if (it < 0) -1 else 1) } * grown.value
                        val start = wide * i + (wide - w) / 2
                        val left = if (ltr) start else size.width - start - w
                        val y = between(ground.value, low.toPx())
                        val bar = if (tall < 0) RoundRect(Rect(left, y, left + w, y - tall), bottomLeft = corner, bottomRight = corner) else RoundRect(Rect(left, y - tall, left + w, y), topLeft = corner, topRight = corner)
                        drawPath(Path().apply { addRoundRect(bar) }, colors[i].value, alpha = steps[i].value)
                    }
                    if (bottom < 0) between(ground.value, low.toPx()).let { drawLine(edge, Offset(0f, it), Offset(size.width, it), 1.dp.toPx()) }
                }
                if (!masked) bars.forEachIndexed { i, bar ->
                    key(bar.month) {
                        val on = lit != null && i in lit
                        val seen = animateFloatAsState(if (on || i == 0 || bars[i - 1].label != bar.label) 1f else 0f, tween(160), label = "figure")
                        Text(bar.label, Modifier.width(column).height(line).offset {
                            val tall = sizes[i].value.let { between(it, it * squash) } * grown.value
                            val y = between(ground.value, low.toPx())
                            IntOffset((column.toPx() * i).roundToInt(), (if (tall < 0) y - tall + 2.dp.toPx() else y - tall - line.toPx() - 2.dp.toPx()).roundToInt())
                        }.graphicsLayer { alpha = seen.value * steps[i].value * (1f - (folds?.amount ?: 0f) * 2.4f).coerceAtLeast(0f) }, color = if (on) ur.text else ur.text2, fontSize = figure, lineHeight = figure * 1.2f, fontWeight = if (on) FontWeight.Bold else FontWeight.Medium,
                            style = Tabular, textAlign = TextAlign.Center, maxLines = 1, softWrap = false, overflow = TextOverflow.Visible)
                    }
                }
            }
            Row(Modifier.fillMaxWidth().padding(top = 2.dp, bottom = 2.dp)) {
                bars.forEachIndexed { i, bar ->
                    val on = lit != null && i in lit
                    val ink by animateColorAsState(if (on) ur.accent else ur.muted, label = "month")
                    Column(Modifier.width(column), horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(names[i], color = ink, fontSize = month, lineHeight = month * 1.3f, fontWeight = if (on) FontWeight.Bold else FontWeight.Medium, maxLines = 1, softWrap = false, overflow = TextOverflow.Visible)
                        if (marks) Box(Modifier.height(12.dp)) {
                            if (bar.warns) Icon(Icons.Filled.Error, null, Modifier.size(12.dp), tint = ur.negative) else if (bar.asleep) Icon(Icons.Filled.Bedtime, null, Modifier.size(11.dp), tint = ur.snooze)
                        }
                    }
                }
            }
        }
        // The finger's, over all of it; and a button a month for TalkBack and Switch Access.
        Row(Modifier.matchParentSize().systemGestureExclusion()
            .pointerInput(bars.size, ltr) { detectTapGestures { val i = at(it.x, size.width, bars.size, ltr); haptics.performHapticFeedback(HapticFeedbackType.SegmentTick); choose(i, i, true) } }
            .pointerInput(bars.size, ltr) {
                var from = 0; var to = -1
                fun go(x: Float) { val i = at(x, size.width, bars.size, ltr); if (i != to) { to = i; haptics.performHapticFeedback(HapticFeedbackType.SegmentTick); choose(from, to, false) } }
                detectHorizontalDragGestures(onDragStart = { to = -1; from = at(it.x, size.width, bars.size, ltr); go(it.x) }, onDragEnd = { if (to >= 0) choose(from, to, true) }, onDragCancel = { dropped() }) { change, _ ->
                    change.consume(); go(change.position.x)
                }
            }) {
            bars.forEachIndexed { i, bar ->
                val name = monthLabel(bar.month)
                Box(Modifier.weight(1f).fillMaxHeight().clearAndSetSemantics {
                    contentDescription = name; stateDescription = spokenAmounts(bar.words); role = Role.Button; selected = lit != null && i in lit
                    onClick { choose(i, i, true); true }
                })
            }
        }
    }
}

/** The month under a finger at [x]: from the right in Arabic. */
private fun at(x: Float, width: Int, count: Int, ltr: Boolean): Int = ((if (ltr) x else width - x) / (width.coerceAtLeast(1).toFloat() / count)).toInt().coerceIn(0, count - 1)

// ---------- Rows ----------

/**
 * One row of a card whose rows are the list's own items, so a long card is laid out a screen at a time:
 * the first and the last carry its corners. [first] and [last] in the card.
 */
@Composable
internal fun LazyItemScope.CardRow(first: Boolean, last: Boolean, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val top = if (first) 18.dp else 0.dp; val foot = if (last) 18.dp else 0.dp
    Box(pageItem().widthIn(max = ReadableWidth).fillMaxWidth().clip(RoundedCornerShape(top, top, foot, foot)).background(ur.surface).then(modifier)) {
        content()
        if (!last) Hairline(Modifier.align(Alignment.BottomStart), start = 16.dp)
    }
}

/** A heading over a card of [CardRow]s, with the room between it and the card before. */
internal fun LazyListScope.rowsHeading(key: String, text: String) = item(key = key) {
    Text(text, pageItem().widthIn(max = ReadableWidth).fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 20.dp, bottom = 8.dp).semantics { heading() }, style = MaterialTheme.typography.titleMedium, color = ur.text)
}

/** A row that lights up for a moment when what it shows changes, so what a change did is seen; and stays lit while it's [on]. That's the
 * rows' only animation: figures that rolled in each of them would be most of the work of building a page as it slides in. */
@Composable
internal fun Modifier.litWhenChanged(value: Any?, on: Boolean): Modifier {
    val glow = remember { Animatable(0f) }
    val last = remember { arrayOf(value) }
    LaunchedEffect(value) {
        if (last[0] == value) return@LaunchedEffect
        last[0] = value
        glow.animateTo(1f, tween(150))
        glow.animateTo(0f, tween(700, delayMillis = 500))
    }
    val steady = animateFloatAsState(if (on) .14f else 0f, tween(200), label = "lit")
    val color = ur.accent
    return drawBehind { maxOf(steady.value, glow.value * .18f).let { if (it > 0f) drawRect(color, alpha = it) } }
}

/** What a thing that differs is drawn in: red where it runs short, the snooze's own colour, green for more income. */
@Composable
internal fun noteColor(note: PlanOutlook.Note): Color = when {
    note.kind == PlanOutlook.Note.Kind.Short -> ur.negative
    note.kind == PlanOutlook.Note.Kind.Snoozed -> ur.snooze
    note.better -> ur.positive
    else -> ur.text
}

/** A thing that's different, in the year's list: its month (on the month's [first]), its name and what it is. */
@Composable
internal fun PlanNoteRow(note: PlanOutlook.Note, month: String, first: Boolean, currency: String, categoryName: (String) -> String, open: () -> Unit) {
    val name = Money.own(note.named(categoryName))
    val figure = note.value(currency)
    val detail = note.detail(month, currency, row = false)
    val color = noteColor(note)
    val spoken = listOfNotNull(monthLabel(month), name, figure, detail).joinToString(", ")
    val mark = @Composable { modifier: Modifier -> Text(monthAbbrev(month), modifier, color = ur.accent, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false, overflow = TextOverflow.Visible) }
    val words = @Composable { modifier: Modifier ->
        Column(modifier, verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Text(name, color = ur.text, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (detail != null) Text(detail, color = ur.muted, style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
    val value = @Composable {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            if (note.kind == PlanOutlook.Note.Kind.Snoozed) Icon(Icons.Filled.Bedtime, null, Modifier.size(13.dp), tint = color)
            Text(figure, color = color, style = MaterialTheme.typography.bodyMedium.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
        }
    }
    val row = Modifier.fillMaxWidth().clickable(onClick = open).clearAndSetSemantics { contentDescription = spokenAmounts(spoken); role = Role.Button; onClick { open(); true } }
        .heightIn(min = 50.dp).padding(horizontal = 16.dp, vertical = 8.dp)
    if (largeText()) Column(row, verticalArrangement = Arrangement.spacedBy(4.dp)) { if (first) mark(Modifier); words(Modifier); value() }
    else Row(row, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        mark(Modifier.width(42.dp).alpha(if (first) 1f else 0f))
        words(Modifier.weight(1f))
        value()
    }
}

/** A name over an amount; one that can be changed is a button. */
internal class PlanAmountFigure(val label: String, val value: String, val color: Color? = null, val change: (() -> Unit)? = null)

/** A few of them side by side. */
@Composable
internal fun PlanFigureRow(figures: List<PlanAmountFigure>, modifier: Modifier = Modifier) {
    val each = @Composable { figure: PlanAmountFigure, place: Modifier ->
        val change = figure.change
        val shape = RoundedCornerShape(12.dp)
        Column(place.then(if (change == null) Modifier else Modifier.clip(shape).clickable(role = Role.Button, onClick = change)).semantics(mergeDescendants = true) {}.padding(horizontal = 8.dp, vertical = 6.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(figure.label, Modifier.weight(1f, fill = false), color = if (change == null) ur.muted else ur.accent, style = MaterialTheme.typography.bodySmall, fontWeight = if (change == null) FontWeight.Normal else FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (change != null) Icon(Icons.Outlined.Edit, null, Modifier.size(13.dp), tint = ur.accent)
            }
            Rolling(figure.value) { FittedAmount(it, figure.color ?: ur.text) }
        }
    }
    if (largeText()) Column(modifier.fillMaxWidth().padding(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) { figures.forEach { each(it, Modifier.fillMaxWidth()) } }
    else Row(modifier.fillMaxWidth().padding(8.dp), horizontalArrangement = Arrangement.spacedBy(2.dp)) { figures.forEach { each(it, Modifier.weight(1f)) } }
}

/** An amount on one line, a size smaller where it's long. */
@Composable
private fun FittedAmount(text: String, color: Color) {
    val style = MaterialTheme.typography.titleMedium.merge(Tabular).copy(color = color, fontWeight = FontWeight.SemiBold)
    androidx.compose.foundation.text.BasicText(text, Modifier.spokenAmounts(text), style = style, maxLines = 1,
        autoSize = androidx.compose.foundation.text.TextAutoSize.StepBased(minFontSize = 10.sp, maxFontSize = style.fontSize, stepSize = .5.sp))
}

/** The accounts' balance through a month as a line, its lowest day marked. It draws itself in. */
@Composable
internal fun PlanBalanceLine(days: PlanDays, modifier: Modifier = Modifier) {
    val points = remember(days) { days.days.mapNotNull { day -> day.balance?.let { day.date to it.toFloat() } } }
    if (points.size < 2) return
    val drawn = remember { Animatable(0f) }
    LaunchedEffect(Unit) { drawn.animateTo(1f, tween(700, easing = FastOutSlowInEasing)) }
    // Down to nothing, unless it stays so far from it that the line would lie flat along the top.
    val fewest = points.minOf { it.second }
    val high = maxOf(points.maxOf { it.second }, 0f)
    val low = if (fewest > high / 2) fewest else minOf(fewest, 0f)
    val least = points.indexOfFirst { it.first == days.lowest }.takeIf { it >= 0 } ?: points.indices.minBy { points[it].second }
    val ink = ur.accent; val ground = ur.border; val card = ur.surface
    val dot = if (points[least].second < 0) ur.negative else ur.warning
    val ltr = LocalLayoutDirection.current == LayoutDirection.Ltr
    Canvas(modifier.fillMaxWidth().height(84.dp)) {
        val pad = 6.dp.toPx()
        fun y(value: Float) = pad + (size.height - pad * 2) * (high - value) / maxOf(1f, high - low)
        fun at(i: Int): Offset { val x = pad + (size.width - pad * 2) * i / (points.size - 1); return Offset(if (ltr) x else size.width - x, y(points[i].second)) }
        if (low < 0) drawLine(ground, Offset(0f, y(0f)), Offset(size.width, y(0f)), 1.dp.toPx())
        val whole = Path().apply { points.indices.forEach { i -> at(i).let { if (i == 0) moveTo(it.x, it.y) else lineTo(it.x, it.y) } } }
        val measure = PathMeasure().apply { setPath(whole, false) }
        val so = Path().also { measure.getSegment(0f, measure.length * drawn.value, it, true) }
        drawPath(so, ink, style = Stroke(2.5.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
        val shown = ((drawn.value - .85f) / .15f).coerceIn(0f, 1f)
        drawCircle(card, 6.dp.toPx() * shown, at(least)); drawCircle(dot, 4.5.dp.toPx() * shown, at(least))
    }
}
