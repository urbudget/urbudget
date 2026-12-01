package app.urbudget.nativeapp.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateRectAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowForward
import androidx.compose.material.icons.outlined.AccountBalanceWallet
import androidx.compose.material.icons.outlined.Autorenew
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.EventRepeat
import androidx.compose.material.icons.outlined.GridView
import androidx.compose.material.icons.outlined.Lightbulb
import androidx.compose.material.icons.outlined.SwapHoriz
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.graphics.ClipOp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.Area
import app.urbudget.nativeapp.GuideTip
import app.urbudget.nativeapp.LessonCard
import app.urbudget.nativeapp.LessonRow
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.NativeBridge
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.TipAction
import app.urbudget.nativeapp.TourStop
import app.urbudget.nativeapp.TourStops
import app.urbudget.nativeapp.fillTip
import app.urbudget.nativeapp.parseLesson
import app.urbudget.nativeapp.placeBubble
import app.urbudget.nativeapp.tourStops
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.time.YearMonth

/*
 * Learning the method (docs/plans/learn-the-method.md), as Android draws it: How budgeting works as a
 * page of its own, the tour of Budget as an overlay on it, and the tip card at the top of its list.
 * Nothing here opens by itself, and each closes in one tap. Guide.kt has the logic.
 */

/** The method in five cards, as the engine writes them in the language in use (guide::lesson). Needs no budget. */
internal fun guideLesson(): List<LessonCard> = runCatching {
    val request = JSONObject().put("version", 1).put("method", "guideLesson").put("params", JSONObject())
    parseLesson(JSONObject(NativeBridge.invoke(request.toString())).optJSONObject("value"))
}.getOrDefault(emptyList())

/** What the lesson's last card leads to, from where it was opened: the first screen, a budget's tip, or Help. */
internal enum class LessonEnd { Create, Tour, Done }

/**
 * How budgeting works: the five cards one at a time, swiped or stepped through with Next and Back,
 * closed at any point. Each draws its example in [currency], written as the open budget writes
 * amounts; on the first screen, with no budget yet, as the one it makes will ([Money.starting]).
 * The last card's button is [end]'s, and [finish] does what it says once the page has closed.
 */
@Composable
internal fun LessonScreen(end: LessonEnd, currency: String, close: () -> Unit, finish: () -> Unit) {
    val format = remember(end, currency) { if (end == LessonEnd.Create) Money.starting(currency) else null }
    val amount: (Long) -> String = { if (format != null) Money.format(it, currency, format) else money(it, currency) }
    // The engine is told the app's language with the configuration, so a change asks again.
    val language = LocalConfiguration.current.locales[0].toLanguageTag()
    val cards = rememberPrepared(language) { guideLesson() }
    ScreenWindow(close) {
        val shown = cards ?: return@ScreenWindow
        // An engine that couldn't say leaves nothing to show.
        if (shown.isEmpty()) { LaunchedEffect(Unit) { close() }; return@ScreenWindow }
        val pager = rememberPagerState { shown.size }
        val scope = rememberCoroutineScope()
        val page = pager.currentPage
        val last = page == shown.lastIndex
        Column(Modifier.fillMaxSize().testTag("guide-lesson")) {
            Row(Modifier.fillMaxWidth().padding(start = Gutter + 4.dp, end = 12.dp, top = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(stringResource(R.string.guide_lesson), style = MaterialTheme.typography.titleMedium, color = ur.text)
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        StepDots(page, shown.size)
                        Text(stringResource(R.string.guide_step_of, "${page + 1}", "${shown.size}"), Modifier.padding(start = 10.dp).semantics { liveRegion = LiveRegionMode.Polite },
                            style = MaterialTheme.typography.bodySmall, color = ur.muted)
                    }
                }
                RoundIconButton(Icons.Outlined.Close, stringResource(R.string.common_close), close)
            }
            HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth(), key = { shown[it].id }) { index -> LessonPage(shown[index], amount) }
            Row(Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 12.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (page > 0) SecondaryButton(stringResource(R.string.common_back), { scope.launch { pager.animateScrollToPage(page - 1) } }, Modifier.weight(1f).testTag("guide-lesson-back"))
                else Spacer(Modifier.weight(1f))
                PrimaryButton(if (!last) stringResource(R.string.common_next) else when (end) {
                    LessonEnd.Create -> stringResource(R.string.welcome_create)
                    LessonEnd.Tour -> stringResource(R.string.guide_show_around)
                    LessonEnd.Done -> stringResource(R.string.common_done)
                }, { if (last) finish() else scope.launch { pager.animateScrollToPage(page + 1) } }, Modifier.weight(1f).testTag("guide-lesson-next"))
            }
        }
    }
}

/** Where the lesson is, as dots: the card shown is a longer one in the accent. */
@Composable
private fun StepDots(current: Int, count: Int) {
    Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
        repeat(count) { index ->
            val width by animateDpAsState(if (index == current) 18.dp else 6.dp, tween(220), label = "step dot")
            Box(Modifier.size(width, 6.dp).clip(CircleShape).background(if (index == current) ur.accent else ur.borderStrong))
        }
    }
}

/** Each card's mark, by its id in guide.rs. */
private fun lessonIcon(id: String): ImageVector = when (id) {
    "have" -> Icons.Outlined.AccountBalanceWallet
    "jobs" -> Icons.Outlined.GridView
    "bend" -> Icons.Outlined.SwapHoriz
    "ahead" -> Icons.Outlined.EventRepeat
    else -> Icons.Outlined.Autorenew
}

/** A card: its mark, title and words, then its example as a card of rows with the total under a line. */
@Composable
private fun LessonPage(card: LessonCard, amount: (Long) -> String) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = Gutter + 4.dp).padding(top = 24.dp, bottom = 16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Box(Modifier.size(56.dp).clip(CircleShape).background(ur.accentSoft), contentAlignment = Alignment.Center) {
            Icon(lessonIcon(card.id), null, Modifier.size(28.dp), tint = ur.accent)
        }
        Text(card.title, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, color = ur.text)
        Text(card.text, style = MaterialTheme.typography.bodyLarge, color = ur.text2)
        if (card.rows.isNotEmpty() || card.total != null) ListCard(Modifier.padding(top = 6.dp).testTag("guide-example")) {
            Column(Modifier.padding(vertical = 6.dp)) {
                card.rows.forEach { ExampleLine(it, amount, total = false) }
                card.total?.let { total ->
                    Hairline(Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
                    ExampleLine(total, amount, total = true)
                }
            }
        }
    }
}

/** A line of a card's example: its label, then "before → amount" where it changed, the amount in its tone as Budget's pills are. */
@Composable
private fun ExampleLine(row: LessonRow, amount: (Long) -> String, total: Boolean) {
    Row(Modifier.fillMaxWidth().heightIn(min = 46.dp).padding(horizontal = 16.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(row.label, Modifier.weight(1f).padding(end = 10.dp), style = MaterialTheme.typography.bodyLarge, color = ur.text,
            fontWeight = if (total) FontWeight.Bold else FontWeight.Medium)
        row.before?.let { before ->
            Text(amount(before), color = if (before < 0) ur.negative else ur.muted, fontSize = 15.sp, style = Tabular, maxLines = 1)
            // The arrow turns with the language, pointing the way the line reads.
            Icon(Icons.AutoMirrored.Outlined.ArrowForward, null, Modifier.padding(horizontal = 6.dp).size(16.dp), tint = ur.muted)
        }
        ExampleAmount(amount(row.amount), row.tone, total)
    }
}

@Composable
private fun ExampleAmount(text: String, tone: String?, bold: Boolean) {
    val onSolid = if (ur.dark) ur.bg else Color.White
    val (fill, ink) = when (tone) {
        "positive" -> ur.positive to onSolid
        "negative" -> ur.negative to onSolid
        // Money waiting for a job: the app's attention colour.
        "attention" -> ur.attention to ur.onAttention
        else -> null to ur.text
    }
    if (fill == null) Text(text, color = ink, fontSize = 15.sp, fontWeight = if (bold) FontWeight.Bold else FontWeight.SemiBold, style = Tabular, maxLines = 1)
    else Box(Modifier.heightIn(min = 30.dp).clip(RoundedCornerShape(15.dp)).background(fill).padding(horizontal = 11.dp), contentAlignment = Alignment.Center) {
        Text(text, color = ink, fontSize = 15.sp, fontWeight = FontWeight.Bold, style = Tabular, maxLines = 1)
    }
}

/**
 * The first screen's quiet way to the lesson, under Create my budget: "New to budgeting? See how it
 * works · 1 min".
 */
@Composable
internal fun FirstLessonLink(onClick: () -> Unit, modifier: Modifier = Modifier) {
    val link = stringResource(R.string.guide_first_link)
    val minute = stringResource(R.string.guide_one_minute)
    val accent = ur.accent
    val muted = ur.muted
    TextButton(onClick, modifier.testTag("guide-first-link"), contentPadding = PaddingValues(horizontal = 4.dp, vertical = 8.dp)) {
        Text(buildAnnotatedString {
            withStyle(SpanStyle(color = accent, fontWeight = FontWeight.SemiBold)) { append(link) }
            withStyle(SpanStyle(color = muted)) { append(" · "); append(minute) }
        }, style = MaterialTheme.typography.bodyMedium)
    }
}

/**
 * A tip on Budget: its title and sentence (the amount and the month filled in in the app's own
 * formats), its button, a quieter second way on where it has one, and a close.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun TipCard(tip: GuideTip, currency: String, month: String, modifier: Modifier = Modifier, act: (TipAction) -> Unit, hide: () -> Unit) {
    val language = languageKey()
    val monthName = remember(month, language) { runCatching { YearMonth.parse(month).format(Money.pattern("MMMM")) }.getOrNull() }
    val text = fillTip(tip.text, tip.amount?.let { money(it, currency) }, monthName)
    ListCard(modifier.testTag("guide-tip")) {
        Column(Modifier.padding(start = 14.dp, end = 4.dp, top = 4.dp, bottom = 10.dp)) {
            Row(verticalAlignment = Alignment.Top) {
                Box(Modifier.padding(top = 10.dp).size(32.dp).clip(CircleShape).background(ur.accentSoft), contentAlignment = Alignment.Center) {
                    Icon(Icons.Outlined.Lightbulb, null, Modifier.size(18.dp), tint = ur.accent)
                }
                Column(Modifier.weight(1f).padding(start = 12.dp, top = 10.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Text(tip.title, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, color = ur.text)
                    Text(text, style = MaterialTheme.typography.bodyMedium, color = ur.text2)
                }
                IconButton(hide, Modifier.size(44.dp).testTag("guide-tip-hide")) {
                    Icon(Icons.Outlined.Close, stringResource(R.string.guide_hide_tip), Modifier.size(18.dp), tint = ur.muted)
                }
            }
            FlowRow(Modifier.padding(start = 44.dp, end = 10.dp, top = 10.dp), horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                PrimaryButton(tip.action.label, { act(tip.action) }, Modifier.testTag("guide-tip-action"))
                tip.other?.let { other ->
                    TextButton({ act(other) }, Modifier.testTag("guide-tip-other")) { Text(other.label, color = ur.accent, fontWeight = FontWeight.SemiBold) }
                }
            }
        }
    }
}

/**
 * The tour of the Budget page. Help, the welcome tip and the lesson ask for it ([request]); Budget
 * takes the request once its page is at its top and laid out, and [begin]s with the stops on screen
 * then. What the stops point at say where they are with [tourTarget], kept as the layout's own
 * coordinates so where each is is read only when the tour needs it.
 */
@Stable
internal class Tour {
    /** How many times the tour has been asked for; Budget has taken [handled] of them. */
    var requested by mutableIntStateOf(0)
        private set
    var handled = 0
    var stops by mutableStateOf<List<TourStop>>(emptyList())
        private set
    var step by mutableIntStateOf(0)
        private set
    val active: Boolean get() = stops.isNotEmpty()
    private val places = HashMap<String, Pair<Any, LayoutCoordinates>>()

    fun request() { requested++ }

    fun place(id: String, owner: Any, coordinates: LayoutCoordinates) { places[id] = owner to coordinates }
    fun forget(id: String, owner: Any) { if (places[id]?.first === owner) places.remove(id) }

    /** Where [id] is now, in the window's pixels, or null if it isn't laid out. */
    fun area(id: String): Area? {
        val coordinates = places[id]?.second?.takeIf { it.isAttached } ?: return null
        val at = coordinates.positionInRoot()
        return Area(at.x, at.y, at.x + coordinates.size.width, at.y + coordinates.size.height)
    }

    /**
     * Starts on the stops on screen now: [rows] are the categories in the page's order, and the list's
     * stops have to be clear of [listTop] pixels at its top (the bar over it) and [listBottom] at its foot.
     */
    fun begin(rows: List<String>, listTop: Float, listBottom: Float) {
        val root = places.values.firstOrNull { it.second.isAttached }?.second?.findRootCoordinates() ?: return close()
        val window = Area(0f, 0f, root.size.width.toFloat(), root.size.height.toFloat())
        val targets = places.keys.mapNotNull { id -> area(id)?.let { id to it } }.toMap()
        val list = targets[TourStops.LIST]?.let { it.copy(top = it.top + listTop, bottom = it.bottom - listBottom) }
        stops = tourStops(targets, rows, list, window)
        step = 0
    }

    /**
     * Waits for what the tour points at to stop moving (a card leaving the top of the list, the list
     * coming to its top), a few frames still in a row, for a second at most.
     */
    suspend fun settle() {
        var last: Map<String, Area>? = null
        var still = 0
        repeat(60) {
            withFrameNanos { }
            val now = places.keys.mapNotNull { id -> area(id)?.let { id to it } }.toMap()
            if (now == last) { if (++still >= 4) return } else still = 0
            last = now
        }
    }

    fun next() { if (step < stops.lastIndex) step++ else close() }
    fun close() { stops = emptyList(); step = 0 }
}

internal val LocalTour = staticCompositionLocalOf<Tour?> { null }

/** Marks what a stop of the tour points at, as [id] (TourStops). Outside the app (tests, previews) it does nothing. */
@Composable
internal fun Modifier.tourTarget(id: String): Modifier {
    val tour = LocalTour.current ?: return this
    val owner = remember { Any() }
    DisposableEffect(tour, id) { onDispose { tour.forget(id, owner) } }
    return onGloballyPositioned { tour.place(id, owner, it) }
}

/** What each stop says, by its name in TourStops. */
private fun stopText(name: String): Int = when (name) {
    TourStops.UNASSIGNED -> R.string.guide_tour_unassigned
    TourStops.ASSIGNED -> R.string.guide_tour_assigned
    TourStops.AVAILABLE -> R.string.guide_tour_available
    TourStops.ADD -> R.string.guide_tour_add
    else -> R.string.guide_tour_month
}

/**
 * The tour over the app: everything dimmed but the stop's target, ringed, with a bubble beside it
 * that says what it is, where the tour is, Next (Done on the last stop) and a close. It takes every
 * touch while it shows; Back closes it. A target that's gone is passed over.
 */
@Composable
internal fun TourOverlay(tour: Tour) {
    val stop = tour.stops.getOrNull(tour.step) ?: return
    BackHandler { tour.close() }
    val density = LocalDensity.current
    var origin by remember { mutableStateOf(Offset.Zero) }
    // Read every frame while it shows, so a target still settling (a card leaving above it) is followed.
    var target by remember(stop) { mutableStateOf(tour.area(stop.target)) }
    LaunchedEffect(stop) {
        var missing = 0
        while (true) {
            val now = tour.area(stop.target)
            if (now != null) { target = now; missing = 0 } else if (++missing > 20) { tour.next(); break }
            withFrameNanos { }
        }
    }
    val at = target ?: return
    val ring = with(density) { 6.dp.toPx() }
    val hole = Rect(at.left - origin.x - ring, at.top - origin.y - ring, at.right - origin.x + ring, at.bottom - origin.y + ring)
    val shown by animateRectAsState(hole, tween(280), label = "tour target")
    val dim = if (ur.dark) Color.Black.copy(alpha = .66f) else Color.Black.copy(alpha = .52f)
    val radius = with(density) { 16.dp.toPx() }
    val edge = with(density) { 2.dp.toPx() }
    val safe = WindowInsets.safeDrawing
    val layoutDirection = LocalLayoutDirection.current
    Box(Modifier.fillMaxSize().onGloballyPositioned { origin = it.positionInRoot() }.testTag("guide-tour")) {
        Canvas(Modifier.fillMaxSize().pointerInput(Unit) {
            // Nothing under the overlay takes a touch while it shows.
            awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } }
        }) {
            val path = Path().apply { addRoundRect(RoundRect(shown, CornerRadius(radius))) }
            clipPath(path, ClipOp.Difference) { drawRect(dim) }
            drawRoundRect(Color.White.copy(alpha = .9f), shown.topLeft, shown.size, CornerRadius(radius), style = Stroke(edge))
        }
        val fill = ur.surface
        Layout(content = {
            StopBubble(stop, tour.step, tour.stops.size, next = { tour.next() }, close = { tour.close() })
            Box(Modifier.rotate(45f).background(fill))
        }, modifier = Modifier.fillMaxSize()) { measurables, constraints ->
            val margin = 16.dp.toPx()
            val width = minOf(constraints.maxWidth - margin * 2, 380.dp.toPx()).coerceAtLeast(0f).toInt()
            val bubble = measurables[0].measure(Constraints(minWidth = width, maxWidth = width, maxHeight = constraints.maxHeight))
            val caretSize = 14.dp.roundToPx()
            val caret = measurables[1].measure(Constraints.fixed(caretSize, caretSize))
            val window = Area(safe.getLeft(this, layoutDirection).toFloat(), safe.getTop(this).toFloat(),
                (constraints.maxWidth - safe.getRight(this, layoutDirection)).toFloat(), (constraints.maxHeight - safe.getBottom(this)).toFloat())
            val area = Area(shown.left, shown.top, shown.right, shown.bottom)
            val place = placeBubble(area, bubble.width.toFloat(), bubble.height.toFloat(), window, margin, 14.dp.toPx())
            layout(constraints.maxWidth, constraints.maxHeight) {
                // The caret points at the target from the bubble's edge, kept off its rounded corners.
                val corner = 24.dp.toPx()
                val caretX = area.centerX.coerceIn(place.x + corner, place.x + bubble.width - corner) - caretSize / 2f
                val caretY = if (place.below) place.y - caretSize / 2f else place.y + bubble.height - caretSize / 2f
                // Placed where computed, never mirrored: the target's place on the screen is the same either way.
                caret.place(caretX.toInt(), caretY.toInt())
                bubble.place(place.x.toInt(), place.y.toInt())
            }
        }
    }
}

/** A stop's bubble: where the tour is and its close, what the target is, and Next or Done. */
@Composable
private fun StopBubble(stop: TourStop, step: Int, count: Int, next: () -> Unit, close: () -> Unit) {
    val shape = RoundedCornerShape(20.dp)
    Column(Modifier.floating(shape, ur.dark, ur.border).clip(shape).background(ur.surface).then(if (ur.dark) Modifier.border(1.dp, ur.border, shape) else Modifier)
        .padding(start = 18.dp, end = 8.dp, top = 6.dp, bottom = 14.dp).testTag("guide-tour-bubble")) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.guide_step_of, "${step + 1}", "$count"), Modifier.weight(1f), style = MaterialTheme.typography.bodySmall,
                color = ur.muted, fontWeight = FontWeight.Medium)
            IconButton(close, Modifier.size(40.dp).testTag("guide-tour-close")) {
                Icon(Icons.Outlined.Close, stringResource(R.string.common_close), Modifier.size(18.dp), tint = ur.muted)
            }
        }
        Text(stringResource(stopText(stop.name)), Modifier.padding(end = 10.dp).semantics { liveRegion = LiveRegionMode.Polite },
            style = MaterialTheme.typography.bodyLarge, color = ur.text)
        PrimaryButton(stringResource(if (step == count - 1) R.string.common_done else R.string.common_next), next,
            Modifier.align(Alignment.End).padding(top = 12.dp, end = 10.dp).testTag("guide-tour-next"))
    }
}
