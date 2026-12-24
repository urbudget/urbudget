package app.urbudget.nativeapp.ui

import android.os.Build
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.layer.CompositingStrategy
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp

/** What a glass top shares with the page under it: the room the top takes, and how far the page has scrolled. */
@Stable
internal class GlassPage {
    /** The top's height once measured; until then [guess], a bar under the status bar. */
    internal var measured by mutableStateOf<Dp?>(null)
    internal var guess = 0.dp
    val room: Dp get() = measured ?: guess
    /** How far the page's content has scrolled; read while drawing, so every step of a scroll draws the glass again. */
    internal var scroll: () -> Int by mutableStateOf(NoScroll)
}

private val NoScroll: () -> Int = { 0 }

/**
 * How much glass a top shows. Until the page's first scroll position has been taken it's read straight
 * from the scroll as the top draws, so the first frame is already right; after that it eases with it.
 */
@Stable
private class GlassFade {
    val value = Animatable(0f)
    /** Whether the page's opening position has been taken: from then on, changes ease rather than jump. */
    var started by mutableStateOf(false)

    fun amount(page: GlassPage): Float = if (started) value.value else if (page.scroll() > 0) 1f else 0f
}

/** The glass top a page sits under, if it has one. */
internal val LocalGlassPage = staticCompositionLocalOf<GlassPage?> { null }

/** Whether this is a glass top's own content: a bar there has no fill of its own. */
internal val LocalGlassBar = staticCompositionLocalOf { false }

/**
 * A page's list under a glass top: a LazyColumn that keeps the top's room above its first item, on
 * top of its own padding, and tells the top when it scrolls. A plain LazyColumn where there's no glass top.
 */
@Composable
internal fun PageList(modifier: Modifier = Modifier, state: LazyListState = rememberLazyListState(), contentPadding: PaddingValues = PaddingValues(),
                      verticalArrangement: Arrangement.Vertical = Arrangement.Top, content: LazyListScope.() -> Unit) {
    val room = glassRoom(state)
    val direction = LocalLayoutDirection.current
    LazyColumn(modifier, state, PaddingValues(start = contentPadding.calculateStartPadding(direction), end = contentPadding.calculateEndPadding(direction),
        top = contentPadding.calculateTopPadding() + room, bottom = contentPadding.calculateBottomPadding()), verticalArrangement = verticalArrangement, content = content)
}

/**
 * For a list under a glass top: the room to keep above its first item (as content padding), so it
 * starts below the top and scrolls beneath it. Calling this is also what tells the top when the
 * list has scrolled. Nothing, on a page with no glass top.
 */
@Composable
internal fun glassRoom(list: LazyListState): Dp = glassRoom(list) { scrolled(list) }

/** The same for two lists side by side under one top: it turns to glass once either has scrolled under it. */
@Composable
internal fun glassRoom(first: LazyListState, second: LazyListState): Dp = glassRoom(first to second) { maxOf(scrolled(first), scrolled(second)) }

private fun scrolled(list: LazyListState) = list.firstVisibleItemScrollOffset + if (list.firstVisibleItemIndex > 0) 1_000_000 else 0

/** The same for a column that scrolls as a whole. */
@Composable
internal fun glassRoom(scroll: ScrollState): Dp = glassRoom(scroll) { scroll.value }

@Composable
private fun glassRoom(key: Any, scroll: () -> Int): Dp {
    val page = LocalGlassPage.current ?: return 0.dp
    DisposableEffect(page, key) {
        page.scroll = scroll
        onDispose { if (page.scroll === scroll) page.scroll = NoScroll }
    }
    return page.room
}

/**
 * A small image pyramid filters only the strip behind the bar. Each half-size layer
 * combines neighbouring texels of the preceding layer. Drawing that filtered image back
 * at the bar size spreads the colours under the glass without a platform blur effect.
 * The page and the controls themselves are drawn at native resolution.
 */
internal object GlassSample {
    const val divisor = 4
    fun size(width: Int, height: Int) = IntSize((width + divisor - 1) / divisor, (height + divisor - 1) / divisor)
    fun half(size: IntSize) = IntSize((size.width + 1) / 2, (size.height + 1) / 2)
}

/** Force a real intermediate texture for each filter pass. Without it the renderer can
 * concatenate the transforms and the final image would still be sharp. */
private fun DrawScope.reduce(layer: GraphicsLayer, source: GraphicsLayer, target: IntSize, tint: Color, factor: Float) {
    layer.compositingStrategy = CompositingStrategy.Offscreen
    layer.clip = true
    layer.record(target) {
        drawRect(tint)
        scale(1f / factor, pivot = Offset.Zero) { drawLayer(source) }
    }
}

/**
 * A page whose top part (its bar, and whatever stands under it, such as a search field) floats over
 * its content: clear while the content is at its start, frosted glass once it has scrolled under
 * the top. The content's list asks for [glassRoom] and keeps it as content padding. Content that
 * doesn't is [padded]: kept below the top, as on a page with a plain bar.
 *
 * The content is drawn into a layer of its own; the top draws that layer again behind itself,
 * blurred and tinted with the page's colour. Before Android 12 nothing can blur, so the tint is all
 * but solid. On a phone the glass runs from edge to edge and ends in a hairline. On a large screen
 * it starts beside the rail, where a line would stop in mid-air, so it thins out over its last
 * stretch instead and the content goes from blurred to sharp with no edge drawn at all ([soft]).
 */
@Composable
internal fun GlassTop(modifier: Modifier = Modifier, padded: Boolean = false, bar: Dp = 64.dp, tint: Color = ur.bg, soft: Boolean = wideWindow(),
                      top: @Composable ColumnScope.() -> Unit, content: @Composable () -> Unit) {
    val density = LocalDensity.current
    val page = remember { GlassPage() }
    page.guess = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + bar
    val under = rememberGraphicsLayer()
    val strip = rememberGraphicsLayer()
    val half = rememberGraphicsLayer()
    val quarter = rememberGraphicsLayer()
    val frost = rememberGraphicsLayer()
    val faded = rememberGraphicsLayer()
    // A page opened already scrolled (come back to, or a tab whose list kept its place) has its glass
    // from the first frame; only a scroll made on the page fades it in or out. The page's list tells
    // the top how far it has scrolled as it's first set up, before anything is drawn.
    val fade = remember(page) { GlassFade() }
    val scrolled by remember(page) { derivedStateOf { page.scroll() > 0 } }
    LaunchedEffect(page) {
        snapshotFlow { scrolled }.collect { on ->
            val target = if (on) 1f else 0f
            // The first value is the page as it opened: taken as it is, as the first frames drew it.
            if (fade.started) fade.value.animateTo(target, tween(180)) else { fade.value.snapTo(target); fade.started = true }
        }
    }
    val edge = ur.border
    val blurs = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
    val factor = if (blurs) GlassSample.divisor.toFloat() else 1f
    val feather = with(density) { 20.dp.toPx() } / factor
    Box(modifier) {
        Box(Modifier.fillMaxSize().then(if (padded) Modifier.padding(top = page.room) else Modifier).drawWithContent {
            under.record { this@drawWithContent.drawContent() }
            drawLayer(under)
        }) { CompositionLocalProvider(LocalGlassPage provides if (padded) null else page, content = content) }
        // The empty pointer input keeps a tap on the top's own gaps from reaching what is under it.
        Column(Modifier.fillMaxWidth().onSizeChanged { page.measured = with(density) { it.height.toDp() } }.pointerInput(Unit) {}.drawWithContent {
            val amount = fade.amount(page)
            if (amount > 0f) {
                val sample = if (blurs) GlassSample.size(size.width.toInt(), size.height.toInt())
                    else IntSize(size.width.toInt(), size.height.toInt())
                if (blurs) {
                    page.scroll()
                    val mid = GlassSample.half(sample)
                    val small = GlassSample.half(mid)
                    reduce(strip, under, sample, tint, factor)
                    reduce(half, strip, mid, tint, 2f)
                    reduce(quarter, half, small, tint, 2f)
                    reduce(frost, quarter, GlassSample.half(small), tint, 2f)
                    frost.alpha = amount
                }
                val glass: DrawScope.() -> Unit = {
                    if (blurs) scale(8f, pivot = Offset.Zero) { drawLayer(frost) }
                    drawRect(tint, alpha = amount * if (blurs) .72f else .96f)
                }
                if (soft) {
                    faded.compositingStrategy = CompositingStrategy.Offscreen
                    faded.record(sample) {
                        glass()
                        val from = ((size.height - feather) / size.height).coerceIn(0f, 1f)
                        drawRect(Brush.verticalGradient(0f to Color.Black, from to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn)
                    }
                }
                // Round the sample outwards for odd window sizes. Clip the last partial texel.
                clipRect {
                    scale(factor, pivot = Offset.Zero) {
                        if (soft) drawLayer(faded) else glass()
                    }
                }
                if (!soft) {
                    val line = 1.dp.toPx()
                    drawLine(edge, Offset(0f, size.height - line / 2), Offset(size.width, size.height - line / 2), line, alpha = amount)
                }
            }
            drawContent()
        }) { CompositionLocalProvider(LocalGlassBar provides true) { top() } }
    }
}
