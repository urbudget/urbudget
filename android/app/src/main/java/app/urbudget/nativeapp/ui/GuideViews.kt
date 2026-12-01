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
import androidx.compose.runtime.saveable.rememberSaveable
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
import app.urbudget.nativeapp.LearnLesson
import app.urbudget.nativeapp.LessonCard
import app.urbudget.nativeapp.LessonRow
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.NativeBridge
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.TipAction
import app.urbudget.nativeapp.PageHelp
import app.urbudget.nativeapp.TourStop
import app.urbudget.nativeapp.TourStops
import app.urbudget.nativeapp.Phrase
import app.urbudget.nativeapp.pageStops
import app.urbudget.nativeapp.parseLesson
import app.urbudget.nativeapp.placeBubble
import app.urbudget.nativeapp.tourStops
import kotlinx.coroutines.launch
import org.json.JSONObject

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
 * The minute lesson as Learn has it (its five cards and its question), or part one's five cards alone
 * when Learn can't say; null when neither can.
 */
private fun minuteLesson(): LearnLesson? = guideLearn()?.lesson("minute")
    ?: guideLesson().takeIf { it.isNotEmpty() }?.let { LearnLesson("minute", "", "", it, null, null, null) }

/**
 * How budgeting works, from the first screen or a budget's welcome tip: the minute lesson in the player,
 * its question last. Each card draws its example in [currency], written as the open budget writes
 * amounts; on the first screen, with no budget yet, as the one it makes will ([Money.starting]). The
 * last step's button is [end]'s, and [finish] does what it says once the page has closed.
 */
@Composable
internal fun LessonScreen(end: LessonEnd, currency: String, close: () -> Unit, finish: () -> Unit) {
    val format = remember(end, currency) { if (end == LessonEnd.Create) Money.starting(currency) else null }
    val amount: (Long) -> String = { if (format != null) Money.format(it, currency, format) else money(it, currency) }
    val prefs = LocalPreferences.current
    // The engine is told the app's language with the configuration, so a change asks again.
    val language = LocalConfiguration.current.locales[0].toLanguageTag()
    val loaded = rememberPrepared(language) { listOfNotNull(minuteLesson()) }
    ScreenWindow(close) {
        // An engine that couldn't say leaves nothing to show.
        val lesson = (loaded ?: return@ScreenWindow).firstOrNull()
        if (lesson == null) { LaunchedEffect(Unit) { close() }; return@ScreenWindow }
        LessonPlayer(lesson, stringResource(R.string.guide_lesson), amount, when (end) {
            LessonEnd.Create -> stringResource(R.string.welcome_create)
            LessonEnd.Tour -> stringResource(R.string.guide_show_around)
            LessonEnd.Done -> stringResource(R.string.common_done)
        }, close, finish, reached = { prefs.markLessonDone(lesson.id) })
    }
}

/**
 * A lesson, one step at a time: its cards, then its question, swiped or stepped through with Next and
 * Back, closed at any point. The last step's button says [endLabel] and does [finish]; [extra] (Try it,
 * Show me around) stands beside it there in Back's place. [reached] is told once the last step shows,
 * which is when the lesson counts as done.
 */
@Composable
internal fun LessonPlayer(lesson: LearnLesson, title: String, amount: (Long) -> String, endLabel: String, close: () -> Unit, finish: () -> Unit,
                          extra: Pair<String, () -> Unit>? = null, reached: () -> Unit = {}) {
    val steps = lesson.steps
    if (steps == 0) { LaunchedEffect(Unit) { close() }; return }
    val pager = rememberPagerState { steps }
    val scope = rememberCoroutineScope()
    val page = pager.currentPage
    val last = page == steps - 1
    // The answer chosen stays while the cards are swiped back and forth.
    var chosen by rememberSaveable(lesson.id) { mutableStateOf<Int?>(null) }
    LaunchedEffect(last) { if (last) reached() }
    Column(Modifier.fillMaxSize().testTag("guide-lesson")) {
        Row(Modifier.fillMaxWidth().padding(start = Gutter + 4.dp, end = 12.dp, top = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(title, style = MaterialTheme.typography.titleMedium, color = ur.text, maxLines = 2)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    StepDots(page, steps)
                    Text(stringResource(R.string.guide_step_of, "${page + 1}", "$steps"), Modifier.padding(start = 10.dp).semantics { liveRegion = LiveRegionMode.Polite },
                        style = MaterialTheme.typography.bodySmall, color = ur.muted)
                }
            }
            RoundIconButton(Icons.Outlined.Close, stringResource(R.string.common_close), close)
        }
        HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth(), key = { it }) { index ->
            val card = lesson.cards.getOrNull(index)
            if (card != null) LessonPage(card, amount)
            else lesson.question?.let { QuestionPage(it, chosen) { picked -> chosen = picked } }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 12.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            when {
                last && extra != null -> SecondaryButton(extra.first, extra.second, Modifier.weight(1f).testTag("guide-lesson-extra"))
                page > 0 -> SecondaryButton(stringResource(R.string.common_back), { scope.launch { pager.animateScrollToPage(page - 1) } }, Modifier.weight(1f).testTag("guide-lesson-back"))
                else -> Spacer(Modifier.weight(1f))
            }
            PrimaryButton(if (!last) stringResource(R.string.common_next) else endLabel,
                { if (last) finish() else scope.launch { pager.animateScrollToPage(page + 1) } }, Modifier.weight(1f).testTag("guide-lesson-next"))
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

/** Each card's mark, by its id in guide.rs and guide/content.rs; a card with none of its own has the bulb. */
private fun lessonIcon(id: String): ImageVector = when (id) {
    "have" -> Icons.Outlined.AccountBalanceWallet
    "jobs", "zero", "assigned" -> Icons.Outlined.GridView
    "bend", "cover", "moves", "both", "transfer" -> Icons.Outlined.SwapHoriz
    "ahead", "next", "true", "spread", "target", "needed" -> Icons.Outlined.EventRepeat
    "again" -> Icons.Outlined.Autorenew
    else -> Icons.Outlined.Lightbulb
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
 * A tip on Budget: its title and sentence (its amounts and months filled in in the app's own formats,
 * the amounts in bold; a `{month}` with no month of its own is the one shown), its button, a quieter
 * second way on where it has one, and a close.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun TipCard(tip: GuideTip, currency: String, month: String, modifier: Modifier = Modifier, act: (TipAction) -> Unit, hide: () -> Unit) {
    val text = phraseText(remember(tip) { Phrase(tip.text, tip.amounts, tip.months) }, currency, month)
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
 * The tour of a page. Budget's (part one's) is asked for by Help, the welcome tip and the lesson
 * ([request]); Budget takes the request once its page is at its top and laid out, and [begin]s with the
 * stops on screen then. Another page's tour comes from that page's help, with the engine's stops
 * ([request] with them), and [beginPage] starts on those on screen. What the stops point at say where
 * they are with [tourTarget], kept as the layout's own coordinates so where each is is read only when
 * the tour needs it.
 */
@Stable
internal class Tour {
    /** How many times a tour has been asked for; the page it's for has taken [handled] of them. */
    var requested by mutableIntStateOf(0)
        private set
    var handled = 0
    /** The page the tour asked for (or showing) is of: PageHelp's names. */
    var page by mutableStateOf(PageHelp.BUDGET)
        private set
    /** Another page's stops, as the engine words them, for the request that's waiting. */
    var asked: List<TourStop> = emptyList()
        private set
    var stops by mutableStateOf<List<TourStop>>(emptyList())
        private set
    var step by mutableIntStateOf(0)
        private set
    val active: Boolean get() = stops.isNotEmpty()
    private val places = HashMap<String, Pair<Any, LayoutCoordinates>>()

    fun request(page: String = PageHelp.BUDGET, stops: List<TourStop> = emptyList()) { this.page = page; asked = stops; requested++ }

    fun place(id: String, owner: Any, coordinates: LayoutCoordinates) { places[id] = owner to coordinates }
    fun forget(id: String, owner: Any) { if (places[id]?.first === owner) places.remove(id) }

    /** Where [id] is now, in the window's pixels, or null if it isn't laid out. */
    fun area(id: String): Area? {
        val coordinates = places[id]?.second?.takeIf { it.isAttached } ?: return null
        val at = coordinates.positionInRoot()
        return Area(at.x, at.y, at.x + coordinates.size.width, at.y + coordinates.size.height)
    }

    private fun targets() = places.keys.mapNotNull { id -> area(id)?.let { id to it } }.toMap()
    private fun window() = places.values.firstOrNull { it.second.isAttached }?.second?.findRootCoordinates()?.let { Area(0f, 0f, it.size.width.toFloat(), it.size.height.toFloat()) }

    /**
     * Starts on the stops on screen now: [rows] are the categories in the page's order, and the list's
     * stops have to be clear of [listTop] pixels at its top (the bar over it) and [listBottom] at its foot.
     */
    fun begin(rows: List<String>, listTop: Float, listBottom: Float) {
        val window = window() ?: return close()
        val targets = targets()
        val list = targets[TourStops.LIST]?.let { it.copy(top = it.top + listTop, bottom = it.bottom - listBottom) }
        stops = tourStops(targets, rows, list, window)
        step = 0
    }

    /** The stops of [wanted] on screen now, below [top] pixels (the page's bar). */
    fun onScreen(wanted: List<TourStop>, top: Float): List<TourStop> {
        val window = window() ?: return emptyList()
        return pageStops(wanted, targets(), window, top)
    }

    /** Starts another page's tour on the stops it was asked with that are on screen, below [top] pixels. */
    fun beginPage(top: Float) {
        stops = onScreen(asked, top)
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
            val now = targets()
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

/** What each of Budget's stops says, by its name in TourStops; another page's stops say what the engine words them. */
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
        Text(stop.text ?: stringResource(stopText(stop.name)), Modifier.padding(end = 10.dp).semantics { liveRegion = LiveRegionMode.Polite },
            style = MaterialTheme.typography.bodyLarge, color = ur.text)
        PrimaryButton(stringResource(if (step == count - 1) R.string.common_done else R.string.common_next), next,
            Modifier.align(Alignment.End).padding(top = 12.dp, end = 10.dp).testTag("guide-tour-next"))
    }
}
