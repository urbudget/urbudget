package app.urbudget.nativeapp.ui

import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.isSpecified
import androidx.compose.ui.unit.TextUnit
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.BasicText
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToDownIgnoreConsumed
import androidx.compose.ui.input.pointer.changedToUpIgnoreConsumed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.BuildConfig
import app.urbudget.nativeapp.EngineCodes
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.material3.MaterialTheme
import app.urbudget.nativeapp.slideWay
import app.urbudget.nativeapp.Generations
import app.urbudget.nativeapp.HeldPress
import app.urbudget.nativeapp.PageSlot
import app.urbudget.nativeapp.pageKey
import app.urbudget.nativeapp.sayWhenSlow
import org.json.JSONObject
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.currentCoroutineContext
import app.urbudget.nativeapp.BackgroundWork
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

/*
 * The one way a page loads (the rules are at the top of PageKeep.kt). A page asks [rememberPage]
 * for its content; it gets what it showed last time for the same scope at once, refreshed in place,
 * and never another scope's. It puts its content under [PageContent], says a slow refresh with
 * [PageProgress] in the fixed slot under its bar, and a slow first load with [DelayedSpinner] or
 * [Placeholder]. Pages don't keep, delay or spin for themselves: PageLoadingGuardTest holds them to it.
 */

/** Work quicker than this says nothing: no bar, no spinner, no dimming. */
internal const val QuietMillis = 250L

/**
 * What a page shows. [value]: its content, only ever for the scope it asked for (null until there is
 * some). [current]: the content is exactly what was asked for. [held]: it isn't, and it's being
 * replaced, so it isn't to be acted on (see [heldBack]); once the replacing has failed it's the last
 * good content, not held, with [error] saying why. [slow]: the content asked for has been coming long
 * enough to say so. [put]: content the page came by itself (what an action answered, a status polled
 * again), shown and kept in place of what's there, if the page still asks for what it set out with.
 * [retry]: try the load again (each [error] has a Try again beside it: [PageError]). [shownScope]: the
 * scope [value] is for, which a page that steps (rememberPage's steps) draws its heading from.
 */
@Stable
internal class PageState<T>(
    val value: T?, val current: Boolean, val held: Boolean, val slow: Boolean, val error: String?,
    internal val scope: Any?, val put: (T) -> Unit, val retry: () -> Unit, val shownScope: Any?,
) {
    /** Whether the content asked for is still to come (a first load, or held content's replacement). */
    val loading: Boolean get() = !current && error == null
}

/**
 * A page's content: [load] run on a worker, kept in the view model under [name] (the last [scopes]
 * scopes of it). [scope] is what the content is about (the month, account or language its heading
 * names): content kept for it is shown at once when the page opens, and content for another scope
 * never is, not even held while this one's is worked out. [keys] are what it's worked out from: a
 * budget snapshot (a JSON object, held weakly) or a [Fresh] key (a visit, a count of actions) says
 * when to work it out again, and content kept from another one stands in, held, meanwhile; any other
 * key is a choice made on the page (a search, a period, dates), and content kept for other choices
 * never shows when the page opens, though within a visit the last content stays, held, while a new
 * choice is worked out. [steps], for a page that draws its heading from [PageState.shownScope] (Budget's
 * month): whether, going from one scope to another, the page stays on the one it's leaving, whole and
 * held, until the next one's content comes, rather than showing nothing meanwhile (PageSlot). Only
 * ever within the same budget.
 */
@Composable
internal fun <T> rememberPage(vm: BudgetViewModel, name: String, scope: Any?, vararg keys: Any?, scopes: Int = 4,
                              steps: ((from: Any?, to: Any?) -> Boolean)? = null, load: suspend () -> T): PageState<T> {
    return rememberScoped(vm, name, vm.pageScope(scope), keys.map(::pageKey), scopes, steps, load)
}

/**
 * A scope with the open budget in it: its identity, and how many times its content has been replaced
 * whole under that identity (an import, a restored backup or copy, a sync reset). The view model
 * forgets every page's content when either changes, and this keeps a page that stays open across that
 * (Account & sync, the library) from showing what it has on screen for the budget as it was.
 */
private data class BudgetScope(val budget: String?, val replaced: Int, val scope: Any?, val hidden: Boolean = AmountPrivacy.hidden)

/**
 * With hidden amounts (AmountPrivacy) in it too: content worked out with the other setting is never
 * shown, not even held while this one's is worked out. Read while composing, a page follows it.
 */
internal fun BudgetViewModel.pageScope(scope: Any?): Any = BudgetScope(state.value.budgetIdentity, replacements, scope)

/** Works [name]'s content for [scope] out ahead (PageWarmer), in the scope and keys a page of this budget would ask for it. */
internal fun BudgetViewModel.warm(name: String, scope: Any?, keys: List<Any?>, lane: String = name, scopes: Int = 4, tab: Boolean = false, load: suspend () -> Any?) =
    pageScope(scope).let { scoped ->
        // Worked out with the setting it's kept under, or not kept (AmountPrivacy).
        warmer.warm(name, scoped, keys.map(::pageKey), lane, scopes, tab) { load().also { check((scoped as BudgetScope).hidden == AmountPrivacy.hidden) } }
    }

@Composable
private fun <T> rememberScoped(vm: BudgetViewModel, name: String, scope: Any, wanted: List<Any?>, scopes: Int,
                               steps: ((Any?, Any?) -> Boolean)?, load: suspend () -> T): PageState<T> {
    val latest by rememberUpdatedState(load)
    val slot = remember(name) {
        // A step never leaves one budget's content on screen for another's, nor content from before the budget was replaced whole.
        PageSlot(vm.pages, name, scopes, steps?.let { same -> { from, to ->
            from is BudgetScope && to is BudgetScope && from.budget == to.budget && from.replaced == to.replaced && from.hidden == to.hidden && same(from.scope, to.scope) } })
    }
    // The slot is plain Kotlin (PageSlot, tested on its own); this count draws the page again when it changes.
    var changes by remember(name) { mutableIntStateOf(0) }
    @Suppress("UNUSED_EXPRESSION") changes
    // Decided while composing, so the frame a scope changes in already shows none of the last one's.
    slot.ask(scope, wanted)
    val shown = slot.shown()
    val attempt = slot.attempt
    if (LocalTabVisible.current) LaunchedEffect(name, scope, wanted, attempt) {
        // A ready page needs no second composition. Only invalidate if a result arrived
        // between composition and this effect.
        val initial = slot.start(scope, wanted)
        if (initial == null) {
            vm.warmer.stop(name, scope)
            if (shown !== slot.onScreen) changes++
            return@LaunchedEffect
        }
        // Work ahead for other pages waits while this page in front works.
        vm.warmer.front(true)
        try {
            if (BuildConfig.DEBUG && PageTiming.debugDelay > 0) delay(PageTiming.debugDelay)
            if (BuildConfig.DEBUG && attempt == 0 && (name in PageTiming.debugFail || "all" in PageTiming.debugFail)) error("Couldn't load $name (debug failPages)")
            vm.warmer.awaitRunning(name, scope, wanted)
            val start = slot.start(scope, wanted) ?: return@LaunchedEffect
            val value = withContext(Dispatchers.Default) { latest() }
            slot.loaded(start, scope, wanted, value)
        } catch (cancel: CancellationException) {
            throw cancel
        } catch (failed: Exception) {
            // What the page says, wherever it shows it (PageError, a line of its own): never a refusal's engine code.
            slot.failed(scope, wanted, failed.message?.let(EngineCodes::readable) ?: Words[R.string.common_try_again])
        } finally {
            vm.warmer.front(false)
            changes++
        }
    }
    val loading = slot.loading()
    val slow = heldFor(loading)
    val put = remember(name, scope, wanted) { { value: T -> if (slot.put(scope, wanted, value)) changes++; Unit } }
    val retry = remember(slot) { { slot.retry(); changes++; Unit } }
    @Suppress("UNCHECKED_CAST")
    val shownScope = slot.shownScope()
    return PageState(shown?.value as T?, slot.current(), slot.held(), slow, slot.error(), shownScope, put, retry, (shownScope as? BudgetScope)?.scope)
}

/** Why a page's content couldn't be had, with Try again beside it. Outside anything held back, so it always takes taps. */
@Composable
internal fun PageError(message: String, retry: () -> Unit, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        FormError(message)
        TextButton(retry, Modifier.align(Alignment.End)) { Text(stringResource(R.string.page_try_again), color = ur.accent, fontWeight = FontWeight.SemiBold) }
    }
}

/** A service call as a suspending one, for a page's load: its error is thrown, and leaving the caller's scope stops its answer coming back. */
internal suspend fun BudgetViewModel.serve(method: String, params: JSONObject = JSONObject()): Any? {
    val answer = CompletableDeferred<Result<Any?>>()
    val call = service(method, params, onError = { answer.complete(Result.failure(IllegalStateException(it))) }) { answer.complete(Result.success(it)) }
    return try { answer.await().getOrThrow() } finally { call.cancel() }
}

/** A query as a suspending call; leaving the caller's scope cancels the engine's work. [anyRevision] as [BudgetViewModel.query]'s. */
internal suspend fun BudgetViewModel.await(method: String, params: JSONObject, anyRevision: Boolean = false): Result<JSONObject> {
    val response = CompletableDeferred<Result<JSONObject>>()
    // Work done ahead asks with a permit of its own, so the page in front never waits behind it.
    val background = currentCoroutineContext()[BackgroundWork]?.adopted == false
    val request = query(method, params, anyRevision = anyRevision, background = background,
        onError = { response.complete(Result.failure(IllegalStateException(it))) }) { response.complete(Result.success(it)) }
    return try { response.await() } finally { request.cancel() }
}

/**
 * Debug builds only, from MainActivity's extras: every page load takes [debugDelay] ms longer
 * ("slowPages"), to see what a slow one looks like; the first load of each page named in [debugFail]
 * ("failPages", comma-separated page names or "all") fails, to see a failure and its Try again.
 */
internal object PageTiming {
    @Volatile var debugDelay = 0L
    @Volatile var debugFail: Set<String> = emptySet()
}

/**
 * Where a page's content goes. When its scope changes the last scope's content is gone in that frame
 * rather than fading out under the new heading, and the first content to come just shows rather than
 * fading in; changes after that move (each row's [pageItem]). A page that names the [items] it draws
 * keeps its content across a scope change in which none of them would go, so its figures move to the
 * new scope's (Generations). A list keeps its place across this if its state is held outside.
 */
@Composable
internal fun PageContent(page: PageState<*>, items: Set<Any>? = null, content: @Composable () -> Unit) {
    val generations = remember { Generations() }
    key(generations.of(page.scope, page.value == null, items)) { content() }
}

/**
 * Held content (being replaced: what it would act on may already have changed) takes no taps, long
 * presses or activation keys, though it still scrolls and flings: a press's down is kept from what's
 * under it (the list still drags with it), and so is a tap's up, which cancels a tap that began before
 * the content was held; a drag's up isn't, so the list flings (HeldPress). Once it has been held long
 * enough to say so ([slow]), a screen reader hears it as updating and can't act on it either; not
 * before, so a quick refresh doesn't throw its focus. Put it on what acts on held data (its rows), not
 * on a page's navigation, search, add buttons or choices, which stay live.
 */
internal fun Modifier.heldBack(held: Boolean, slow: Boolean = false): Modifier = if (!held) this else this
    .onPreviewKeyEvent { it.key in ActivationKeys }
    .then(if (slow) Modifier.clearAndSetSemantics { contentDescription = Words[R.string.page_updating]; disabled() } else Modifier)
    .pointerInput(Unit) {
        val press = HeldPress(viewConfiguration.touchSlop)
        awaitPointerEventScope {
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                event.changes.forEach { change ->
                    when {
                        change.changedToDownIgnoreConsumed() -> { press.down(change.position.x, change.position.y); change.consume() }
                        change.changedToUpIgnoreConsumed() -> if (press.consumeUp()) change.consume()
                        change.pressed -> press.move(change.position.x, change.position.y)
                    }
                }
            }
        }
    }

/** [heldBack] for a page's held content. */
internal fun Modifier.heldBack(page: PageState<*>): Modifier = heldBack(page.held, page.held && page.slow)

/** Keys that act on what has focus. */
private val ActivationKeys = setOf(Key.Enter, Key.NumPadEnter, Key.DirectionCenter, Key.Spacebar)

/**
 * True once [on] has stayed true for [after] milliseconds: a quick load shows nothing, only a slow one
 * says it's loading. False in the very frame [on] is, so the content that ends a wait never comes
 * with the wait's indicator still showing.
 */
@Composable
internal fun heldFor(on: Boolean, after: Long = QuietMillis): Boolean =
    produceState(false, on) { sayWhenSlow(on, after) { value = it } }.value && on

/**
 * The one place a page says it's updating: a thin line along the foot of what's above it (the page's
 * bar). It takes no room of its own, so it's there whether or not it shows, and nothing is laid out
 * differently for it: not the bar, not the page under it, not the room a glass top keeps.
 */
@Composable
internal fun PageProgress(active: Boolean, modifier: Modifier = Modifier) {
    DisposableEffect(active) {
        if (active) PageLines.intValue++
        onDispose { if (active) PageLines.intValue-- }
    }
    ProgressLine(active, modifier)
}

@Composable
private fun ProgressLine(active: Boolean, modifier: Modifier) {
    Box(modifier.fillMaxWidth().layout { measurable, constraints ->
        val line = measurable.measure(constraints.copy(minHeight = 0))
        layout(line.width, 0) { line.place(0, -line.height) }
    }.height(2.dp)) {
        AnimatedVisibility(active, Modifier.matchParentSize(), enter = fadeIn(tween(150)), exit = fadeOut(tween(200))) {
            LinearProgressIndicator(Modifier.fillMaxSize(), color = ur.accent, trackColor = Color.Transparent)
        }
    }
}

/** A page's slow refresh, over the content it's replacing; a first load says so with [DelayedSpinner] instead. */
@Composable
internal fun PageProgress(page: PageState<*>, modifier: Modifier = Modifier) = PageProgress(page.slow && page.value != null, modifier)

/** How many pages' progress lines are showing: the app's own line for a save gives way to them (BusyProgress). */
private val PageLines = mutableIntStateOf(0)

/** The app's line for a slow save, under the status bar; not while a page's own line shows, so only one ever does. */
@Composable
internal fun BusyProgress(busy: Boolean, modifier: Modifier = Modifier) = ProgressLine(heldFor(busy) && PageLines.intValue == 0, modifier)

/**
 * A first load with nothing to show yet: a spinner in the middle of the room it's given, fading in
 * only once the load has been slow. Give it the room the content will take, where that's known.
 */
@Composable
internal fun DelayedSpinner(modifier: Modifier = Modifier, size: Dp = 40.dp) {
    Box(modifier, contentAlignment = Alignment.Center) {
        AnimatedVisibility(heldFor(true), enter = fadeIn(tween(200)), exit = fadeOut(tween(120))) {
            CircularProgressIndicator(Modifier.size(size), color = ur.accent, strokeWidth = if (size < 24.dp) 2.dp else 4.dp)
        }
    }
}

/**
 * A button's own work under way: a small spinner before its words, in their colour, that comes in
 * (opening room for itself) only once the work has been slow, and goes as it ends.
 */
@Composable
internal fun ButtonProgress(busy: Boolean, color: Color) {
    AnimatedVisibility(heldFor(busy), enter = fadeIn(tween(200)) + expandHorizontally(tween(200)), exit = fadeOut(tween(120)) + shrinkHorizontally(tween(160))) {
        CircularProgressIndicator(Modifier.padding(end = 8.dp).size(14.dp), color = color, strokeWidth = 2.dp)
    }
}

/**
 * Keeps a list that's at its top there when what leads it changes ([leading]: a notice coming or
 * going, the way back to this month): asked for while composing, so the frame that adds it already
 * shows it, rather than it landing above the screen's edge as the list holds its first row in place
 * and the list then jumping to it.
 */
@Composable
internal fun KeepAtTop(list: LazyListState, leading: Any?) {
    val last = remember(list) { LastLeading() }
    if (!last.seen || last.value != leading) {
        // Read without following it: only a change of what leads asks for this. A list not laid out
        // yet keeps the place it's coming back to.
        val atTop = Snapshot.withoutReadObservation { list.layoutInfo.totalItemsCount > 0 && !list.canScrollBackward }
        if (atTop) list.requestScrollToItem(0)
        last.seen = true
        last.value = leading
    }
}

/**
 * A heading's name for what a page shows (a month, a period). A new name is what's drawn from the first
 * frame it changes in, sliding in from the side it comes from (slideWay), with nothing of the old one
 * left, so the heading never names the last month over the new month's figures. [order] sorts the
 * names (a month as "2026-11").
 */
@Composable
internal fun SlidingLabel(
    text: String, order: String, modifier: Modifier = Modifier, style: TextStyle = MaterialTheme.typography.titleLarge,
    color: Color = ur.text, millis: Int = 240, smallest: TextUnit = TextUnit.Unspecified,
) {
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val last = remember { arrayOf(order) }
    // Decided while composing, so the first frame with the new name already has it where the slide starts.
    val from = remember(order) { slideWay(last[0], order, rtl).also { last[0] = order }.toFloat() }
    val shift = remember(order) { Animatable(from) }
    LaunchedEffect(order) { shift.animateTo(0f, tween(millis, easing = FastOutSlowInEasing)) }
    // A short way, within the padding round it, so no letter is cut by the button's rounded edge.
    val sliding = modifier.graphicsLayer { translationX = shift.value * SlideDistance.toPx() }
    // With a [smallest] size, a name too long for its place steps down to it before it's cut.
    if (smallest.isSpecified) BasicText(text, sliding, style = style.copy(color = color), maxLines = 1, overflow = TextOverflow.Ellipsis,
        autoSize = TextAutoSize.StepBased(minFontSize = smallest, maxFontSize = style.fontSize, stepSize = 1.sp))
    else Text(text, sliding, style = style, color = color, maxLines = 1, overflow = TextOverflow.Ellipsis)
}

/** How far a heading's new name slides in from. */
private val SlideDistance = 5.dp

/** What led a list when it was last composed. */
private class LastLeading { var seen = false; var value: Any? = null }

/** The room content will take, kept while it's first worked out, so it comes in without pushing what's under it. */
@Composable
internal fun Placeholder(height: Dp, modifier: Modifier = Modifier) = Spacer(modifier.fillMaxWidth().height(height))

/**
 * How a page's rows and sections come and go once it's showing: new ones fade in, gone ones fade
 * out, and the rest slide to their places rather than jumping. Each needs a key.
 */
internal fun LazyItemScope.pageItem(): Modifier = Modifier.animateItem(fadeInSpec = tween(200, delayMillis = 40),
    placementSpec = spring(stiffness = Spring.StiffnessMediumLow, visibilityThreshold = IntOffset.VisibilityThreshold), fadeOutSpec = tween(140))

/**
 * A display model built on a worker from `keys`, for a page's own derived views (a search over its
 * content, a chart's period): while a new one builds the previous one stays; null only until the
 * first is ready. A page's content itself comes from [rememberPage].
 */
@Composable
internal fun <T> rememberPrepared(vararg keys: Any?, build: suspend () -> T): T? {
    val latest by rememberUpdatedState(build)
    val result by produceState<T?>(null, *keys) { value = withContext(Dispatchers.Default) { latest() } }
    return result
}
