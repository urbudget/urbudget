package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.animation.core.Animatable
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.MotionDurationScale
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.hapticfeedback.HapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.BarRowModel
import app.urbudget.nativeapp.ColumnModel
import app.urbudget.nativeapp.DivRowModel
import app.urbudget.nativeapp.HeatModel
import app.urbudget.nativeapp.LegendItem
import app.urbudget.nativeapp.LinesModel
import app.urbudget.nativeapp.MiniBarsModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Readout
import app.urbudget.nativeapp.ReportColors
import app.urbudget.nativeapp.SliceModel
import app.urbudget.nativeapp.StripModel
import app.urbudget.nativeapp.SpendRow
import app.urbudget.nativeapp.Tile
import app.urbudget.nativeapp.Tone
import app.urbudget.nativeapp.TreemapItem
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.XTick
import app.urbudget.nativeapp.jsWeekday
import app.urbudget.nativeapp.reportMonthName
import app.urbudget.nativeapp.squarify
import app.urbudget.nativeapp.weekdayName
import app.urbudget.nativeapp.without
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.YearMonth
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

/*
 * Canvas charts for the reports, after the desktop's hand-written SVG charts (charts/Charts.tsx):
 * bars at most 24dp wide with a 4dp rounded data end, 2dp gaps between stacked parts and slices,
 * 2dp lines, end dots with a surface ring, hairline grids, labels in the muted text colour.
 *
 * Every chart answers a finger the same way: press and drag to move from month to month, or tap
 * one. The month under the finger lifts, the rest fade, a guide snaps to it and a small bubble over
 * it says its figures, with a light tick at each new month; the readout above holds them all.
 * Charts open on the last complete month; the month still under way is drawn lighter, its line
 * dashed. A chart shows its figures as they are when it first shows (a page's first look doesn't
 * move), and moves to new figures rather than jumping. A legend's names hide and show their series.
 */

private val LightSeries = listOf(Color(0xFF2A78D6), Color(0xFFEB6834), Color(0xFF1BAF7A), Color(0xFFEDA100), Color(0xFFE87BA4), Color(0xFF008300), Color(0xFF6250D6), Color(0xFFE34948))
private val DarkSeries = listOf(Color(0xFF3987E5), Color(0xFFD95926), Color(0xFF199E70), Color(0xFFC98500), Color(0xFFD55181), Color(0xFF008300), Color(0xFF9085E9), Color(0xFFE66767))

/** The desktop's report palette (reports.css) for the theme in use, and the theme's own roles. */
@Immutable
internal class ReportPalette(val colors: UrColors) {
    val series = if (colors.dark) DarkSeries else LightSeries
    val other = if (colors.dark) Color(0xFF5D636C) else Color(0xFFA3A8B0)
    /** Spending with no subcategory: a grey clear of Other's on either background. */
    val plain = if (colors.dark) Color(0xFF8E949E) else Color(0xFF7C828C)
    /**
     * Heat levels 0 (nothing spent) to 5: the reference blue ramp's steps 250-650 on light (more is
     * darker) and 600-200 on dark (more is brighter). Checked with the dataviz palette validator
     * (--ordinal): one hue, steps at least 0.06 apart in lightness, the faintest 2:1 on the card.
     */
    val heat = listOf(colors.surface2) + (if (colors.dark) listOf(0xFF184F95, 0xFF256ABF, 0xFF3987E5, 0xFF6DA7EC, 0xFF9EC5F4)
        else listOf(0xFF86B6EF, 0xFF5598E7, 0xFF2A78D6, 0xFF1C5CAB, 0xFF104281)).map { Color(it) }
    /** A date's ink on a heat level: light on the deep steps, dark on the bright ones. */
    fun heatInk(level: Int): Color = when {
        level == 0 -> colors.text2
        colors.dark -> if (level >= 4) colors.bg else colors.text
        else -> if (level >= 3) Color.White else colors.text
    }
    /** A payee tile: its group's colour softened, so its name reads on it in the theme's text colour. */
    fun tile(color: Color): Color = lerp(colors.surface, color, if (colors.dark) .46f else .30f)
    val hover = colors.text.copy(alpha = if (colors.dark) .08f else .05f)
    val axis = TextStyle(color = colors.muted, fontSize = 11.sp, fontFeatureSettings = "tnum")
    val axisPicked = TextStyle(color = colors.text, fontSize = 11.sp, fontWeight = FontWeight.Bold, fontFeatureSettings = "tnum")
    val note = TextStyle(color = colors.text2, fontSize = 11.sp, fontFeatureSettings = "tnum")
    val value = TextStyle(color = colors.text2, fontSize = 11.sp, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum")

    fun color(code: Int?): Color = when {
        code == null -> colors.text2
        code in 0..7 -> series[code]
        code == ReportColors.INK -> colors.text
        code == ReportColors.POSITIVE -> colors.positive
        code == ReportColors.NEGATIVE -> colors.negative
        code == ReportColors.PLANNED_POSITIVE -> lerp(colors.surface, colors.positive, .45f)
        code == ReportColors.PLANNED_NEGATIVE -> lerp(colors.surface, colors.negative, .45f)
        code == ReportColors.PLAIN -> plain
        else -> other
    }
}

@Composable
internal fun reportPalette(): ReportPalette {
    val colors = ur
    return remember(colors) { ReportPalette(colors) }
}

/** How far the other marks fade while one is picked, and how light the month still under way is. */
private const val Faded = .32f
private const val SoFar = .45f

/** A swatch matching the mark: a box for bars, a short line for lines (dashed for dashed lines). */
@Composable
internal fun LegendKey(color: Color, line: Boolean = false, dashed: Boolean = false) {
    if (!line) Box(Modifier.size(10.dp).clip(RoundedCornerShape(2.dp)).background(color))
    else Canvas(Modifier.size(14.dp, 3.dp)) {
        drawLine(color, Offset(0f, size.height / 2), Offset(size.width, size.height / 2), 2.dp.toPx(), StrokeCap.Round,
            if (dashed) PathEffect.dashPathEffect(floatArrayOf(3.dp.toPx(), 2.5.dp.toPx())) else null)
    }
}

/**
 * Which colour is which. With [onToggle], each name hides and shows its series: a hidden one keeps
 * an empty key and is struck through. With [tiles], keys wear the softer fill treemap tiles use.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ChartLegend(items: List<LegendItem>, modifier: Modifier = Modifier, hidden: Set<String> = emptySet(), onToggle: ((String) -> Unit)? = null, tiles: Boolean = false) {
    val palette = reportPalette()
    FlowRow(modifier.fillMaxWidth().padding(top = if (onToggle != null) 2.dp else 8.dp),
        horizontalArrangement = Arrangement.spacedBy(if (onToggle != null) 4.dp else 16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        items.forEach { item ->
            val off = item.label in hidden
            val chip = if (onToggle == null) Modifier else Modifier.clip(RoundedCornerShape(16.dp))
                .toggleable(!off, role = Role.Checkbox) { onToggle(item.label) }.heightIn(min = 34.dp).padding(horizontal = 8.dp)
            Row(chip, verticalAlignment = Alignment.CenterVertically) {
                if (off) Box(Modifier.size(10.dp).border(1.dp, ur.borderStrong, RoundedCornerShape(2.dp)))
                else LegendKey(palette.color(item.color).let { if (tiles) palette.tile(it) else it }, item.line, item.dashed)
                Spacer(Modifier.width(6.dp))
                Text(Money.own(item.label), Modifier.spokenAmounts(item.label), color = if (off) ur.muted else ur.text2, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    textDecoration = if (off) TextDecoration.LineThrough else null)
            }
        }
    }
}

/** The figures of the month a chart shows: the one picked, or the last complete one. [unit] is the axis' currency. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ChartReadout(title: String, rows: List<Readout>, modifier: Modifier = Modifier, unit: String? = null) {
    Column(modifier.fillMaxWidth().heightIn(min = 40.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(title, Modifier.weight(1f), color = ur.muted, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            unit?.let { Text(it, Modifier.padding(start = 8.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall, maxLines = 1) }
        }
        if (rows.isEmpty()) Text(stringResource(R.string.chart_nothing), color = ur.muted, style = MaterialTheme.typography.bodyMedium) else ReadoutFlow(rows)
    }
}

/** Figures after their colours and before their names, as many to a line as fit. */
@Composable
internal fun ReadoutFlow(rows: List<Readout>, modifier: Modifier = Modifier) {
    val palette = reportPalette()
    FlowRow(modifier, horizontalArrangement = Arrangement.spacedBy(14.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        rows.forEach { row ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (row.color != null) { LegendKey(palette.color(row.color), row.line, row.dashed); Spacer(Modifier.width(6.dp)) }
                Text(row.value, Modifier.spokenAmounts(row.value), color = ur.text, style = MaterialTheme.typography.bodyMedium.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
                Text(" ${row.label}", color = ur.text2, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/**
 * A small dark tag for the picked month: its name and first figures. It sits at the chart's top over
 * [x]; when the month's highest mark ([markY]) reaches up there, it moves beside the month (whose
 * marks span [half] either side of [x]) so all of them stay in view, and under the mark only when
 * neither side has room between the plot's [plotLeft] and the chart's [width].
 */
@Composable
private fun BoxScope.ChartBubble(title: String, rows: List<Readout>, x: () -> Float, half: Float, plotLeft: Float, width: Int, markY: Float, labelled: Boolean = false) {
    val palette = reportPalette()
    var own by remember { mutableStateOf(IntSize.Zero) }
    val gap = with(LocalDensity.current) { 8.dp.toPx() }
    // Placed as it's laid out, so it follows the pin as that glides to another month without composing again.
    fun place(x: Float): Pair<Float, Float> {
        val centered = (x - own.width / 2f).coerceIn(0f, max(0f, (width - own.width).toFloat()))
        val before = x - half - gap - own.width
        val after = x + half + gap
        return when {
            markY >= own.height + gap -> centered to 0f
            before >= plotLeft -> before to 0f
            after + own.width <= width -> after to 0f
            else -> centered to markY + gap
        }
    }
    Column(Modifier.align(AbsoluteAlignment.TopLeft).absoluteOffset { place(x()).let { (left, top) -> IntOffset(left.roundToInt(), top.roundToInt()) } }.onSizeChanged { own = it }
        .widthIn(max = 220.dp).clip(RoundedCornerShape(10.dp)).background(ur.text).padding(horizontal = 9.dp, vertical = 5.dp)) {
        Text(title, color = ur.surface.copy(alpha = .72f), fontSize = 11.sp, lineHeight = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        rows.take(2).forEach { r ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (r.color != null) { LegendKey(palette.color(r.color), r.line, r.dashed); Spacer(Modifier.width(5.dp)) }
                // A comparison says what each figure is: what changed is more than one line's value.
                if (labelled) Text(r.label + " ", color = ur.surface.copy(alpha = .72f), fontSize = 12.sp, lineHeight = 17.sp, maxLines = 1)
                Text(r.value, Modifier.spokenAmounts(r.value), color = ur.surface, fontSize = 13.sp, lineHeight = 17.sp, fontWeight = FontWeight.SemiBold, style = Tabular, maxLines = 1)
            }
        }
    }
}

/**
 * Where a chart's pin is drawn, as a place along its keys (-1 for none): stepped to another month,
 * by its arrows or a tap, it glides there; a first pin, and one a finger is dragging, are drawn
 * where they are.
 */
@Composable
private fun rememberPinGlide(picked: Int, dragging: Boolean): Animatable<Float, *> {
    val at = remember { Animatable(picked.toFloat()) }
    LaunchedEffect(picked, dragging) {
        if (picked < 0 || at.targetValue < 0f || dragging) at.snapTo(picked.toFloat())
        else at.animateTo(picked.toFloat(), tween(160, easing = FastOutSlowInEasing))
    }
    return at
}

/** The place to draw the pin of [picked] at: the glide's, once it has one, within the chart's [count] keys. */
private fun pinPlace(picked: Int, glide: Float, count: Int): Float =
    if (picked < 0) -1f else if (glide < 0f) picked.toFloat() else glide.coerceIn(0f, max(0, count - 1).toFloat())

/** A line's value at a place between two of its points, on the straight line between them. */
private fun valueBetween(place: Float, value: (Int) -> Double?): Double? {
    val lo = floor(place).toInt()
    val t = place - lo
    val a = value(lo)
    if (t < 1e-3f) return a
    val b = value(lo + 1)
    return if (a != null && b != null) a + (b - a) * t else value(place.roundToInt())
}

/** The tick labels of a y axis, measured once per model. */
private class AxisLabels(val ticks: List<TextLayoutResult>) {
    val width = ticks.maxOfOrNull { it.size.width } ?: 0
}

@Composable
private fun rememberAxis(labels: List<String>, measurer: TextMeasurer, style: TextStyle): AxisLabels =
    remember(labels, style) { AxisLabels(labels.map { measurer.measure(it, style) }) }

/** The plot area in pixels and its value scale. */
private class Frame(val left: Float, val top: Float, val right: Float, val bottom: Float, val lo: Double, val hi: Double) {
    val width get() = right - left
    fun y(v: Double): Float = if (hi == lo) bottom else (bottom - (v - lo) / (hi - lo) * (bottom - top)).toFloat()
}

private fun Density.plotLeft(axis: AxisLabels) = axis.width + 8.dp.toPx()

/** Where [value] sits in a chart [height] tall on the scale [ticks], as [plotFrame] places it. */
private fun Density.markY(height: Dp, ticks: List<Double>, value: Double): Float {
    val top = 12.dp.toPx()
    val bottom = height.toPx() - 22.dp.toPx()
    val lo = ticks.first()
    val hi = ticks.last()
    return if (hi == lo) bottom else (bottom - (value - lo) / (hi - lo) * (bottom - top)).toFloat()
}

private fun Density.plotFrame(size: Size, axis: AxisLabels, lo: Double, hi: Double) = Frame(
    left = plotLeft(axis), top = 12.dp.toPx(), right = size.width - 6.dp.toPx(), bottom = size.height - 22.dp.toPx(), lo = lo, hi = hi,
)

/** Gridlines and their labels; while a scale moves, the ones outside the plot wait. */
private fun DrawScope.drawAxes(frame: Frame, ticks: List<Double>, axis: AxisLabels, palette: ReportPalette, alpha: Float = 1f) {
    if (alpha <= 0f) return
    val gap = 6.dp.toPx()
    val slack = 2.dp.toPx()
    ticks.forEachIndexed { i, t ->
        val y = frame.y(t)
        if (y < frame.top - slack || y > frame.bottom + slack) return@forEachIndexed
        drawLine(if (t == 0.0) palette.colors.borderStrong else palette.colors.border, Offset(frame.left, y), Offset(frame.right, y), 1f, alpha = alpha)
        val label = axis.ticks.getOrNull(i) ?: return@forEachIndexed
        drawText(label, topLeft = Offset(frame.left - gap - label.size.width, y - label.size.height / 2f), alpha = alpha)
    }
}

/**
 * X labels that never crowd, at an even step (every month, every 2nd, 3rd...) counted back from the
 * last month, so the latest always shows. The step counts labels, not points: a chart by the day
 * marks only a month's first day, and every other mark is every other month. The year shows in full
 * on the first label and where it changes ("Dec 2025", "Feb", "Apr"). The picked month's label is
 * always drawn, in bold; labels it would cover step aside, and the step itself doesn't change while picking.
 */
private fun Density.xLabels(ticks: List<XTick?>, x: (Int) -> Float, measurer: TextMeasurer, palette: ReportPalette, picked: Int): List<Pair<Float, TextLayoutResult>> {
    val gap = 8.dp.toPx()
    val last = ticks.indexOfLast { it != null }
    if (last < 0) return emptyList()
    // Each mark's place among the marks, counted back from the last one.
    val back = IntArray(ticks.size).also { order ->
        var n = 0
        for (i in last downTo 0) if (ticks[i] != null) order[i] = n++
    }
    // Labels every [step] months; null when two would touch and [strict].
    fun place(step: Int, picked: Int, strict: Boolean): List<Pair<Float, TextLayoutResult>>? {
        val out = ArrayList<Pair<Float, TextLayoutResult>>()
        var lastRight = Float.NEGATIVE_INFINITY
        var lastYear: Int? = null
        // The picked label says its year when the month before it is in another.
        val pickedLayout = ticks.getOrNull(picked)?.let { tick ->
            val before = (picked - 1 downTo 0).firstNotNullOfOrNull { ticks[it] }?.year
            measurer.measure(if (before == null || before != tick.year) tick.long else tick.short, palette.axisPicked)
        }
        val pickedLeft = pickedLayout?.let { x(picked) - it.size.width / 2f - gap }
        val pickedRight = pickedLayout?.let { x(picked) + it.size.width / 2f + gap }
        ticks.forEachIndexed { i, tick ->
            if (tick == null) return@forEachIndexed
            if (i == picked) { lastRight = (pickedRight ?: 0f) - gap; lastYear = tick.year; return@forEachIndexed }
            if (back[i] % step != 0) return@forEachIndexed
            val layout = measurer.measure(if (lastYear == null || lastYear != tick.year) tick.long else tick.short, palette.axis)
            val left = x(i) - layout.size.width / 2f
            val right = x(i) + layout.size.width / 2f
            if (pickedLeft != null && pickedRight != null && right > pickedLeft && left < pickedRight) return@forEachIndexed
            if (left < lastRight + gap) { if (strict) return null else return@forEachIndexed }
            out.add(x(i) to layout)
            lastRight = right
            lastYear = tick.year
        }
        if (pickedLayout != null) out.add(x(picked) to pickedLayout)
        return out
    }
    val step = LabelSteps.firstOrNull { place(it, -1, strict = true) != null } ?: Int.MAX_VALUE
    return place(step, picked, strict = false).orEmpty()
}

/** How many months apart x labels may be: whole quarters, halves and years once months crowd. */
private val LabelSteps = listOf(1, 2, 3, 4, 6, 12, 24, 36, 60, 120)

private fun DrawScope.drawXLabels(labels: List<Pair<Float, TextLayoutResult>>, frame: Frame) {
    labels.forEach { (x, layout) ->
        val left = (x - layout.size.width / 2f).coerceIn(0f, max(0f, size.width - layout.size.width))
        drawText(layout, topLeft = Offset(left, frame.bottom + 5.dp.toPx()))
    }
}

/** Text with a halo in the surface colour, readable where it crosses marks. */
private fun DrawScope.haloText(layout: TextLayoutResult, topLeft: Offset, halo: Color) {
    drawText(layout, color = halo, topLeft = topLeft, drawStyle = Stroke(width = 4.dp.toPx(), join = StrokeJoin.Round))
    // A layout keeps the last draw style, so the fill has to be asked for again.
    drawText(layout, topLeft = topLeft, drawStyle = Fill)
}

/** A bar with a rounded data end and a square base. */
private fun barPath(x: Float, y: Float, w: Float, h: Float, up: Boolean, rounded: Boolean, radius: Float): Path? {
    if (h <= 0f || w <= 0f) return null
    val r = if (rounded) minOf(radius, w / 2, h) else 0f
    val corner = CornerRadius(r, r)
    return Path().apply {
        addRoundRect(if (up) RoundRect(x, y, x + w, y + h, topLeftCornerRadius = corner, topRightCornerRadius = corner)
        else RoundRect(x, y, x + w, y + h, bottomRightCornerRadius = corner, bottomLeftCornerRadius = corner))
    }
}

/** A line through [values], from [from] to [until] (exclusive), lifting the pen over gaps. */
private fun linePath(values: (Int) -> Double?, count: Int, x: (Int) -> Float, frame: Frame, from: Int = 0, until: Int = count): Path = Path().apply {
    var pen = false
    for (i in from until until) {
        val v = values(i)
        if (v == null) pen = false
        else { val px = x(i); val py = frame.y(v); if (pen) lineTo(px, py) else moveTo(px, py); pen = true }
    }
}

private class Bar(val path: Path, val color: Color, val index: Int)

private fun DrawScope.endDot(at: Offset, color: Color, surface: Color, radius: Dp = 4.dp) {
    drawCircle(surface, (radius + 1.dp).toPx(), at)
    drawCircle(color, radius.toPx(), at)
}

/** The dash the month still under way is outlined and lined with. */
private fun Density.soFarDash() = PathEffect.dashPathEffect(floatArrayOf(3.dp.toPx(), 2.5.dp.toPx()))

/**
 * What a chart draws while it moves, from what was on screen to its model: each series' values
 * (by key) and the scale. A first showing is drawn as it is; new figures over the same months (a
 * series hidden, by group or in total) move there; other months start again from zero. It takes
 * new figures as they're composed ([retarget]), so the first frame that draws them starts from
 * what was showing rather than drawing the old figures over the new months.
 */
@Stable
private class Morph(private var keys: List<String>, values: Map<String, List<Double?>>, lo: Double, hi: Double) {
    private var from: Map<String, List<Double?>> = values
    private var to: Map<String, List<Double?>> = values
    private var fromLo = lo
    private var fromHi = hi
    private var toLo = lo
    private var toHi = hi
    var progress by mutableFloatStateOf(1f)

    private fun at(t: Float, key: String, i: Int): Double? {
        val b = to[key]?.getOrNull(i) ?: return null
        val a = from[key]?.getOrNull(i) ?: 0.0
        return a + (b - a) * t
    }

    /** Reads the animation, so a drawing that asks is redrawn as it moves. */
    fun value(key: String, i: Int): Double? = at(progress, key, i)
    val lo: Double get() = fromLo + (toLo - fromLo) * progress
    val hi: Double get() = fromHi + (toHi - fromHi) * progress

    /** Starts from what's showing towards new figures, and says how long to take; none when they're what it has. */
    fun retarget(keys: List<String>, values: Map<String, List<Double?>>, lo: Double, hi: Double): Int? {
        if (keys == this.keys && values == to && lo == toLo && hi == toHi) return null
        val t = progress
        val same = keys == this.keys
        if (same) {
            from = to.mapValues { (k, v) -> v.indices.map { at(t, k, it) } }
            fromLo = fromLo + (toLo - fromLo) * t
            fromHi = fromHi + (toHi - fromHi) * t
        } else {
            from = values.mapValues { (_, v) -> v.map { if (it == null) null else 0.0 } }
            fromLo = lo
            fromHi = hi
        }
        this.keys = keys
        to = values
        toLo = lo
        toHi = hi
        progress = 0f
        return if (same) 380 else 620
    }
}

/** The chart's moving figures: drawn as they are when the chart first shows, moving to each change after that. */
@Composable
private fun rememberMorph(keys: List<String>, values: Map<String, List<Double?>>, lo: Double, hi: Double): Morph {
    // A disabled animator must draw the target on the very first frame.
    val instant = rememberCoroutineScope().coroutineContext[MotionDurationScale]?.scaleFactor == 0f
    if (instant) return remember(keys, values, lo, hi) { Morph(keys, values, lo, hi) }
    val morph = remember { Morph(keys, values, lo, hi) }
    val move = remember(keys, values, lo, hi) { Move(morph.retarget(keys, values, lo, hi)) }
    LaunchedEffect(move) { move.millis?.let { millis -> animate(0f, 1f, animationSpec = tween(millis, easing = FastOutSlowInEasing)) { v, _ -> morph.progress = v } } }
    return morph
}

/** One move of a chart to new figures, over [millis]; none for a chart that already has them. A new one each time, so each starts its own animation. */
private class Move(val millis: Int?)

/** A light tick under the finger at each new month. */
private fun HapticFeedback.tick() = performHapticFeedback(HapticFeedbackType.SegmentTick)

/** A legend name hidden or shown; the last one showing stays. */
private fun toggled(hidden: Set<String>, label: String, legend: List<LegendItem>): Set<String> =
    if (label in hidden) hidden - label else if (legend.count { it.label !in hidden && it.label != label } == 0) hidden else hidden + label

/**
 * Columns by month (or any keys): one series, stacked series (positives up, negatives down) or
 * grouped series side by side, with an optional overlay line and average rule. With a [legend], its
 * names hide and show their series and the scale follows. Without [readout] the figures over the
 * chart are left out, for a page whose own figures say them: a picked month still has its bubble.
 */
@Composable
internal fun ColumnChart(model: ColumnModel, legend: List<LegendItem> = emptyList(), modifier: Modifier = Modifier, height: Dp = 220.dp, readout: Boolean = true, pin: ChartPick? = null) {
    // Hidden amounts (AmountPrivacy): a chart of amounts, its axis written in masks, is concealed whole;
    // its shape would still give the figures away.
    if (concealChart(model.tickLabels)) ConcealedChart(height, modifier) else ColumnChartView(model, legend, modifier, height, readout, pin)
}

@Composable
private fun ColumnChartView(model: ColumnModel, legend: List<LegendItem>, modifier: Modifier, height: Dp, readout: Boolean, pin: ChartPick?) {
    val palette = reportPalette()
    val measurer = rememberTextMeasurer()
    var hidden by remember(model.label) { mutableStateOf(emptySet<String>()) }
    val m = remember(model, hidden) { model.without(hidden) }
    val axis = rememberAxis(m.tickLabels, measurer, palette.axis)
    val count = m.keys.size
    var preview by remember(m.label, m.keys, pin) { mutableIntStateOf(-1) }
    fun selection() = if (preview >= 0 || pin == null) preview else m.keys.indexOf(pin.month)
    fun commit(index: Int) {
        if (pin == null) preview = index
        else {
            pin.month = m.keys.getOrNull(index)
            preview = -1
        }
    }
    val selected = selection()
    val glide = rememberPinGlide(selected.takeIf { it in 0 until count } ?: -1, pin == null || preview >= 0)
    OnTapAway { if (pin == null) preview = -1 }
    val shown = if (selected in 0 until count) selected else m.opening
    val values = remember(m) { buildMap { m.series.forEach { put(it.key, it.values) }; m.line?.let { put("__line", it.values) } } }
    val morph = rememberMorph(m.keys, values, m.ticks.first(), m.ticks.last())
    val haptics = LocalHapticFeedback.current
    var width by remember { mutableIntStateOf(0) }
    Column(modifier.fillMaxWidth()) {
        if (readout && shown >= 0) ChartReadout(m.titles[shown], m.readouts[shown], unit = m.unit)
        // Months run left to right in either language, as the chart is drawn.
        CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
        Box(Modifier.fillMaxWidth().height(height).onSizeChanged { width = it.width }.semantics { contentDescription = spokenAmounts(m.label) }
            .pointerInput(m.keys, axis.width, pin) {
                fun at(x: Float): Int {
                    val left = plotLeft(axis)
                    val band = (size.width - left - 6.dp.toPx()) / max(1, count)
                    return floor((x - left) / band).toInt().coerceIn(0, max(0, count - 1))
                }
                detectTapGestures { o -> val i = at(o.x); commit(if (i == selection()) -1 else i.also { haptics.tick() }) }
            }
            .pointerInput(m.keys, axis.width, pin) {
                fun at(x: Float): Int {
                    val left = plotLeft(axis)
                    val band = (size.width - left - 6.dp.toPx()) / max(1, count)
                    return floor((x - left) / band).toInt().coerceIn(0, max(0, count - 1))
                }
                fun pick(i: Int) { if (i != selection()) { preview = i; haptics.tick() } }
                detectHorizontalDragGestures(onDragEnd = { if (preview >= 0) commit(preview) }, onDragCancel = { preview = -1 }, onDragStart = { pick(at(it.x)) }) { change, _ -> change.consume(); pick(at(change.position.x)) }
            }
            .drawWithCache {
                val frame = plotFrame(size, axis, morph.lo, morph.hi)
                val n = max(1, count)
                val band = frame.width / n
                val x = { i: Int -> frame.left + band * (i + 0.5f) }
                val barMax = 24.dp.toPx()
                val gap = 2.dp.toPx()
                val radius = 4.dp.toPx()
                val y0 = frame.y(0.0)
                val bars = ArrayList<Bar>()
                fun v(key: String, i: Int) = morph.value(key, i) ?: 0.0
                if (m.grouped) {
                    val ns = max(1, m.series.size)
                    val groupWidth = min(band * 0.8f, ns * barMax + (ns - 1) * gap)
                    val each = max(2.dp.toPx(), (groupWidth - (ns - 1) * gap) / ns)
                    for (i in 0 until count) m.series.forEachIndexed { k, s ->
                        val value = v(s.key, i)
                        if (value == 0.0) return@forEachIndexed
                        val left = x(i) - groupWidth / 2 + k * (each + gap)
                        val h = abs(frame.y(value) - y0)
                        (if (value > 0) barPath(left, frame.y(value), each, h, true, true, radius) else barPath(left, y0, each, h, false, true, radius))
                            ?.let { bars.add(Bar(it, palette.color(s.color), i)) }
                    }
                } else {
                    val bw = min(barMax, max(2.dp.toPx(), band * 0.62f))
                    for (i in 0 until count) {
                        var top = y0
                        var bottom = y0
                        val stacked = m.series.filter { v(it.key, i) != 0.0 }
                        val lastUp = stacked.lastOrNull { v(it.key, i) > 0 }
                        val lastDown = stacked.lastOrNull { v(it.key, i) < 0 }
                        stacked.forEach { s ->
                            val value = v(s.key, i)
                            val h = abs(frame.y(value) - y0)
                            if (value > 0) {
                                val yTop = top - h
                                barPath(x(i) - bw / 2, yTop, bw, h - (if (top != y0) gap else 0f), true, s === lastUp, radius)?.let { bars.add(Bar(it, palette.color(s.color), i)) }
                                top = yTop
                            } else {
                                val offset = if (bottom != y0) gap else 0f
                                barPath(x(i) - bw / 2, bottom + offset, bw, h - offset, false, s === lastDown, radius)?.let { bars.add(Bar(it, palette.color(s.color), i)) }
                                bottom += h
                            }
                        }
                    }
                }
                val picked = selected.takeIf { it in 0 until count } ?: -1
                val line = m.line?.let { linePath({ i -> morph.value("__line", i) }, count, x, frame) }
                val lastLine = m.line?.values?.indexOfLast { it != null } ?: -1
                val average = m.averageText?.let { measurer.measure(it, palette.note) }
                val labels = xLabels(m.xTicks, x, measurer, palette, picked)
                val dash = soFarDash()
                onDrawBehind {
                    drawAxes(frame, m.ticks, axis, palette)
                    // Where the pin is drawn, gliding from the month it was on (read here, so the glide only draws again).
                    val at = pinPlace(picked, glide.value, count)
                    val px = frame.left + band * (at + 0.5f)
                    if (picked >= 0) {
                        // The picked month's column of the plot, washed with rounded ends as a press is.
                        val inset = minOf(2.dp.toPx(), band * .08f)
                        drawRoundRect(palette.hover, Offset(px - band / 2 + inset, frame.top - 4.dp.toPx()), Size(band - inset * 2, frame.bottom - frame.top + 8.dp.toPx()),
                            CornerRadius(minOf(8.dp.toPx(), band / 2)))
                        drawLine(palette.colors.borderStrong, Offset(px, 0f), Offset(px, frame.top), 1f)
                    }
                    bars.forEach { b ->
                        val alpha = when {
                            picked >= 0 && b.index != picked -> Faded
                            b.index == m.partial -> SoFar
                            else -> 1f
                        }
                        drawPath(b.path, b.color, alpha)
                        if (b.index == m.partial) drawPath(b.path, b.color, alpha = if (picked >= 0 && b.index != picked) Faded else 1f, style = Stroke(1.2.dp.toPx(), pathEffect = dash))
                    }
                    if (m.average != null) {
                        val ay = frame.y(m.average)
                        drawLine(palette.colors.text2, Offset(frame.left, ay), Offset(frame.right, ay), 1f)
                        average?.let { haloText(it, Offset(frame.right - it.size.width, ay - 4.dp.toPx() - it.size.height), palette.colors.surface) }
                    }
                    m.line?.let { overlay ->
                        val color = palette.color(overlay.color)
                        line?.let {
                            // A halo keeps the line clear of the bars it crosses.
                            drawPath(it, palette.colors.surface, style = Stroke(5.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
                            drawPath(it, color, style = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
                        }
                        if (picked >= 0) valueBetween(at) { morph.value("__line", it) }?.let { endDot(Offset(px, frame.y(it)), color, palette.colors.surface) }
                        else if (lastLine >= 0) morph.value("__line", lastLine)?.let { endDot(Offset(x(lastLine), frame.y(it)), color, palette.colors.surface) }
                    }
                    drawXLabels(labels, frame)
                }
            }) {
            if (selected in 0 until count && width > 0) {
                val density = LocalDensity.current
                val left = with(density) { plotLeft(axis) }
                val band = (width - left - with(density) { 6.dp.toPx() }) / max(1, count)
                fun at(s: app.urbudget.nativeapp.ColumnSeries) = s.values.getOrElse(selected) { 0.0 }
                val highest = maxOf(0.0, if (m.grouped) m.series.maxOfOrNull(::at) ?: 0.0 else m.series.sumOf { max(0.0, at(it)) },
                    m.line?.values?.getOrNull(selected) ?: 0.0)
                ChartBubble(m.titles[selected], m.readouts[selected], { left + band * (pinPlace(selected, glide.value, count) + 0.5f) }, band / 2f, left, width,
                    with(density) { markY(height, m.ticks, highest) })
            }
        }
        }
        if (legend.isNotEmpty()) ChartLegend(legend, hidden = hidden, onToggle = if (legend.size > 1) ({ label -> hidden = toggled(hidden, label, legend) }) else null)
    }
}

/**
 * Lines over months or days on one axis; a single line gets a 10% wash. [readout] as ColumnChart's.
 * A model with a [LinesModel.span] also compares two days: with two fingers on the chart, the
 * stretch between them is shaded and a bubble says how much changed from one to the other.
 */
@Composable
internal fun LinesChart(model: LinesModel, legend: List<LegendItem> = emptyList(), modifier: Modifier = Modifier, height: Dp = 220.dp, readout: Boolean = true, pin: ChartPick? = null) {
    // As ColumnChart's: a chart of amounts is concealed while they're hidden; one of rates or days stays.
    if (concealChart(model.tickLabels)) ConcealedChart(height, modifier) else LinesChartView(model, legend, modifier, height, readout, pin)
}

@Composable
private fun LinesChartView(model: LinesModel, legend: List<LegendItem>, modifier: Modifier, height: Dp, readout: Boolean, pin: ChartPick?) {
    val palette = reportPalette()
    // Room for every label a chart by the day can draw, so a moving pin or line measures none of them again.
    val measurer = rememberTextMeasurer(cacheSize = 64)
    var hidden by remember(model.label) { mutableStateOf(emptySet<String>()) }
    val m = remember(model, hidden) { model.without(hidden) }
    val axis = rememberAxis(m.tickLabels, measurer, palette.axis)
    val count = m.keys.size
    var preview by remember(m.label, m.keys, pin) { mutableIntStateOf(-1) }
    fun selection() = if (preview >= 0 || pin == null) preview else m.keys.indexOf(pin.month)
    fun commit(index: Int) {
        if (pin == null) preview = index
        else {
            pin.month = m.keys.getOrNull(index)
            preview = -1
        }
    }
    // Two days held under two fingers, earlier first; none once a finger lifts.
    var span by remember(m.keys) { mutableStateOf<IntRange?>(null) }
    val spans = m.span != null && count > 2
    val selected = selection().takeIf { span == null } ?: -1
    val glide = rememberPinGlide(selected.takeIf { it in 0 until count } ?: -1, pin == null || preview >= 0)
    OnTapAway { if (pin == null) preview = -1 }
    val shown = if (selected in 0 until count) selected else m.opening
    val values = remember(m) { m.series.map { it.values } }
    val morph = rememberLineMorph(m.keys, m.series.map { it.key }, values, m.ticks.first(), m.ticks.last(), m.ticks, axis)
    val haptics = LocalHapticFeedback.current
    var width by remember { mutableIntStateOf(0) }
    fun Density.at(x: Float, width: Int): Int {
        val left = plotLeft(axis)
        val step = (width - left - 6.dp.toPx()) / max(1, count - 1)
        return if (count <= 1) 0 else ((x - left) / max(step, 1f)).roundToInt().coerceIn(0, count - 1)
    }
    Column(modifier.fillMaxWidth()) {
        if (readout && shown >= 0) ChartReadout(m.titles[shown], m.readouts[shown], unit = m.unit)
        CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
        Box(Modifier.fillMaxWidth().height(height).onSizeChanged { width = it.width }.semantics { contentDescription = spokenAmounts(m.label) }
            // Outermost, so two fingers take the chart from the one-finger pick under them, and from the page's scrolling.
            .then(if (!spans) Modifier else Modifier.pointerInput(m.keys, axis.width) {
                awaitPointerEventScope {
                    while (true) {
                        val event = awaitPointerEvent(PointerEventPass.Initial)
                        val down = event.changes.filter { it.pressed }
                        if (down.size >= 2) {
                            val a = at(down[0].position.x, size.width)
                            val b = at(down[1].position.x, size.width)
                            val next = min(a, b)..max(a, b)
                            if (next != span) { if (span != null) haptics.tick(); span = next }
                            preview = -1
                            event.changes.forEach { it.consume() }
                        } else if (span != null) {
                            span = null
                            // The finger still down after the other lifts picks nothing until it lifts too.
                            event.changes.forEach { it.consume() }
                        }
                    }
                }
            })
            .pointerInput(m.keys, axis.width, pin) { detectTapGestures { o -> val i = at(o.x, size.width); commit(if (i == selection()) -1 else i.also { haptics.tick() }) } }
            .pointerInput(m.keys, axis.width, pin) {
                fun pick(i: Int) { if (i != selection()) { preview = i; haptics.tick() } }
                detectHorizontalDragGestures(onDragEnd = { if (preview >= 0) commit(preview) }, onDragCancel = { preview = -1 }, onDragStart = { pick(at(it.x, size.width)) }) { change, _ -> change.consume(); pick(at(change.position.x, size.width)) }
            }
            .drawWithCache {
                // What doesn't move with the figures, worked out once: where each day is across, and every label.
                // The lines, their scale and the pin are read as they're drawn, so a moving chart only draws again.
                val left = plotLeft(axis)
                val plotWidth = size.width - 6.dp.toPx() - left
                val step = plotWidth / max(1, count - 1)
                val x = { i: Int -> left + if (count == 1) plotWidth / 2 else step * i }
                val dash = PathEffect.dashPathEffect(floatArrayOf(6.dp.toPx(), 4.dp.toPx()))
                val soFar = soFarDash()
                val partial = m.partial
                val split = if (partial > 0) partial else count
                val picked = selected.takeIf { it in 0 until count } ?: -1
                val lasts = m.series.map { s -> s.values.indexOfLast { it != null } }
                val endLayouts = if (picked >= 0) emptyList() else m.series.indices.map { k -> m.endLabels.getOrNull(k)?.let { measurer.measure(it, palette.note) } }
                val xFrame = plotFrame(size, axis, 0.0, 1.0)
                val labels = xLabels(m.xTicks, x, measurer, palette, picked)
                val stroke = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round)
                val dashed = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round, pathEffect = dash)
                val tailStroke = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round, pathEffect = soFar)
                val shade = palette.colors.accent.copy(alpha = if (palette.colors.dark) .16f else .10f)
                onDrawBehind {
                    val frame = plotFrame(size, axis, morph.lo, morph.hi)
                    val y0 = frame.y(0.0)
                    // Another scale's labels give way to the new ones as the scale moves, rather than crowding in.
                    val p = morph.progress
                    val old = morph.oldTicks?.takeIf { p < 1f }
                    if (old != null) drawAxes(frame, old.first, old.second, palette, alpha = 1f - p)
                    drawAxes(frame, m.ticks, axis, palette, alpha = if (old != null) p else 1f)
                    val between = span
                    if (between != null) {
                        drawRect(shade, Offset(x(between.first), frame.top), Size(x(between.last) - x(between.first), frame.bottom - frame.top))
                        listOf(between.first, between.last).forEach { i -> drawLine(palette.colors.borderStrong, Offset(x(i), frame.top), Offset(x(i), frame.bottom), 1.dp.toPx()) }
                    }
                    // Where the pin is drawn, gliding along the line from the day or month it was on.
                    val at = pinPlace(picked, glide.value, count)
                    val px = left + if (count == 1) plotWidth / 2 else step * at
                    if (picked >= 0) drawLine(palette.colors.borderStrong, Offset(px, 0f), Offset(px, frame.bottom), 1f)
                    // While moving between periods the lines run through the move's own points; settled, through the model's days.
                    val settled = morph.settled
                    val n = if (settled) count else morph.count
                    val along = if (settled) x else { i: Int -> left + if (n <= 1) plotWidth / 2 else plotWidth * i / (n - 1) }
                    m.series.forEachIndexed { k, s ->
                        val color = palette.color(s.color)
                        val value = { i: Int -> morph.value(k, i) }
                        if (m.wash) drawPath(washPath(value, n, along, frame, y0), color.copy(alpha = .1f))
                        drawPath(linePath(value, n, along, frame, 0, if (settled) split else n), color, style = if (s.dashed) dashed else stroke)
                        if (partial > 0 && settled) drawPath(linePath(value, n, along, frame, partial - 1, partial + 1), color, style = tailStroke)
                    }
                    when {
                        between != null -> m.series.forEachIndexed { k, s ->
                            listOf(between.first, between.last).forEach { i -> morph.value(k, i)?.let { endDot(Offset(x(i), frame.y(it)), palette.color(s.color), palette.colors.surface, 5.dp) } }
                        }
                        picked >= 0 -> m.series.forEachIndexed { k, s -> valueBetween(at) { morph.value(k, it) }?.let { endDot(Offset(px, frame.y(it)), palette.color(s.color), palette.colors.surface, 5.dp) } }
                        else -> {
                            // The line's own figure by its end, clear of the line that runs up to it, and nudged down where two would touch.
                            var floor = Float.NEGATIVE_INFINITY
                            val ends = if (settled) lasts else m.series.indices.map { k -> (n - 1 downTo 0).firstOrNull { morph.value(k, it) != null } ?: -1 }
                            m.series.indices.filter { ends[it] >= 0 }.map { k -> k to frame.y(morph.value(k, ends[k]) ?: 0.0) }.sortedBy { it.second }.forEach { (k, py) ->
                                endDot(Offset(along(ends[k]), py), palette.color(m.series[k].color), palette.colors.surface)
                                endLayouts.getOrNull(k)?.let { layout ->
                                    val from = along(ends[k]) - 8.dp.toPx() - layout.size.width
                                    val half = layout.size.height / 2f
                                    val near = (ends[k] downTo 0).takeWhile { it == ends[k] || along(it + 1) >= from }.mapNotNull { morph.value(k, it)?.let(frame::y) }
                                    val over = near.min() - half - 2.dp.toPx()
                                    val top = max(if (over >= frame.top) over else near.max() + half + 2.dp.toPx(), floor + 14.dp.toPx())
                                    floor = top
                                    haloText(layout, Offset(from, top - half), palette.colors.surface)
                                }
                            }
                        }
                    }
                    drawXLabels(labels, xFrame)
                }
            }) {
            val density = LocalDensity.current
            val between = span
            if (between != null && width > 0) {
                val left = with(density) { plotLeft(axis) }
                val step = (width - left - with(density) { 6.dp.toPx() }) / max(1, count - 1)
                val highest = m.series.flatMap { s -> between.mapNotNull { s.values.getOrNull(it) } }.maxOrNull() ?: 0.0
                val from = left + step * between.first
                val to = left + step * between.last
                ChartBubble(Words[R.string.date_range, m.titles[between.first], m.titles[between.last]], m.span?.invoke(between.first, between.last).orEmpty(),
                    { (from + to) / 2 }, (to - from) / 2, left, width, with(density) { markY(height, m.ticks, highest) }, labelled = true)
            } else if (selected in 0 until count && width > 0) {
                val left = with(density) { plotLeft(axis) }
                val step = (width - left - with(density) { 6.dp.toPx() }) / max(1, count - 1)
                val highest = m.series.mapNotNull { it.values.getOrNull(selected) }.maxOrNull() ?: 0.0
                ChartBubble(m.titles[selected], m.readouts[selected], { if (count == 1) left + (width - left) / 2 else left + step * pinPlace(selected, glide.value, count) },
                    with(density) { 6.dp.toPx() }, left, width, with(density) { markY(height, m.ticks, highest) })
            }
        }
        }
        if (legend.isNotEmpty()) ChartLegend(legend, hidden = hidden, onToggle = if (legend.size > 1) ({ label -> hidden = toggled(hidden, label, legend) }) else null)
    }
}

/** The wash under a line, down to zero, lifting where the line has gaps. */
private fun washPath(values: (Int) -> Double?, count: Int, x: (Int) -> Float, frame: Frame, y0: Float): Path = Path().apply {
    var start = -1
    var end = -1
    fun finish() { if (start >= 0) { lineTo(x(end), y0); lineTo(x(start), y0); close() } }
    for (i in 0 until count) {
        val v = values(i)
        if (v == null) { finish(); start = -1 }
        else { if (start < 0) { start = i; moveTo(x(i), frame.y(v)) } else lineTo(x(i), frame.y(v)); end = i }
    }
    finish()
}

/**
 * [values] read at [count] places spread evenly along the same width, on the straight line between
 * its points; a place between a point and a gap takes the nearer point. A line of another period
 * starts from the one that was showing, read this way, so it reshapes rather than rising from zero.
 */
internal fun resampled(values: List<Double?>, count: Int): List<Double?> {
    if (count <= 0) return emptyList()
    if (values.isEmpty()) return List(count) { null }
    val last = values.lastIndex
    return List(count) { i ->
        val place = if (count == 1) last.toDouble() else i.toDouble() * last / (count - 1)
        val lo = floor(place).toInt().coerceIn(0, last)
        val hi = min(last, lo + 1)
        val t = place - lo
        val a = values[lo]
        val b = values[hi]
        when {
            a != null && b != null -> a + (b - a) * t
            a != null && (t < .5 || b == null) -> a
            b != null -> b
            else -> null
        }
    }
}

/**
 * What a line chart draws while it moves, from what was on screen to its model. New figures over
 * the same days move there. Another period's days start from the line that was showing, read along
 * the new days ([resampled]), as the scale moves from the old one to the new: the line reshapes
 * into the new period's without ever leaving the plot, the old axis' labels fading as the new
 * ones come. A series that wasn't there starts from the one in its place. It takes new figures as
 * they're composed, so the first frame with the new days already starts from the old line.
 */
@Stable
private class LineMorph(private var keys: List<String>, private var names: List<String>, values: List<List<Double?>>, lo: Double, hi: Double,
                        private var ticks: List<Double>, private var axis: AxisLabels) {
    private var from = values
    private var to = values
    private var fromLo = lo
    private var fromHi = hi
    private var toLo = lo
    private var toHi = hi
    /** The axis that was showing before this move, fading as the new one comes; none once it has gone. */
    var oldTicks: Pair<List<Double>, AxisLabels>? = null
        private set
    var progress by mutableFloatStateOf(1f)

    private fun at(t: Float, series: Int, i: Int): Double? {
        val b = to.getOrNull(series)?.getOrNull(i) ?: return null
        val a = from.getOrNull(series)?.getOrNull(i) ?: b
        return a + (b - a) * t
    }

    /** The model's own figures, once a move between periods has settled on them. */
    private var target = values
    /**
     * How many points the lines are drawn through, spread evenly across the plot: the model's days,
     * and while moving between periods enough points for both periods' days, so neither line loses a corner.
     */
    var count by mutableIntStateOf(values.firstOrNull()?.size ?: 0)
        private set

    /** Reads the animation, so a drawing that asks is drawn again as it moves. */
    fun value(series: Int, i: Int): Double? = at(progress, series, i)
    val lo: Double get() = fromLo + (toLo - fromLo) * progress
    val hi: Double get() = fromHi + (toHi - fromHi) * progress
    /** Whether the lines are drawn through the model's own days, so its picks and dashes line up with them; read as it's drawn. */
    var settled by mutableStateOf(true)
        private set

    /** Starts from what's showing towards new figures, and says how long to take; none when they're what it has. */
    fun retarget(keys: List<String>, names: List<String>, values: List<List<Double?>>, lo: Double, hi: Double, ticks: List<Double>, axis: AxisLabels): Int? {
        if (keys == this.keys && names == this.names && values == target && lo == toLo && hi == toHi) return null
        val t = progress
        val showing = to.indices.map { s -> to[s].indices.map { at(t, s, it) } }
        val same = keys == this.keys && count == keys.size
        val points = if (same) keys.size else sharedPoints(count, keys.size)
        from = values.indices.map { s ->
            val old = showing.getOrNull(this.names.indexOf(names[s]).takeIf { it >= 0 } ?: s) ?: showing.lastOrNull()
            if (old == null) resampled(values[s], points) else if (same) old else resampled(old, points)
        }
        fromLo = fromLo + (toLo - fromLo) * t
        fromHi = fromHi + (toHi - fromHi) * t
        oldTicks = if (ticks != this.ticks) this.ticks to this.axis else null
        this.keys = keys
        this.names = names
        this.ticks = ticks
        this.axis = axis
        target = values
        to = if (same) values else values.map { resampled(it, points) }
        count = points
        settled = same
        toLo = lo
        toHi = hi
        progress = 0f
        return if (same) 380 else 460
    }

    /** Done moving: the lines are drawn through the model's own days again, looking just as they did. */
    fun settle() {
        if (settled) return
        to = target
        from = target
        count = target.firstOrNull()?.size ?: keys.size
        settled = true
    }
}

/**
 * Enough points spread across a plot to draw a line of [a] points and one of [b] exactly: a count
 * whose steps both lines' steps divide, where that's not too many to draw, else the larger.
 */
internal fun sharedPoints(a: Int, b: Int): Int {
    if (a <= 1 || b <= 1) return max(max(a, b), 1)
    tailrec fun gcd(x: Int, y: Int): Int = if (y == 0) x else gcd(y, x % y)
    val steps = (a - 1).toLong() / gcd(a - 1, b - 1) * (b - 1)
    return if (steps <= 2048) steps.toInt() + 1 else max(a, b)
}

/** A line chart's moving figures: drawn as they are when the chart first shows, moving to each change after that. */
@Composable
private fun rememberLineMorph(keys: List<String>, names: List<String>, values: List<List<Double?>>, lo: Double, hi: Double, ticks: List<Double>, axis: AxisLabels): LineMorph {
    val instant = rememberCoroutineScope().coroutineContext[MotionDurationScale]?.scaleFactor == 0f
    if (instant) return remember(keys, names, values, lo, hi, ticks, axis) { LineMorph(keys, names, values, lo, hi, ticks, axis) }
    val morph = remember { LineMorph(keys, names, values, lo, hi, ticks, axis) }
    val move = remember(keys, names, values, lo, hi) { Move(morph.retarget(keys, names, values, lo, hi, ticks, axis)) }
    LaunchedEffect(move) {
        move.millis?.let { millis -> animate(0f, 1f, animationSpec = tween(millis, easing = FastOutSlowInEasing)) { v, _ -> morph.progress = v } }
        morph.settle()
    }
    return morph
}

/**
 * Parts of a whole as a ring, largest first, the total in the middle. A tap picks a slice: it pulls
 * out, the others fade and the middle says its amount and share; a second tap on it, or on the
 * middle, opens it ([onOpen]). A tap outside the ring lets go. [opens]: the ring opens its slices,
 * though [onOpen] may be held back for a moment.
 */
@Composable
internal fun Donut(slices: List<SliceModel>, centerValue: String, centerLabel: String, picked: String?, onPick: (String?) -> Unit, onOpen: ((String) -> Unit)?,
                   modifier: Modifier = Modifier, size: Dp = 200.dp, openLabel: String = stringResource(R.string.chart_see_transactions), fixedCenter: Boolean = false,
                   opens: Boolean = onOpen != null) {
    val palette = reportPalette()
    val haptics = LocalHapticFeedback.current
    val density = LocalDensity.current
    val measurer = rememberTextMeasurer()
    // A picked slice's link ([openLabel]) sits in the ring's middle while it fits there whole. The hole
    // doesn't grow with the text, so at large text "See transactions" doesn't fit its last line even at
    // the middle's smallest size ("See transacti…", A6-F10): the link takes its own line under the
    // ring instead, at the reader's size, wrapping if it must. A ring that [opens] keeps that line
    // while nothing is picked, and while a reload holds [onOpen] back, so the legend under it never
    // moves under a finger.
    val linkInHole = remember(opens, fixedCenter, openLabel, size, density, measurer) { !opens || fixedCenter || linkFitsHole(openLabel, size, density, measurer) }
    val shown = remember(slices) { slices.filter { it.value > 0 } }
    val angles = remember(shown) {
        val total = shown.sumOf { it.value }.toDouble()
        var a = 0.0
        shown.map { s -> val a0 = a; a += s.value / total * 360.0; a0 to a }
    }
    val chosen = shown.indexOfFirst { it.key == picked }
    // New figures move the slices there from where they are, rather than redrawing the ring.
    val target = remember(shown) { arcsOf(shown) }
    var origin by remember { mutableStateOf(target) }
    var aim by remember { mutableStateOf(target) }
    val move = remember { Animatable(1f) }
    LaunchedEffect(target) {
        if (target === aim) return@LaunchedEffect
        origin = between(origin, aim, move.value)
        aim = target
        move.snapTo(0f)
        move.animateTo(1f, tween(480, easing = FastOutSlowInEasing))
    }
    val pull = remember(picked) { Animatable(0f) }
    LaunchedEffect(picked) { pull.animateTo(1f, spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMediumLow)) }
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(size)
            .pointerInput(shown, picked, onOpen) {
                detectTapGestures { o ->
                    val c = this.size.width / 2f
                    val outer = c - 8.dp.toPx()
                    val r = hypot(o.x - c, o.y - c)
                    if (r < outer * 0.62f) { if (picked != null && picked == shown.getOrNull(chosen)?.key) onOpen?.invoke(picked); return@detectTapGestures }
                    if (r > outer + 8.dp.toPx()) { onPick(null); return@detectTapGestures }
                    var deg = Math.toDegrees(atan2((o.x - c).toDouble(), (c - o.y).toDouble()))
                    if (deg < 0) deg += 360.0
                    val i = angles.indexOfFirst { deg >= it.first && deg < it.second }
                    if (i < 0) return@detectTapGestures
                    val key = shown[i].key
                    if (key == picked) { if (onOpen != null) onOpen(key) else onPick(null) } else { haptics.tick(); onPick(key) }
                }
            }
            .drawWithCache {
                val c = this.size.minDimension / 2
                val middle = Offset(this.size.width / 2, this.size.height / 2)
                val outer = c - 8.dp.toPx()
                val inner = outer * 0.62f
                val mid = (outer + inner) / 2
                val ring = Stroke(outer - inner)
                val topLeft = Offset(middle.x - mid, middle.y - mid)
                val arc = Size(mid * 2, mid * 2)
                // A 2dp surface gap between slices, as an angle at the ring's middle.
                val gapDeg = if (shown.size > 1) Math.toDegrees((2.dp.toPx() / mid).toDouble()).toFloat() else 0f
                val out = 6.dp.toPx() * pull.value
                onDrawBehind {
                    val arcs = between(origin, aim, move.value)
                    if (arcs.isEmpty()) drawCircle(palette.colors.surface2, mid, middle, style = ring)
                    arcs.forEach { piece ->
                        val (s, a0, a1) = Triple(piece.slice, piece.start, piece.end)
                        val start = a0.toFloat()
                        val span = (a1 - a0).toFloat() - gapDeg
                        if (span <= 0f) return@forEach
                        // A category is a tint of its group's colour.
                        // A picked slice comes nearer its group's own colour, so even a light tint stands out from the faded rest.
                        val color = palette.color(s.color).tinted(if (chosen >= 0 && s.key == picked) s.tint / 2 else s.tint)
                        if (chosen >= 0 && s.key == picked) {
                            val rad = Math.toRadians((a0 + a1) / 2)
                            translate(sin(rad).toFloat() * out, -cos(rad).toFloat() * out) {
                                drawArc(color, start - 90 + gapDeg / 2, span, false, topLeft, arc, style = Stroke(outer - inner + 4.dp.toPx() * pull.value))
                            }
                        } else drawArc(color, start - 90 + gapDeg / 2, span, false, topLeft, arc, alpha = if (chosen >= 0) Faded else 1f, style = ring)
                    }
                }
            }, contentAlignment = Alignment.Center) {
            DonutMiddle(if (fixedCenter) null else shown.getOrNull(chosen), centerValue, centerLabel, size, onOpen != null && linkInHole, openLabel)
        }
        if (!linkInHole) {
            val open = shown.getOrNull(chosen)?.key?.takeIf { onOpen != null && it != "__other" }
            Text(openLabel, Modifier.padding(top = 2.dp).clip(RoundedCornerShape(8.dp))
                .then(if (open != null) Modifier.clickable(role = Role.Button) { onOpen?.invoke(open) } else Modifier.alpha(0f).clearAndSetSemantics { })
                .padding(horizontal = 8.dp, vertical = 2.dp),
                color = ur.accent, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center)
        }
    }
}

/** A slice of the ring where it is drawn, from [start] to [end] degrees clockwise from the top. */
private class Arc(val slice: SliceModel, val start: Double, val end: Double)

/** The slices round the ring, each after the one before, in proportion to their values. */
private fun arcsOf(shown: List<SliceModel>): List<Arc> {
    val total = shown.sumOf { it.value }.toDouble()
    var at = 0.0
    return shown.map { s -> val a0 = at; at += s.value / total * 360.0; Arc(s, a0, at) }
}

/**
 * The ring [t] of the way (0 to 1) from [from] to [to]: a slice in both moves and resizes, a new
 * one opens from nothing in its place, and one that has gone closes where it was. The slices keep
 * one order, so none crosses another.
 */
private fun between(from: List<Arc>, to: List<Arc>, t: Float): List<Arc> {
    if (t >= 1f || from === to) return to
    val keys = to.map { it.slice.key }.toMutableList()
    from.forEachIndexed { i, arc ->
        if (arc.slice.key !in keys) {
            val before = (i - 1 downTo 0).map { from[it].slice.key }.firstOrNull { it in keys }
            keys.add(if (before == null) 0 else keys.indexOf(before) + 1, arc.slice.key)
        }
    }
    val was = from.associateBy { it.slice.key }
    val now = to.associateBy { it.slice.key }
    var atWas = 0.0
    var atNow = 0.0
    return keys.map { key ->
        val a = was[key]
        val b = now[key]
        val (s0, e0) = (a?.start ?: atWas) to (a?.end ?: atWas)
        val (s1, e1) = (b?.start ?: atNow) to (b?.end ?: atNow)
        atWas = e0
        atNow = e1
        Arc((b ?: a)!!.slice, s0 + (s1 - s0) * t, e0 + (e1 - e0) * t)
    }
}

/**
 * What the ring's middle says: the total, or the picked slice. Each line is kept to the width of
 * the hole at its own height (the circle narrows above and below its middle), so nothing reaches
 * the ring: the figure shrinks to fit. A picked slice's share sits beside its name to save a line
 * while both fit there; when they don't, the share takes a line of its own under the name, and a
 * name too long for its line wraps onto a second ([MiddleName]), so a group's name is never cut
 * ("Grocer… · 70.7%"). A small ring, too small for an amount, says the picked slice's share instead.
 * With [opens], the picked slice's link is the last line; Donut leaves it out ([opens] false) when
 * it wouldn't fit whole, and puts it under the ring.
 */
@Composable
private fun DonutMiddle(slice: SliceModel?, centerValue: String, centerLabel: String, size: Dp, opens: Boolean, openLabel: String) {
    val density = LocalDensity.current
    val measurer = rememberTextMeasurer()
    val small = size < 160.dp
    val figure = when {
        slice == null -> centerValue
        small -> slice.share.ifEmpty { slice.valueText }
        else -> slice.valueText.ifEmpty { centerValue }
    }
    val share = if (slice != null && !small) slice.share else ""
    val link = slice != null && opens && slice.key != "__other"
    val label = slice?.let { Money.own(it.label) } ?: centerLabel
    // Each line's height at the reader's text size. The hole doesn't grow with the text, so the words
    // in it stop growing at 1.3 times: past that the figure would shrink back below its floor and be
    // cut ("$358."). The legend under the ring keeps the reader's size.
    val cap = middleCap(density.fontScale)
    // The first way of setting the name out whose words all fit their lines at the middle's smallest
    // size, the link's too: measured once for each name, figure and size.
    val layout = remember(label, share, figure, size, density, link, openLabel) {
        val px = { d: Dp -> with(density) { d.roundToPx() } }
        val least = 9.sp * cap
        fun width(text: String, style: TextStyle) = measurer.measure(text, style, maxLines = 1, softWrap = false, density = density).size.width
        val nameStyle = TextStyle(fontSize = least)
        val shareStyle = Tabular.merge(TextStyle(fontSize = 12.sp * cap))
        val figureFits = { w: Dp -> width(figure, Tabular.merge(TextStyle(fontWeight = FontWeight.Bold, fontSize = least))) <= px(w) }
        val linkFits = { w: Dp -> width(openLabel, TextStyle(fontWeight = FontWeight.SemiBold, fontSize = least)) <= px(w) }
        pickMiddle(size, share.isNotEmpty(), middleLine(density, 22.sp), middleLine(density, 16.sp), if (link) middleLine(density, 16.sp) + 2.dp else null) { way, widths ->
            figureFits(widths[0]) && (!link || linkFits(widths.last())) && when (way) {
                MiddleName.Inline -> width(label, nameStyle) + (if (share.isEmpty()) 0 else width(" · $share", shareStyle)) <= px(widths[1])
                MiddleName.ShareUnder -> width(label, nameStyle) <= px(widths[1]) && width(share, shareStyle) <= px(widths[2])
                MiddleName.TwoLines -> measurer.keepsWords(label, nameStyle, px(minOf(widths[1], widths[2])), 2) && width(share, shareStyle) <= px(widths[3])
                MiddleName.TwoLinesNoShare -> measurer.keepsWords(label, nameStyle, px(minOf(widths[1], widths[2])), 2)
            }
        }
    }
    val widths = holeWidths(size, middleHeights(layout, middleLine(density, 22.sp), middleLine(density, 16.sp), if (link) middleLine(density, 16.sp) + 2.dp else null))
    val nameWidth = if (layout.nameLines == 2) minOf(widths[1], widths[2]) else widths[1]
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        BasicText(figure, Modifier.widthIn(max = widths[0]).spokenAmounts(figure), style = Tabular.merge(TextStyle(color = ur.text, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)),
            maxLines = 1, autoSize = TextAutoSize.StepBased(minFontSize = 9.sp * cap, maxFontSize = 17.sp * cap, stepSize = 0.5.sp))
        Row(Modifier.widthIn(max = nameWidth), verticalAlignment = Alignment.CenterVertically) {
            // A long name gets smaller to fit the hole before it takes another line.
            BasicText(label, Modifier.weight(1f, fill = false).then(if (slice == null) Modifier.spokenAmounts(centerLabel) else Modifier),
                style = TextStyle(color = if (slice != null) ur.text2 else ur.muted, textAlign = TextAlign.Center), maxLines = layout.nameLines, overflow = TextOverflow.Ellipsis,
                autoSize = TextAutoSize.StepBased(minFontSize = 9.sp * cap, maxFontSize = 12.sp * cap, stepSize = 0.5.sp))
            if (share.isNotEmpty() && layout == MiddleName.Inline) Text(" · $share", color = ur.muted, fontSize = 12.sp * cap, maxLines = 1, style = Tabular)
        }
        if (share.isNotEmpty() && layout.shareLine) Text(share, Modifier.widthIn(max = widths[1 + layout.nameLines]), color = ur.muted, fontSize = 12.sp * cap, maxLines = 1, style = Tabular)
        if (link) BasicText(openLabel, Modifier.padding(top = 2.dp).widthIn(max = widths.last()),
            style = TextStyle(color = ur.accent, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center), maxLines = 1, overflow = TextOverflow.Ellipsis,
            autoSize = TextAutoSize.StepBased(minFontSize = 9.sp * cap, maxFontSize = 12.sp * cap, stepSize = 0.5.sp))
    }
}

/**
 * How the ring's middle sets out its name and a picked slice's share, from the most compact: the
 * share beside the name on one line; the share on its own line under the name; the name on two lines
 * over the share; the name on two lines with no share (the legend under the ring has it).
 */
internal enum class MiddleName(val nameLines: Int, val shareLine: Boolean) {
    Inline(1, false), ShareUnder(1, true), TwoLines(2, true), TwoLinesNoShare(2, false)
}

/** The heights of the middle's lines set out [way]: the figure ([figure] tall), the name's and the share's ([line] each), and the link's ([link]), if any. */
internal fun middleHeights(way: MiddleName, figure: Dp, line: Dp, link: Dp?): List<Dp> =
    listOf(figure) + List(way.nameLines) { line } + listOfNotNull(line.takeIf { way.shareLine }, link)

/**
 * The first way of setting the middle out ([MiddleName], a share or none: [share]) whose words [fit]
 * the hole's lines at that layout ([holeWidths]); none fitting, the name stays on one line, cut short.
 */
internal fun pickMiddle(size: Dp, share: Boolean, figure: Dp, line: Dp, link: Dp?, fit: (MiddleName, List<Dp>) -> Boolean): MiddleName =
    MiddleName.entries.filter { share || !it.shareLine }.firstOrNull { fit(it, holeWidths(size, middleHeights(it, figure, line, link))) } ?: MiddleName.Inline

/** A line of the middle, [size] at the reader's text size up to [MiddleTextScale], as tall as it's drawn. */
private fun middleLine(density: Density, size: androidx.compose.ui.unit.TextUnit): Dp = with(density) { (size * middleCap(fontScale)).toDp() }

/** The most the words in the ring's middle grow with the reader's text size: the hole doesn't grow. */
private const val MiddleTextScale = 1.3f

/** What the ring's middle multiplies its sizes by at [fontScale], so its words grow no more than [MiddleTextScale]. */
private fun middleCap(fontScale: Float) = minOf(fontScale, MiddleTextScale) / fontScale

/** The heights of the middle's lines: the figure, the name, and with [link] the link to the slice's transactions. */
private fun middleLines(density: Density, link: Boolean): List<Dp> = with(density) {
    val cap = middleCap(fontScale)
    val line = (16.sp * cap).toDp()
    listOfNotNull((22.sp * cap).toDp(), line, if (link) line + 2.dp else null)
}

/**
 * How wide the hole of a ring [size] across is at each line, the lines stacked about its middle: the
 * circle narrows above and below it, and the radius keeps a little air from the ring.
 */
internal fun holeWidths(size: Dp, heights: List<Dp>): List<Dp> {
    val r = ((size / 2 - 8.dp) * 0.62f - 5.dp).value
    var top = -heights.fold(0.dp) { sum, h -> sum + h }.value / 2
    return heights.map { h ->
        val far = maxOf(abs(top), abs(top + h.value))
        top += h.value
        if (far >= r) 0.dp else (2 * kotlin.math.sqrt(r * r - far * far)).dp
    }
}

/** Whether [label] fits whole on the middle's last line at the smallest size the middle's words take. */
private fun linkFitsHole(label: String, size: Dp, density: Density, measurer: TextMeasurer): Boolean {
    val room = holeWidths(size, middleLines(density, true)).last()
    val style = TextStyle(fontWeight = FontWeight.SemiBold, fontSize = 9.sp * middleCap(density.fontScale))
    return measurer.measure(label, style, maxLines = 1, softWrap = false, density = density).size.width <= with(density) { room.roundToPx() }
}

/**
 * A ranked bar under its name, amount and share. While a slice or row is picked ([picked] is
 * false for the others), the others fade and the picked one is marked, its next tap opening it
 * ([openLabel] says what).
 */
@Composable
internal fun BarRowView(row: BarRowModel, defaultColor: Int, onClick: (() -> Unit)?, picked: Boolean? = null, openLabel: String = stringResource(R.string.chart_see_transactions)) {
    val palette = reportPalette()
    // New figures grow or shrink the bar from where it was.
    val fraction by animateFloatAsState(row.fraction.coerceIn(0f, 1f), tween(480, easing = FastOutSlowInEasing), label = "bar")
    Column(Modifier.fillMaxWidth().chosenWash(picked == true, ur.surface2, Color.Transparent)
        .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier).padding(horizontal = 16.dp, vertical = 9.dp),
        verticalArrangement = Arrangement.spacedBy(5.dp)) {
        val fade = if (picked == false) .45f else 1f
        // As on the ring: the picked row's colour comes nearer its group's own.
        val tint = if (picked == true) row.tint / 2 else row.tint
        // The name beside its figures while it fits there on one line; at the largest text the figures
        // go under it, whole, rather than the name shrinking to a letter. The name wraps rather than
        // being cut: cut to one line, it would always measure as fitting, and "Coffee & Cafés" read
        // "Coffee & Caf…" beside its figures (A6-F10).
        BesideOrUnder(gap = 8.dp, startLines = 1, underAtEnd = true, start = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (row.color != null) { Box(Modifier.size(10.dp).clip(RoundedCornerShape(2.dp)).background(palette.color(row.color).tinted(tint).copy(alpha = fade))); Spacer(Modifier.width(8.dp)) }
                Text(Money.own(row.label), color = ur.text.copy(alpha = fade), style = MaterialTheme.typography.bodyMedium)
            }
        }) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(row.valueText, Modifier.spokenAmounts(row.valueText), color = ur.text.copy(alpha = fade), style = MaterialTheme.typography.bodyMedium.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
                // Apart from the amount however wide the share grows.
                row.detail?.let { Text(it, Modifier.padding(start = 8.dp).widthIn(min = 44.dp).spokenAmounts(it), color = ur.muted.copy(alpha = fade), style = MaterialTheme.typography.bodySmall.merge(Tabular), textAlign = TextAlign.End, maxLines = 1) }
                if (picked == true && onClick != null) Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, openLabel, Modifier.padding(start = 2.dp).size(18.dp), tint = ur.accent)
            }
        }
        row.note?.let { Text(it, Modifier.padding(start = if (row.color != null) 18.dp else 0.dp).spokenAmounts(it), color = ur.muted.copy(alpha = fade), style = MaterialTheme.typography.bodySmall.merge(Tabular), maxLines = 1) }
        Box(Modifier.fillMaxWidth().height(10.dp)) {
            if (fraction > 0f) Box(Modifier.fillMaxHeight().fillMaxWidth(fraction)
                .clip(RoundedCornerShape(topEnd = 4.dp, bottomEnd = 4.dp)).background(palette.color(row.color ?: defaultColor).tinted(tint).copy(alpha = fade)))
        }
    }
}

/**
 * Twelve months of spending as small columns, the report's own months in colour and the rest grey.
 * A tap on a column goes to that month ([onPick]; null while the figures are an earlier request's).
 */
@Composable
internal fun MonthStrip(model: StripModel, modifier: Modifier = Modifier, onPick: ((String) -> Unit)?) {
    val palette = reportPalette()
    val top = max(1L, model.values.maxOrNull() ?: 1L)
    val hint = stringResource(R.string.period_show_month)
    // Hidden amounts (AmountPrivacy): the columns' heights would compare the months' spending, so
    // they're drawn alike; the strip still picks a month.
    val flat = AmountPrivacy.hidden
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        // Months run left to right in either language, as on the reports' other charts.
        CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) { BoxWithConstraints(Modifier.fillMaxWidth()) {
            // As many columns named as leave the names apart: at large text, every second or third.
            val measurer = rememberTextMeasurer()
            val room = with(LocalDensity.current) { (maxWidth + 2.dp).toPx() } / max(1, model.months.size)
            val step = remember(model, room, measurer) {
                val widest = model.labels.maxOfOrNull { measurer.measure(it, TextStyle(fontSize = 11.sp, fontWeight = FontWeight.SemiBold), maxLines = 1, softWrap = false).size.width } ?: 0
                (model.labelStep..max(model.labelStep, model.months.size)).firstOrNull { widest <= room * it } ?: model.labelStep
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.Bottom) {
                model.months.forEachIndexed { i, month ->
                    val on = model.selected?.contains(i) == true
                    val spoken = model.texts.getOrElse(i) { "" }
                    val height by animateDpAsState(if (flat) 6.dp else maxOf(2.dp, 44.dp * (max(0L, model.values.getOrElse(i) { 0L }).toFloat() / top)), tween(420, easing = FastOutSlowInEasing), label = "column")
                    val fill by animateColorAsState(if (on) palette.series[0] else palette.other.copy(alpha = .5f), tween(220), label = "column colour")
                    Column(Modifier.weight(1f).then(if (step == 1) Modifier.clip(RoundedCornerShape(8.dp)) else Modifier)
                        .then(if (onPick != null) Modifier.clickable(onClickLabel = hint, role = Role.Button) { onPick(month) } else Modifier)
                        .semantics { contentDescription = spokenAmounts(spoken); selected = on }
                        .padding(top = 4.dp, bottom = 2.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Box(Modifier.height(44.dp).padding(horizontal = 5.dp).widthIn(max = 22.dp).fillMaxWidth(), contentAlignment = Alignment.BottomCenter) {
                            Box(Modifier.fillMaxWidth().height(height).clip(RoundedCornerShape(topStart = 4.dp, topEnd = 4.dp)).background(fill))
                        }
                        Text(if (model.labelled(i, step)) model.labels.getOrElse(i) { "" } else " ", Modifier.wrapContentWidth(Alignment.CenterHorizontally, unbounded = true), color = if (on) ur.text else ur.muted, fontSize = 11.sp,
                            fontWeight = if (on) FontWeight.SemiBold else FontWeight.Normal, maxLines = 1, softWrap = false, overflow = TextOverflow.Visible)
                    }
                }
            }
        } }
        // The comparison under it fades from one month's to the next. Over a single month the line keeps
        // its height when there's none (the first month of the strip), so stepping doesn't move the page.
        if (model.note != null || model.selected?.let { it.first == it.last } == true) Crossfade(model.note, animationSpec = tween(220), label = "strip note") { note ->
            Text(note ?: " ", Modifier.padding(horizontal = 4.dp).spokenAmounts(note), color = ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular))
        }
    }
}

/** A change either side of a centre line: less to the left, more to the right. */
@Composable
internal fun DivergingRowView(row: DivRowModel) {
    val palette = reportPalette()
    val color = palette.color(row.color)
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 9.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
        // The name beside its figures while it fits; at the largest text they go under it, whole, as a ranked bar's do.
        BesideOrUnder(gap = 8.dp, startLines = 1, underAtEnd = true, start = {
            Text(Money.own(row.label), color = ur.text, style = MaterialTheme.typography.bodyMedium)
        }) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End), itemVerticalAlignment = Alignment.CenterVertically) {
                Text(row.valueText, Modifier.spokenAmounts(row.valueText), color = ur.text, style = MaterialTheme.typography.bodyMedium.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
                Text(row.detail, Modifier.spokenAmounts(row.detail), color = ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular), maxLines = 1)
            }
        }
        // A number line: less to the left and more to the right in either language, as the charts draw.
        // Hidden amounts (AmountPrivacy): the bars' lengths compare the changes, so they're left out.
        if (!AmountPrivacy.hidden) CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) { Row(Modifier.fillMaxWidth().height(14.dp)) {
            Box(Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.CenterEnd) {
                if (row.fraction < 0f) Box(Modifier.fillMaxHeight().fillMaxWidth(-row.fraction).clip(RoundedCornerShape(topStart = 4.dp, bottomStart = 4.dp)).background(color))
            }
            Box(Modifier.width(1.dp).fillMaxHeight().background(ur.borderStrong))
            Box(Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.CenterStart) {
                if (row.fraction > 0f) Box(Modifier.fillMaxHeight().fillMaxWidth(row.fraction).clip(RoundedCornerShape(topEnd = 4.dp, bottomEnd = 4.dp)).background(color))
            }
        } }
    }
}

/**
 * Days a month at a time, as a calendar: each day shaded in five steps by how much was spent, its
 * date in the corner. Swipe or use the arrows for other months; it opens on the latest. Days
 * outside the report's range are left plain.
 */
@Composable
internal fun MonthCalendar(model: HeatModel, selected: Int, onDay: (Int) -> Unit, modifier: Modifier = Modifier) {
    val palette = reportPalette()
    val months = remember(model) { model.days.map { it.take(7) }.distinct() }
    val index = remember(model) { model.days.withIndex().associate { (i, d) -> d to i } }
    // The week starts where the report's does: the first day's weekday less its place in the week.
    val weekStart = remember(model) { model.days.firstOrNull()?.let { (jsWeekday(LocalDate.parse(it)) - model.lead + 7) % 7 } ?: 0 }
    val pager = rememberPagerState(initialPage = max(0, months.lastIndex)) { months.size }
    val scope = rememberCoroutineScope()
    LaunchedEffect(selected) {
        model.days.getOrNull(selected)?.take(7)?.let { months.indexOf(it) }?.takeIf { it >= 0 && it != pager.currentPage }?.let { pager.animateScrollToPage(it) }
    }
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton({ scope.launch { pager.animateScrollToPage(pager.currentPage - 1) } }, enabled = pager.currentPage > 0) {
                Icon(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, stringResource(R.string.month_previous), tint = if (pager.currentPage > 0) ur.accent else ur.border)
            }
            Text(months.getOrNull(pager.currentPage)?.let { reportMonthName(it) }.orEmpty(), Modifier.weight(1f), color = ur.text,
                style = MaterialTheme.typography.titleSmall, textAlign = TextAlign.Center, maxLines = 1)
            IconButton({ scope.launch { pager.animateScrollToPage(pager.currentPage + 1) } }, enabled = pager.currentPage < months.lastIndex) {
                Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, stringResource(R.string.month_next), tint = if (pager.currentPage < months.lastIndex) ur.accent else ur.border)
            }
        }
        Row(Modifier.fillMaxWidth()) {
            (0 until 7).forEach { k -> Text(weekdayName((k + weekStart) % 7, short = true), Modifier.weight(1f), color = ur.muted, fontSize = 11.sp, textAlign = TextAlign.Center, maxLines = 1) }
        }
        HorizontalPager(pager, Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top, beyondViewportPageCount = 1) { page ->
            val month = YearMonth.parse(months[page])
            val lead = (jsWeekday(month.atDay(1)) - weekStart + 7) % 7
            val cells = List(lead) { null } + (1..month.lengthOfMonth()).map { month.atDay(it).toString() }
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                cells.chunked(7).forEach { week ->
                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        (0 until 7).forEach { k ->
                            val day = week.getOrNull(k)
                            val i = day?.let { index[it] }
                            Box(Modifier.weight(1f).aspectRatio(1.15f)) {
                                if (day != null) DayCell(day.takeLast(2).trimStart('0'), i?.let { model.levels[it] }, i != null && i == selected, palette,
                                    if (i != null) ({ onDay(i) }) else null)
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun DayCell(date: String, level: Int?, picked: Boolean, palette: ReportPalette, onClick: (() -> Unit)?) {
    val shape = RoundedCornerShape(8.dp)
    val fill = if (level == null) Color.Transparent else palette.heat[level.coerceIn(0, 5)]
    val ink = if (level == null) ur.muted.copy(alpha = .55f) else palette.heatInk(level.coerceIn(0, 5))
    Box(Modifier.fillMaxSize().clip(shape).background(fill)
        .then(if (level == 0) Modifier.border(1.dp, ur.border, shape) else Modifier)
        .then(if (picked) Modifier.border(2.dp, ur.text, shape) else Modifier)
        .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
        .padding(horizontal = 5.dp, vertical = 3.dp)) {
        Text(date, color = ink, fontSize = 11.sp, fontWeight = if (picked) FontWeight.Bold else FontWeight.Medium, style = Tabular)
    }
}

/** The calendar's key: an empty day, then less to more. */
@Composable
internal fun HeatLegend() {
    val palette = reportPalette()
    Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        HeatSwatch(palette, 0)
        Text(stringResource(R.string.chart_no_spending), Modifier.padding(start = 4.dp), color = ur.text2, fontSize = 12.sp)
        Spacer(Modifier.weight(1f))
        Text(stringResource(R.string.chart_less), Modifier.padding(end = 4.dp), color = ur.text2, fontSize = 12.sp)
        (1..5).forEach { HeatSwatch(palette, it); Spacer(Modifier.width(3.dp)) }
        Text(stringResource(R.string.chart_more), color = ur.text2, fontSize = 12.sp)
    }
}

@Composable
private fun HeatSwatch(palette: ReportPalette, level: Int) {
    Box(Modifier.size(11.dp).clip(RoundedCornerShape(2.dp)).background(palette.heat[level])
        .then(if (level == 0) Modifier.border(1.dp, ur.border, RoundedCornerShape(2.dp)) else Modifier))
}

/**
 * Tiles with areas in proportion to their values, each in its group's colour; labels where they fit.
 * A tap picks a tile (the others fade); a second tap opens it.
 */
@Composable
internal fun Treemap(items: List<TreemapItem>, picked: String?, onPick: (TreemapItem?) -> Unit, onOpen: (TreemapItem) -> Unit, modifier: Modifier = Modifier,
                     height: Dp = 280.dp, label: String = stringResource(R.string.chart_spending_by_payee)) {
    val palette = reportPalette()
    val measurer = rememberTextMeasurer()
    val haptics = LocalHapticFeedback.current
    var box by remember { mutableStateOf(IntSize.Zero) }
    val sorted = remember(items) { items.filter { it.value > 0 }.sortedByDescending { it.value } }
    val tiles = remember(sorted, box) { squarify(sorted, { it.value.toDouble() }, box.width.toDouble(), box.height.toDouble()) }
    val labelStyle = remember(palette) { TextStyle(color = palette.colors.text, fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold) }
    val valueStyle = remember(palette) { TextStyle(color = palette.colors.text, fontSize = 12.5.sp, fontFeatureSettings = "tnum") }
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
    Box(modifier.fillMaxWidth().height(height).onSizeChanged { box = it }.semantics { contentDescription = spokenAmounts(label) }
        .pointerInput(tiles, picked) {
            detectTapGestures { o ->
                val hit = tiles.firstOrNull { o.x >= it.x && o.x < it.x + it.w && o.y >= it.y && o.y < it.y + it.h }?.item
                when {
                    hit == null -> onPick(null)
                    hit.key == picked -> onOpen(hit)
                    else -> { haptics.tick(); onPick(hit) }
                }
            }
        }
        .drawWithCache {
            val padX = 8.dp.toPx()
            val padY = 6.dp.toPx()
            val texts = tiles.map { t ->
                val labelled = t.w > 44.dp.toPx() && t.h > 22.dp.toPx()
                val roomy = t.w > 76.dp.toPx() && t.h > 40.dp.toPx()
                val width = Constraints(maxWidth = (t.w - 2 * padX).toInt().coerceAtLeast(1))
                (if (labelled) measurer.measure(Money.own(t.item.label), labelStyle, TextOverflow.Ellipsis, maxLines = 1, constraints = width) else null) to
                    (if (roomy) measurer.measure(t.item.valueText, valueStyle, TextOverflow.Ellipsis, maxLines = 1, constraints = width) else null)
            }
            val corner = CornerRadius(4.dp.toPx())
            onDrawBehind {
                tiles.forEachIndexed { i, t ->
                    // A 2dp surface gap between tiles.
                    val origin = Offset(t.x.toFloat() + 1.dp.toPx(), t.y.toFloat() + 1.dp.toPx())
                    val area = Size(max(0f, t.w.toFloat() - 2.dp.toPx()), max(0f, t.h.toFloat() - 2.dp.toPx()))
                    val faded = picked != null && t.item.key != picked
                    drawRoundRect(palette.tile(palette.color(t.item.color)), origin, area, corner, alpha = if (faded) .35f else 1f)
                    if (t.item.key == picked) drawRoundRect(palette.colors.text, origin, area, corner, style = Stroke(2.dp.toPx()))
                    val (name, value) = texts[i]
                    if (name != null || value != null) clipRect(origin.x, origin.y, origin.x + area.width, origin.y + area.height) {
                        name?.let { drawText(it, topLeft = Offset(origin.x + padX - 1, origin.y + padY - 1), alpha = if (faded) .5f else 1f) }
                        value?.let { drawText(it, topLeft = Offset(origin.x + padX - 1, origin.y + padY - 1 + (name?.size?.height ?: 0) + 2.dp.toPx()), alpha = if (faded) .5f else 1f) }
                    }
                }
            }
        })
    }
}

/**
 * Small columns, one group a month, scaled to the largest value; negatives hang below the line in
 * red. The highest and latest columns say their figure (with [MiniBarsModel.short]). With
 * [onSelect], a finger picks a month (pressing, dragging or tapping) and the others fade. [narrow],
 * beside a card's figure rather than under it, there's no room for a word to each column: only the
 * first and last months are named, and the figures are the card's to say.
 */
@Composable
internal fun MiniBars(model: MiniBarsModel, modifier: Modifier = Modifier, selected: Int = -1, narrow: Boolean = false, onSelect: ((Int) -> Unit)? = null) {
    // As ColumnChart's: a card's columns of amounts are concealed while they're hidden, labelled or
    // not (Income's two series have no short labels, and their heights would still compare them).
    Column(modifier.fillMaxWidth()) {
        if (AmountPrivacy.hidden) ConcealedChart(miniBarsHeight(model, narrow), narrow = narrow) else MiniBarsView(model, selected, narrow, onSelect)
        // Two or more series say which colour is which. It has no figures, so it stays while they're hidden and the card keeps its height.
        if (model.series.size > 1) ChartLegend(remember(model) { model.series.map { LegendItem(it.label, it.color) } }, if (narrow) Modifier.offset(y = (-4).dp) else Modifier)
    }
}

/** Whether the highest and latest columns say their figure over them. */
private fun miniBarsLabelled(model: MiniBarsModel, narrow: Boolean) = !narrow && model.series.size == 1 && model.short.isNotEmpty()

/** The columns and the months under them, which is also the room kept while they're concealed. */
private fun miniBarsHeight(model: MiniBarsModel, narrow: Boolean): Dp = if (narrow) 66.dp else if (miniBarsLabelled(model, narrow)) 104.dp else 90.dp

@Composable
private fun MiniBarsView(model: MiniBarsModel, selected: Int, narrow: Boolean, onSelect: ((Int) -> Unit)?) {
    val palette = reportPalette()
    val measurer = rememberTextMeasurer()
    val haptics = LocalHapticFeedback.current
    val both = stringResource(R.string.chart_and)
    val description = stringResource(R.string.chart_by_month, model.series.map { it.label }.reduceOrNull { a, b -> both.format(a, b) }.orEmpty())
    val n = model.labels.size
    val labelled = miniBarsLabelled(model, narrow)
    val current by rememberUpdatedState(selected)
    // Months run left to right in either language, so each label stays under its columns.
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
    Column(Modifier.fillMaxWidth().height(miniBarsHeight(model, narrow)).padding(top = if (narrow) 0.dp else 6.dp)) {
        Box(Modifier.fillMaxWidth().weight(1f).semantics { contentDescription = spokenAmounts(description) }
            .then(if (onSelect == null) Modifier else Modifier
                .pointerInput(n) {
                    fun at(x: Float) = floor(x / (size.width / max(1, n).toFloat())).toInt().coerceIn(0, max(0, n - 1))
                    detectTapGestures { o -> val i = at(o.x); onSelect(if (i == current) -1 else i.also { haptics.tick() }) }
                }
                .pointerInput(n) {
                    fun at(x: Float) = floor(x / (size.width / max(1, n).toFloat())).toInt().coerceIn(0, max(0, n - 1))
                    var last = -1
                    detectHorizontalDragGestures(onDragStart = { last = current; val i = at(it.x); if (i != last) { last = i; haptics.tick(); onSelect(i) } }) { change, _ ->
                        change.consume()
                        val i = at(change.position.x)
                        if (i != last) { last = i; haptics.tick(); onSelect(i) }
                    }
                })
            .drawWithCache {
                val count = max(1, n)
                val colGap = (if (narrow) 5.dp else 6.dp).toPx()
                val colWidth = (size.width - colGap * (count - 1)) / count
                val headroom = if (labelled) 16.dp.toPx() else 0f
                val range = (model.top - model.bottom).takeIf { it != 0L } ?: 1L
                val plot = size.height - headroom
                val upHeight = plot * model.top / range
                val downHeight = plot * -model.bottom / range
                val base = headroom + upHeight
                val ns = max(1, model.series.size)
                val barGap = (if (narrow) 2.dp else 3.dp).toPx()
                val barWidth = min(22.dp.toPx(), (colWidth - barGap * (ns - 1)) / ns)
                val radius = (if (narrow) 3.dp else 4.dp).toPx()
                val bars = ArrayList<Bar>()
                val tops = FloatArray(n) { base }
                for (i in 0 until n) {
                    val colLeft = i * (colWidth + colGap)
                    val groupWidth = barWidth * ns + barGap * (ns - 1)
                    model.series.forEachIndexed { k, s ->
                        val v = s.values.getOrElse(i) { 0L }
                        val left = colLeft + (colWidth - groupWidth) / 2 + k * (barWidth + barGap)
                        if (v > 0 && model.top > 0) {
                            val h = upHeight * v / model.top
                            barPath(left, base - h, barWidth, h, true, true, radius)?.let { bars.add(Bar(it, palette.color(s.color), i)) }
                            tops[i] = min(tops[i], base - h)
                        } else if (v < 0 && model.bottom < 0) {
                            val h = downHeight * v / model.bottom
                            barPath(left, base, barWidth, h, false, true, radius)?.let { bars.add(Bar(it, palette.colors.negative, i)) }
                        }
                    }
                }
                // The highest column's figure and the latest one's, over them.
                val marks = if (!labelled || n == 0) emptyList() else {
                    val values = model.series[0].values
                    val high = values.indices.maxByOrNull { values[it] } ?: -1
                    val latest = n - 1
                    listOf(high, latest).distinct().filter { it in 0 until n && model.short[0].getOrNull(it).orEmpty().isNotEmpty() && values[it] > 0 }
                        .map { i -> Triple(i, measurer.measure(model.short[0][i], palette.value), tops[i]) }
                }
                val picked = selected.takeIf { it in 0 until n } ?: -1
                val dash = soFarDash()
                onDrawBehind {
                    bars.forEach { b ->
                        val alpha = when {
                            picked >= 0 && b.index != picked -> Faded
                            b.index == model.partial -> SoFar
                            else -> 1f
                        }
                        drawPath(b.path, b.color, alpha)
                        if (b.index == model.partial) drawPath(b.path, b.color, alpha = if (picked >= 0 && b.index != picked) Faded else 1f, style = Stroke(1.2.dp.toPx(), pathEffect = dash))
                    }
                    for (i in 0 until n) {
                        val colLeft = i * (colWidth + colGap)
                        drawLine(palette.colors.borderStrong, Offset(colLeft, base), Offset(colLeft + colWidth, base), 1f)
                    }
                    if (picked < 0) marks.forEach { (i, layout, top) ->
                        val cx = i * (colWidth + colGap) + colWidth / 2
                        drawText(layout, topLeft = Offset((cx - layout.size.width / 2f).coerceIn(0f, max(0f, size.width - layout.size.width)), top - layout.size.height - 2.dp.toPx()))
                    }
                }
            })
        if (narrow) Row(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            listOf(0, n - 1).distinct().filter { it >= 0 }.forEach { i ->
                Text(model.labels[i], color = if (i == selected) ur.text else ur.muted, fontSize = 11.5.sp, lineHeight = 14.sp, fontWeight = if (i == selected) FontWeight.Bold else FontWeight.Normal, maxLines = 1)
            }
        } else Row(Modifier.fillMaxWidth().padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            model.labels.forEachIndexed { i, label ->
                Text(label, Modifier.weight(1f), color = if (i == selected) ur.text else ur.text2, fontSize = 12.5.sp,
                    fontWeight = if (i == selected) FontWeight.Bold else FontWeight.Normal, textAlign = TextAlign.Center, maxLines = 1)
            }
        }
    }
    }
}

/** The month's spending as one bar, split by category in the list's colours. */
@Composable
internal fun SegmentBar(rows: List<SpendRow>, modifier: Modifier = Modifier, height: Dp = 28.dp) {
    val palette = reportPalette()
    Row(modifier.fillMaxWidth().padding(vertical = 6.dp).height(height).clip(RoundedCornerShape(8.dp)), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        rows.forEach { row -> Box(Modifier.weight(max(1f, row.weight.toFloat())).fillMaxHeight().background(palette.color(row.color))) }
    }
}

/**
 * A report's headline figure. A [lead] figure, the report's first across the page, is larger, as
 * Accounts' net worth is. A figure too long for its tile steps down in size rather than being cut short.
 */
@Composable
internal fun TileCard(tile: Tile, modifier: Modifier = Modifier, lead: Boolean = false) {
    val shape = RoundedCornerShape(16.dp)
    Column(modifier.clip(shape).background(ur.surface).then(if (ur.dark) Modifier.border(1.dp, ur.border, shape) else Modifier)
        .padding(horizontal = if (lead) 16.dp else 14.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(tile.label, color = ur.muted, fontSize = if (lead) 14.sp else 12.sp, lineHeight = if (lead) 18.sp else 16.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
        // A new figure fades in over the last one.
        Crossfade(tile.value to tile.tone, animationSpec = tween(220), label = "tile") { (value, tone) ->
            val size = if (lead) 26.sp else 18.sp
            BasicText(value, Modifier.spokenAmounts(value), style = TextStyle(color = when (tone) { Tone.Negative -> ur.negative; Tone.Positive -> ur.positive; Tone.None -> ur.text },
                fontSize = size, fontWeight = if (lead) FontWeight.ExtraBold else FontWeight.SemiBold, fontFeatureSettings = "tnum"), maxLines = 1,
                autoSize = TextAutoSize.StepBased(minFontSize = 12.sp, maxFontSize = size, stepSize = 1.sp))
        }
        tile.note?.let { note -> Crossfade(note, animationSpec = tween(220), label = "note") { Text(it, Modifier.spokenAmounts(it), color = ur.muted, fontSize = if (lead) 13.sp else 12.sp, lineHeight = 16.sp) } }
    }
}

/** Two tiles side by side, as tall as the taller; an odd one out takes the row. */
@Composable
internal fun TilePair(tiles: List<Tile>, modifier: Modifier = Modifier) {
    Row(modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        tiles.forEach { TileCard(it, Modifier.weight(1f).fillMaxHeight()) }
    }
}

/** A colour mixed toward white ([t] above 0) or black (below), solid either way: a category's tint of its group's colour. */
internal fun Color.tinted(t: Float): Color {
    if (t == 0f) return this
    val to = if (t > 0f) 1f else 0f
    val k = abs(t)
    return Color(red + (to - red) * k, green + (to - green) * k, blue + (to - blue) * k, alpha)
}
