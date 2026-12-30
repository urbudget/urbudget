package app.urbudget.nativeapp.ui

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * What stands over a page and folds small as the page scrolls: a drag up folds it first, moving with
 * the finger, and only then scrolls the rows; it opens again once they're back at their start. Let go
 * part of the way, it goes on to the nearer end.
 */
@Stable
internal class FoldingHead(folded: Boolean) {
    /** How far it has folded, 0 to 1. Read where things are laid out or drawn, not where they're composed. */
    var amount by mutableFloatStateOf(if (folded) 1f else 0f)
        private set

    /** A part of it: what folding it saves, and how much of that it still takes. In whole pixels, so the page under it keeps one height all the way. */
    class Part { var saves = 0; var now = 0 }
    private val parts = mutableListOf<Part>()
    fun add(part: Part) { parts += part }
    fun remove(part: Part) { parts -= part }
    val saves get() = parts.sumOf { it.saves }
    val now get() = parts.sumOf { it.now }

    /** Its pages' lists, and which of them is in front. */
    private val lists = mutableStateMapOf<Any, LazyListState>()
    var front by mutableStateOf<Any?>(null)
    fun put(page: Any, list: LazyListState) { lists[page] = list }
    fun drop(page: Any, list: LazyListState) { if (lists[page] === list) lists.remove(page) }
    private val list get() = front?.let(lists::get) ?: lists.values.singleOrNull()

    /** Whether rows of the page in front have gone up under it. */
    val over get() = list?.let { it.firstVisibleItemIndex > 0 || it.firstVisibleItemScrollOffset > 0 } == true

    /** The page in front has all its rows in view with the head open: there's nothing to fold it for. */
    private fun roomy(): Boolean {
        val list = list ?: return false
        val shown = list.layoutInfo
        val last = shown.visibleItemsInfo.lastOrNull() ?: return false
        return !over && last.index == shown.totalItemsCount - 1 && last.offset + last.size + shown.afterContentPadding <= shown.viewportEndOffset - saves
    }

    /** Folds it by [dy] of a drag (up is negative), and says how much of that it took. */
    fun by(dy: Float): Float {
        val room = saves
        if (room == 0 || dy == 0f || dy < 0f && amount == 0f && roomy()) return 0f
        val was = amount
        amount = (was - dy / room).coerceIn(0f, 1f)
        return (was - amount) * room
    }

    /** Lets it come to rest at the nearer end, or where a finger was sending it. */
    suspend fun settle(velocity: Float) {
        if (amount <= 0f || amount >= 1f || saves == 0) return
        go(if (abs(velocity) > 400f) velocity < 0f else amount > .5f, velocity)
    }

    /** Opens it over a page that has no use for the room. */
    suspend fun openIfRoomy() { if (amount > 0f && roomy()) go(false, 0f) }

    private suspend fun go(fold: Boolean, velocity: Float) =
        animate(amount, if (fold) 1f else 0f, -velocity / maxOf(1, saves), spring(stiffness = Spring.StiffnessMediumLow, visibilityThreshold = .001f)) { value, _ -> amount = value.coerceIn(0f, 1f) }

    val connection = object : NestedScrollConnection {
        override fun onPreScroll(available: Offset, source: NestedScrollSource) = if (available.y < 0f) Offset(0f, by(available.y)) else Offset.Zero
        override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource) = if (available.y > 0f) Offset(0f, by(available.y)) else Offset.Zero
        override suspend fun onPostFling(consumed: Velocity, available: Velocity): Velocity { settle(available.y); return Velocity.Zero }
    }
}

@Composable
internal fun rememberFoldingHead(): FoldingHead = rememberSaveable(saver = Saver({ it.amount > .5f }, { FoldingHead(it) })) { FoldingHead(false) }

/** A part of [head], which gives the height it has now with [height]. With no head it's always whole. */
@Composable
internal fun rememberFoldingPart(head: FoldingHead?): FoldingHead.Part {
    val part = remember(head) { FoldingHead.Part() }
    DisposableEffect(head, part) { head?.add(part); onDispose { head?.remove(part) } }
    return part
}

/** How tall a part is now that is [full] tall, and [least] when [head] is folded. */
internal fun FoldingHead.Part.height(head: FoldingHead?, full: Int, least: Int): Int {
    saves = full - least
    now = (saves * (1f - (head?.amount ?: 0f))).roundToInt()
    return least + now
}

/** A part that's gone once [head] is folded, faded out before it's cut short. */
@Composable
internal fun Modifier.foldsAway(head: FoldingHead?): Modifier {
    if (head == null) return this
    val part = rememberFoldingPart(head)
    return clipToBounds().layout { measurable, constraints ->
        val placeable = measurable.measure(constraints)
        layout(placeable.width, part.height(head, placeable.height, 0)) { placeable.place(0, 0) }
    }.graphicsLayer { alpha = (1f - head.amount * 1.7f).coerceAtLeast(0f) }
}

/**
 * [top] over [page], which scrolls under it. The page has the height it needs with the head folded and
 * only moves as that opens, so its rows aren't laid out again on the way. Rows fade into the page's
 * colour before they reach the head, rather than being cut off along it.
 */
@Composable
internal fun FoldingPage(head: FoldingHead, modifier: Modifier = Modifier, top: @Composable () -> Unit, page: @Composable () -> Unit) {
    val ground = ur.bg
    val over by remember(head) { derivedStateOf { head.over } }
    val fade = animateFloatAsState(if (over) 1f else 0f, tween(180), label = "edge")
    val drag = rememberDraggableState { head.by(it) }
    Layout({
        Box(Modifier.fillMaxSize().fadesUnder(ground) { fade.value }) { page() }
        Box(Modifier.fillMaxWidth().draggable(drag, Orientation.Vertical, onDragStopped = { head.settle(it) }), Alignment.TopCenter) { top() }
    }, modifier.clipToBounds().nestedScroll(head.connection)) { (under, over), constraints ->
        val lid = over.measure(constraints.copy(minHeight = 0, maxHeight = Constraints.Infinity))
        val room = (constraints.maxHeight - (lid.height - head.now)).coerceAtLeast(0)
        val body = under.measure(Constraints.fixed(constraints.maxWidth, room))
        layout(constraints.maxWidth, constraints.maxHeight) {
            body.placeWithLayer(0, lid.height)
            lid.place(0, 0)
        }
    }
}

/** What reaches this one's top edge thins out into [ground] over its last stretch, as much as [amount] says. */
private fun Modifier.fadesUnder(ground: Color, amount: () -> Float): Modifier = drawWithContent {
    drawContent()
    val on = amount()
    if (on > 0f) {
        val deep = 34.dp.toPx()
        drawRect(Brush.verticalGradient(0f to ground, .18f to ground, .4f to ground.copy(alpha = .82f), .7f to ground.copy(alpha = .32f), 1f to ground.copy(alpha = 0f), startY = 0f, endY = deep), size = Size(size.width, deep), alpha = on)
    }
}
