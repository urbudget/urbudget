package app.urbudget.nativeapp

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject
import java.lang.ref.WeakReference
import kotlin.math.sign
import kotlin.coroutines.AbstractCoroutineContextElement
import kotlin.coroutines.CoroutineContext

/*
 * How every page loads (ui/PageLoading.kt draws it). A page opens on what it last showed for the
 * same scope and refreshes it in place; another budget's, month's, account's or language's content
 * never stands in, not even for a frame (Budget, which names its month from the rows it draws, stays
 * on the month it shows, whole, until the next is ready: PageSlot's steps); held content that's being
 * replaced takes no taps; quick work says nothing, slow work shows one indicator in a fixed place; the
 * main pages are worked out ahead a moment after the app settles. The deciding is here, in plain
 * Kotlin, so it's tested without a screen (PageKeepTest).
 */

/**
 * A page's content as it was last worked out: what it's about ([scope]: the month, account or
 * language its heading names) and exactly what it was worked out from ([keys]: the budget snapshot,
 * and choices made on the page such as a search or a period).
 */
internal class Kept(val scope: Any?, val keys: List<Any?>, val value: Any?) {
    /** A speculative page gets refreshed after edits only once it has been used. */
    @Volatile var visited = false

    /** Whether this is exactly what [scope] and [keys] ask for, rather than an earlier version standing in. */
    fun isFor(scope: Any?, keys: List<Any?>): Boolean = this.scope == scope && this.keys == keys
}

/** A load that failed, for the exact scope and keys it was asked for: only then is it said. */
internal class PageFailure(val scope: Any?, val keys: List<Any?>, val message: String)

/**
 * Why [scope] and [keys] couldn't be had, if that's what failed. A failure leaves what's on screen
 * alone, so a refresh that fails keeps the last good content and says so beside it.
 */
internal fun PageFailure?.saidFor(scope: Any?, keys: List<Any?>): String? = this?.takeIf { it.scope == scope && it.keys == keys }?.message

/**
 * When a page's content is drawn afresh (ui/PageLoading.kt's PageContent): when its first content
 * comes, so it just shows rather than fading in, and when its scope changes, so the last scope's rows
 * never fade out under the new heading. A page that says which items it draws ([of]'s items) keeps
 * its content across a scope change when every item of the last scope is among the new one's: they
 * take the new scope's figures in the same frame as its heading, and move to them (a figure rolls, a
 * colour fades). Every change within a scope moves.
 */
internal class Generations {
    private var n = 0
    private var started = false
    private var scope: Any? = null
    private var empty = true
    private var items: Set<Any>? = null

    fun of(scope: Any?, empty: Boolean, items: Set<Any>? = null): Int {
        if (started) {
            val last = this.items
            if (empty != this.empty) n++
            else if (scope != this.scope && (items == null || last == null || !items.containsAll(last))) n++
        }
        started = true
        this.scope = scope; this.empty = empty; this.items = items
        return n
    }
}

/**
 * Which way a heading's new name comes in (ui/PageLoading.kt's SlidingLabel): from the end (1) for a
 * later one, from the start (-1) for an earlier one, not at all (0) for the same; mirrored in Arabic.
 */
internal fun slideWay(before: String, after: String, rtl: Boolean): Int = after.compareTo(before).sign.let { if (rtl) -it else it }

/** Says [on] once it has stayed so for [after] ms, and false at once: what ui/PageLoading.kt's heldFor draws from. */
internal suspend fun sayWhenSlow(on: Boolean, after: Long, say: (Boolean) -> Unit) {
    say(false)
    if (on) { delay(after); say(true) }
}

/**
 * A key that says only when a page's content is to be worked out again: the budget snapshot it's
 * from, a visit, a count of actions. When a page opens, content kept from another one stands in
 * (held) while it's worked out again. A page's other keys are its own choices (a search, a period,
 * dates): content kept for other choices never shows when the page opens. A snapshot is held weakly,
 * so content kept for a page doesn't keep old budgets alive.
 */
internal class Fresh private constructor(private val ref: WeakReference<Any>?, private val plain: Any?, private val hash: Int) {
    override fun equals(other: Any?): Boolean = other is Fresh &&
        if (ref != null) other.ref != null && ref.get().let { it != null && it === other.ref.get() } else other.ref == null && plain == other.plain
    override fun hashCode(): Int = hash

    companion object {
        /** A snapshot, by identity, held weakly. */
        fun snapshot(value: Any): Fresh = Fresh(WeakReference(value), null, System.identityHashCode(value))
        /** A visit, a count of actions, a sync pass: by value. */
        fun of(value: Any?): Fresh = Fresh(null, value, value.hashCode())
    }
}

/** A page's key as it's kept: a budget snapshot (a JSON object) is a [Fresh] one, held weakly; anything else is as given. */
internal fun pageKey(key: Any?): Any? = if (key is JSONObject) Fresh.snapshot(key) else key

/** Whether two sets of keys make the same choices, whatever their [Fresh] keys say. */
internal fun sameChoices(a: List<Any?>, b: List<Any?>): Boolean =
    a.size == b.size && a.indices.all { i -> (a[i] is Fresh && b[i] is Fresh) || a[i] == b[i] }

/**
 * What a page shows for [scope] and [keys], from what it has on screen and what's kept for it: the
 * one that's exactly for them, else whichever is for the same scope, else nothing. Content for
 * another scope is never returned, so in the frame a page's scope changes the last scope's content
 * is already gone; nor, when the page opens, is content kept for other choices of its own (another
 * search, other dates). Something returned that isn't [Kept.isFor] these keys is held: shown while
 * the page works the new content out, and not to be acted on.
 */
internal fun pageShown(onScreen: Kept?, kept: Kept?, scope: Any?, keys: List<Any?>): Kept? {
    val mine = onScreen?.takeIf { it.scope == scope }
    val theirs = kept?.takeIf { it.scope == scope && sameChoices(it.keys, keys) }
    return when {
        mine?.keys == keys -> mine
        theirs?.keys == keys -> theirs
        else -> mine ?: theirs
    }
}

/**
 * What each page last showed, by the page's name, so a page come back to opens on it at once. It's
 * handed back only for the same scope, and the view model forgets all of it when another budget
 * opens. A few scopes are kept for each page, so going back to a month or an account just left, or
 * one worked out ahead, shows at once too.
 */
internal class PageKeep(private val scopesPerPage: Int = 4) {
    private val pages = HashMap<String, ArrayDeque<Kept>>()

    @Synchronized
    operator fun get(name: String, scope: Any?): Kept? = pages[name]?.firstOrNull { it.scope == scope }

    /** Keeps [kept] as [name]'s content for its scope, in place of what was kept for that scope; the oldest scope goes once there are too many. */
    @Synchronized
    fun put(name: String, kept: Kept, limit: Int = scopesPerPage) {
        val held = pages.getOrPut(name) { ArrayDeque() }
        held.removeAll { it.scope == kept.scope }
        held.addFirst(kept)
        while (held.size > limit) held.removeLast()
    }

    /**
     * A value worked out from [of] (a budget snapshot, say) and kept while [of] is the latest, for work
     * that more than one page or a warm-up needs: the register's index, made once per snapshot.
     */
    inline fun <T> derived(name: String, of: Any?, build: () -> T): T {
        @Suppress("UNCHECKED_CAST")
        get(name, of)?.let { return it.value as T }
        return build().also { put(name, Kept(of, emptyList(), it), limit = 1) }
    }

    private var generation = 0L

    /** Derive a snapshot value, optionally qualified by a choice such as the as-of date.
     * The preceding value is only reusable for the same choice. Never keep failed (null) reads
     * or let late work overwrite a newer result. Never hold the lock during I/O. */
    @Suppress("UNCHECKED_CAST")
    suspend fun <T> updating(name: String, snapshot: JSONObject, choice: Any? = null, build: suspend (T?) -> T): T {
        val key = Fresh.snapshot(snapshot)
        val keys = listOfNotNull(choice)
        val (epoch, previous) = synchronized(this) { generation to pages[name]?.firstOrNull() }
        if (previous?.isFor(key, keys) == true) return previous.value as T
        val value = build(previous?.takeIf { it.keys == keys }?.value as T?)
        if (value == null) return value
        synchronized(this) {
            if (generation == epoch && pages[name]?.firstOrNull() === previous)
                put(name, Kept(key, keys, value), limit = 1)
        }
        return value
    }

    /** Forgets everything: another budget is open, and nothing of the last one's may stand in. */
    @Synchronized
    fun forget() { generation++; pages.clear() }
}

/** Background queries have one permit of their own. Once a visible page adopts the work,
 * subsequent queries use the foreground permits too. */
internal class BackgroundWork : AbstractCoroutineContextElement(BackgroundWork) {
    companion object Key : CoroutineContext.Key<BackgroundWork>
    private val viewers = java.util.concurrent.atomic.AtomicInteger()
    val adopted: Boolean get() = viewers.get() > 0

    suspend fun await(job: Job) {
        viewers.incrementAndGet()
        try { job.join() } finally { viewers.decrementAndGet() }
    }
}

/**
 * Prepare current tabs as soon as the visible page is ready. Two preparations can overlap
 * (e.g. indexing while a report awaits the engine). Speculative work such as adjacent months
 * still waits for quiet and runs serially. The engine has its own background query limit.
 *
 * A lane tracks a replaceable request. A visible page can adopt an exact, running request,
 * but never queues behind an idle timer, a different filter, or another snapshot.
 */
internal class PageWarmer(
    private val scope: CoroutineScope, private val keep: PageKeep,
    private val settle: Long = 1_500, private val worker: CoroutineContext = Dispatchers.Default.limitedParallelism(2),
) {
    private class Pending(val name: String, val scope: Any?, val keys: List<Any?>) {
        lateinit var job: Job
        val work = BackgroundWork()
        var started = false
    }
    private val pending = HashMap<String, Pending>()
    private val warmed = HashMap<String, Any?>()
    private val capacity = Semaphore(2)
    private val speculative = Mutex()
    private val inFront = MutableStateFlow(0)

    @Synchronized
    fun front(working: Boolean) {
        inFront.value = (inFront.value + if (working) 1 else -1).coerceAtLeast(0)
    }

    /** Unvisited pages are prepared once. After edits only refresh tabs the user has visited,
     * and only if the request keeps the same choices. */
    @Synchronized
    fun warm(name: String, scope: Any?, keys: List<Any?>, lane: String = name, scopes: Int = 4,
             tab: Boolean = false, load: suspend () -> Any?) {
        val old = pending[lane]
        if (old != null && old.name == name && old.scope == scope && old.keys == keys && old.job.isActive) return
        pending.remove(lane)?.job?.cancel()
        val before = keep[name, scope]
        if (before == null) {
            if (warmed.containsKey(lane) && warmed[lane] == scope) return
        } else if (!tab || !before.visited || before.keys == keys || !sameChoices(before.keys, keys)) return

        val request = Pending(name, scope, keys)
        request.job = this.scope.launch(start = CoroutineStart.LAZY) {
            try {
                suspend fun prepare() = capacity.withPermit {
                    inFront.first { it == 0 }
                    synchronized(this@PageWarmer) {
                        if (pending[lane] !== request || keep[name, scope] !== before) return@withPermit
                        request.started = true
                    }
                    val value = withContext(worker + request.work) { load() }
                    synchronized(this@PageWarmer) {
                        if (pending[lane] !== request) return@withPermit
                        synchronized(keep) {
                            if (keep[name, scope] === before) {
                                keep.put(name, Kept(scope, keys, value).also { it.visited = before != null }, scopes)
                                warmed[lane] = scope
                            }
                        }
                    }
                }
                if (tab) prepare() else {
                    delay(settle)
                    speculative.withLock { prepare() }
                }
            } catch (cancel: CancellationException) {
                throw cancel
            } catch (_: Exception) {
                // Never cache a failed prediction. A visible caller retries with its normal error UI.
            } finally {
                synchronized(this@PageWarmer) { pending.remove(lane, request) }
            }
        }
        pending[lane] = request
        request.job.start()
    }

    @Synchronized
    fun waiting(lane: String): Boolean = pending[lane]?.job?.isActive == true

    /** Take ownership only of work already running. Joining a failed or superseded request
     * simply leaves the normal foreground load to run. Always recheck PageSlot after joining. */
    suspend fun awaitRunning(name: String, scope: Any?, keys: List<Any?>) {
        val request = synchronized(this) {
            val match = pending.values.firstOrNull {
                it.name == name && it.scope == scope && it.keys == keys && it.started && it.job.isActive
            }
            cancelOthers(name, scope, match)
            match
        } ?: return
        request.work.await(request.job)
    }

    @Synchronized
    fun stop(name: String, scope: Any?) = cancelOthers(name, scope, null)

    private fun cancelOthers(name: String, scope: Any?, except: Pending?) {
        // Detach before cancelling. A job can run its finally block inline.
        val others = pending.filterValues { it.name == name && it.scope == scope && it !== except }
        others.keys.forEach { pending.remove(it) }
        others.values.forEach { it.job.cancel() }
    }

    @Synchronized
    fun forget() {
        val old = pending.values.toList()
        pending.clear()
        warmed.clear()
        old.forEach { it.job.cancel() }
    }
}

/**
 * One page's loading, as the screen drives it (ui/PageLoading.kt's rememberPage): what's on screen,
 * what failed, and what to do when a load ends or the page puts content of its own. [ask] is told what
 * the page wants each time it draws.
 *
 * [steps] is for a page that steps from scope to scope and draws its heading from its content's own
 * scope ([shownScope]), as Budget names the month of the rows under it: whether it may stay on the
 * scope it's leaving, whole and held, while the one it's going to is worked out. Its heading, figures
 * and rows then change together in the frame the new content comes, so nothing of one scope is drawn
 * under another's name, and the page never goes blank between them. Other pages never do this: their
 * heading follows what they ask for, so the last scope's content goes in the frame the scope changes.
 */
internal class PageSlot(private val keep: PageKeep, private val name: String, private val scopes: Int = 4,
                        private val steps: ((from: Any?, to: Any?) -> Boolean)? = null) {
    var onScreen: Kept? = null
        private set
    var failure: PageFailure? = null
        private set
    /** How many times the page has been asked to try again: a new one loads again, for the same scope and keys. */
    var attempt = 0
        private set
    private var scope: Any? = null
    private var keys: List<Any?> = emptyList()

    fun ask(scope: Any?, keys: List<Any?>) { this.scope = scope; this.keys = keys }
    fun shown(): Kept? = pageShown(onScreen, keep[name, scope], scope, keys) ?: leaving(onScreen)
    /** The scope of what's shown: the one asked for, or the one a page that [steps] is leaving. */
    fun shownScope(): Any? = shown()?.scope ?: scope
    fun current(): Boolean = shown()?.isFor(scope, keys) == true
    fun error(): String? = failure.saidFor(scope, keys)
    /**
     * Content on screen that's being replaced, and so isn't to be acted on. Not once the replacing has
     * failed: then it's the last good content, said to be so, and the page (its Try again first) is live.
     */
    fun held(): Boolean = shown() != null && !current() && error() == null
    /** Whether a load for what's asked is still to come back. */
    fun loading(): Boolean = !current() && error() == null

    /** A load for [scope] and [keys] is starting: what stands in meanwhile, or null when there's nothing to load. */
    fun start(scope: Any?, keys: List<Any?>): Start? {
        val shown = pageShown(onScreen, keep[name, scope], scope, keys) ?: leaving(onScreen, scope, keys)
        onScreen = shown
        if (shown?.isFor(scope, keys) != true) return Start(shown)
        shown.visited = true
        return null
    }

    /**
     * A load came back. Content the page put meanwhile for these very scope and keys (an action's answer)
     * is newer, and stays; anything else on screen is what the load replaces.
     */
    fun loaded(start: Start, scope: Any?, keys: List<Any?>, value: Any?) {
        if (onScreen !== start.shown && onScreen?.isFor(scope, keys) == true) return
        val made = Kept(scope, keys, value).also { it.visited = true }
        keep.put(name, made, scopes)
        onScreen = made
        failure = null
    }

    fun failed(scope: Any?, keys: List<Any?>, message: String) {
        failure = PageFailure(scope, keys, message)
        // A page that stepped is on the new scope now, saying why it couldn't be had: the one it left
        // isn't kept to come back when it tries again.
        if (onScreen?.scope != scope) onScreen = null
    }

    /**
     * What a page that [steps] stays on while the scope it's going to is worked out: what's on screen for
     * the scope it's leaving. Not once the new scope's load has failed (the page is on the new scope then,
     * with why), and never across what [steps] doesn't allow (another budget or language).
     */
    private fun leaving(onScreen: Kept?, scope: Any? = this.scope, keys: List<Any?> = this.keys): Kept? =
        onScreen?.takeIf { it.scope != scope && failure.saidFor(scope, keys) == null && steps?.invoke(it.scope, scope) == true }

    /**
     * Content the page came by itself, for the scope and keys it was asked for when it set out. One
     * that set out for what the page no longer asks for (it was opened again meanwhile) is let go: the
     * page's own load brings what's asked for now.
     */
    fun put(scope: Any?, keys: List<Any?>, value: Any?): Boolean {
        if (scope != this.scope || keys != this.keys) return false
        val made = Kept(scope, keys, value).also { it.visited = true }
        keep.put(name, made, scopes)
        onScreen = made
        failure = null
        return true
    }

    /** Try again: what failed is forgotten, and the next [attempt] loads anew. */
    fun retry() { failure = null; attempt++ }

    /** What was on screen when a load set out. */
    class Start(val shown: Kept?)
}

/**
 * A press on held content (ui/PageLoading.kt's heldBack): its down is kept from what's under it, so
 * nothing there starts to act (the list still drags with it). Its up is kept too when it ends a tap,
 * which cancels a tap that began before the content was held; not when it ends a drag, so the list
 * flings with it.
 */
internal class HeldPress(private val slop: Float) {
    private var x = 0f
    private var y = 0f
    private var dragged = false
    fun down(x: Float, y: Float) { this.x = x; this.y = y; dragged = false }
    fun move(x: Float, y: Float) {
        val dx = x - this.x
        val dy = y - this.y
        if (dx * dx + dy * dy > slop * slop) dragged = true
    }
    fun consumeUp(): Boolean = !dragged
}
