package app.urbudget.nativeapp.ui

import android.content.res.Configuration
import android.os.SystemClock
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowForward
import androidx.compose.material.icons.automirrored.outlined.HelpOutline
import androidx.compose.material.icons.automirrored.outlined.ReceiptLong
import androidx.compose.material.icons.outlined.AccountBalance
import androidx.compose.material.icons.outlined.Bookmark
import androidx.compose.material.icons.outlined.Cancel
import androidx.compose.material.icons.outlined.Category
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Event
import androidx.compose.material.icons.outlined.Insights
import androidx.compose.material.icons.outlined.NotificationImportant
import androidx.compose.material.icons.outlined.Person
import androidx.compose.material.icons.outlined.School
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.NativeServices
import app.urbudget.nativeapp.serviceCode
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.search.Answer
import app.urbudget.nativeapp.search.BudgetIdentity
import app.urbudget.nativeapp.search.ClientAttention
import app.urbudget.nativeapp.search.SavedViewSource
import app.urbudget.nativeapp.search.HandlerInfo
import app.urbudget.nativeapp.search.NativeSearchService
import app.urbudget.nativeapp.search.QueryLink
import app.urbudget.nativeapp.search.Related
import app.urbudget.nativeapp.search.SearchBack
import app.urbudget.nativeapp.search.SearchBackends
import app.urbudget.nativeapp.search.SearchBackground
import app.urbudget.nativeapp.search.SearchContext
import app.urbudget.nativeapp.search.SearchDestination
import app.urbudget.nativeapp.search.SearchGroup
import app.urbudget.nativeapp.search.SearchHit
import app.urbudget.nativeapp.search.SearchPage
import app.urbudget.nativeapp.search.SearchRoute
import app.urbudget.nativeapp.search.SearchRoutes
import app.urbudget.nativeapp.search.SearchScope
import app.urbudget.nativeapp.search.SearchService
import app.urbudget.nativeapp.search.SearchSession
import app.urbudget.nativeapp.search.SearchWire
import app.urbudget.nativeapp.search.SourceState
import app.urbudget.nativeapp.search.Suggestion
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import java.time.LocalDate

/**
 * Search UrBudget on Android (Request 57): one session per window, hosted by UrBudgetApp above
 * Welcome and the budget's own content (App.kt), so it outlives a page change, a rotation or a fold
 * (the activity handles those itself) and ends with the budget, the profile or the app's time away.
 *
 * Nothing of it is kept on disk or in saved state: no query text, ids or results in a Bundle,
 * `rememberSaveable` or preferences. It lives in [SearchController], in memory.
 */

/** What search reads besides its text, from the page under it: set by BudgetContent as it draws. */
internal data class SearchPlace(
    val budgetId: String? = null, val revision: String? = null, val month: String = java.time.YearMonth.now().toString(),
    val page: String = "welcome", val account: String? = null, val category: String? = null,
    val currency: String = "", val dateFormat: String? = null, val access: String = "noBudget",
    val names: Map<String, String> = emptyMap(),
)

/** The window's search, for More's field, Welcome's magnifier and the pages' own fields. */
internal val LocalSearch = staticCompositionLocalOf<SearchController?> { null }

/**
 * Where a page search opened should scroll to (a setting's section, a schedule): taken once by the
 * page it's for. [key] changes with each request.
 */
@Stable
internal class PageAnchor {
    var key by mutableIntStateOf(0); private set
    private var page: String? = null
    private var anchor: String? = null
    fun ask(page: String, anchor: String?) { this.page = page; this.anchor = anchor; key++ }
    fun take(page: String): String? = anchor?.takeIf { this.page == page }.also { if (it != null) { anchor = null; this.page = null } }
}
internal val LocalPageAnchor = staticCompositionLocalOf<PageAnchor?> { null }


/** Ctrl+K from a hardware keyboard (MainActivity), counted, so each press opens search once. */
internal object SearchKeys { val requests = MutableStateFlow(0) }

/**
 * What owns the screen just now: an editor or form, a selection, a tour. Ctrl+K waits until it has ended,
 * as the magnifier does by not being there (plan §3: finish or cancel the mode first, then one action), so
 * a result can never open over a draft and take its place. A press while one holds does nothing.
 */
internal object SearchGuards {
    private val held = HashSet<Any>()
    val holding: Boolean get() = held.isNotEmpty()
    fun hold(owner: Any) { held += owner }
    fun release(owner: Any) { held -= owner }
}

/** Holds search's shortcut while [active]: an editor open, a selection made, a tour showing. */
@Composable
internal fun GuardSearch(active: Boolean) {
    val owner = remember { Any() }
    DisposableEffect(active) {
        if (active) SearchGuards.hold(owner)
        onDispose { SearchGuards.release(owner) }
    }
}

/** Whether search is up: MainActivity keeps it out of the recent apps' picture while it is. */
internal object SearchPresence {
    var open by mutableStateOf(false)
}

/** A route search asked the app to open, numbered so each is taken once. */
internal class RouteRequest(val key: Int, val route: SearchRoute)

/** Where the results list was, to come back to it from a result. */
internal class SearchListPlace(var index: Int = 0, var offset: Int = 0)

/** The engine's search calls, or a test's stand-in. */
internal fun searchService(): SearchService? = SearchBackends.override ?: NativeSearch

internal val NativeSearch = NativeSearchService { method, params -> NativeServices.call(method, params) }

/**
 * One window's search: the field, the scope, the latest page bound to the latest request, and what
 * a result opened. Replies are bound to session, request, context key and language epoch
 * (SearchSession); a stale one is dropped. It closes the session on a budget or profile change and
 * after more than a minute in the background, and covers itself while the app is away.
 */
@Stable
internal class SearchController(private val scope: CoroutineScope, private val service: () -> SearchService? = ::searchService,
                                clock: () -> Long = SystemClock::elapsedRealtime, private val io: kotlin.coroutines.CoroutineContext = Dispatchers.IO,
                                private val today: () -> LocalDate = LocalDate::now) {
    private companion object { const val BUILD_WAITS = 120; const val BUILD_WAIT_MS = 250L }
    var shown by mutableStateOf(false); private set
    var text by mutableStateOf("")
    var scopeChoice by mutableStateOf(SearchScope.All)
    var page by mutableStateOf<SearchPage?>(null); private set
    /** An expanded group's own rows (a request with `group`), in place of the first three. */
    var groupRows by mutableStateOf<SearchGroup?>(null); private set
    var groupCursor by mutableStateOf<String?>(null); private set
    private var groupJob: Job? = null
    var loading by mutableStateOf(false); private set
    var unavailable by mutableStateOf(false); private set
    var expanded by mutableStateOf<String?>(null)
    var related by mutableStateOf<String?>(null)
    var notice by mutableStateOf<Int?>(null)
    var covered by mutableStateOf(false); private set
    /** Undo or Redo found by search, waiting for a yes. */
    var confirm by mutableStateOf<String?>(null)
    var route by mutableStateOf<RouteRequest?>(null)
    /** A result is open: Back from it comes back to search as it was. */
    var returning by mutableStateOf(false)
    var place by mutableStateOf(SearchPlace())
    var profile by mutableStateOf("local")
    var language = "en"
    /** Visible titles for the handlers, in the interface's language, sent with the context. */
    var titles: Map<String, String> = emptyMap()
    val list = SearchListPlace()
    /** The question the page shown answers; a page for another one starts the list at the top ([toTop]). */
    private var shownQuestion: Triple<String, SearchScope, String?>? = null
    var toTop by mutableStateOf(false)
    var focusKey: String? = null
    /** A link's follow-up query (a category's Spending this month), sent with the next request. */
    private var link: QueryLink? = null
    private val revealed = mutableStateMapOf<String, Int>()
    private var session: SearchSession? = null
    private val sessionLock = Mutex()
    private var lifetime = 0L
    private var sourcesDirty = true
    private var job: Job? = null
    private var routes = 0
    private val background = SearchBackground(clock)
    /** The budget and profile the session was opened for: another closes it. */
    private var openedFor: Triple<String?, String, String?>? = null

    /** Opens search on [initial] text and [scope] (a page's own field hands its words over), or as it was left. */
    fun show(initial: String? = null, scope: SearchScope? = null) {
        if (initial != null) { text = initial; expanded = null; related = null; groupRows = null }
        if (scope != null) scopeChoice = scope
        returning = false
        shown = true
        SearchPresence.open = true
        search(immediately = true)
    }

    /** Close: search and its keyboard go, and its private state with them. The page it was opened over is as it was. */
    fun close() {
        shown = false; returning = false
        SearchPresence.open = false
        end()
    }

    /** A result opened: the window steps aside, keeping the query, scope, group and scroll to come back to. */
    private fun stepAside(route: SearchRoute) {
        shown = false
        SearchPresence.open = false
        returning = true
        this.route = RouteRequest(++routes, route)
    }

    /** Back from a result: search again as it was. */
    fun comeBack() {
        sourcesDirty = true
        returning = false
        shown = true
        SearchPresence.open = true
        search(immediately = true)
    }

    /** Back inside search: the keyboard first (the system's), then Related, then a group, then search itself. */
    fun back(keyboard: Boolean) {
        when (SearchBack.step(keyboard, related != null, expanded != null)) {
            SearchBack.Step.HideKeyboard -> Unit
            SearchBack.Step.CollapseRelated -> related = null
            SearchBack.Step.CollapseGroup -> collapse()
            SearchBack.Step.Close -> close()
        }
    }

    /** Ends the session and forgets everything it showed. */
    private fun end() {
        lifetime++
        groupJob?.cancel(); groupCursor = null
        engineIdFor = null
        sourcesDirty = true
        job?.cancel(); job = null
        val ending = session
        session = null; openedFor = null
        page = null; groupRows = null; text = ""; expanded = null; related = null; notice = null; confirm = null; link = null
        scopeChoice = SearchScope.All; loading = false; unavailable = false; returning = false; covered = false
        revealed.clear(); list.index = 0; list.offset = 0; focusKey = null; shownQuestion = null; toTop = false
        if (ending != null) scope.launch(io) { ending.close() }
    }

    /** The page under search changed what search reads: another budget or profile ends it; a new revision refreshes it. */
    fun placeChanged(next: SearchPlace, nextProfile: String) {
        val before = place
        place = next; profile = nextProfile
        val opened = openedFor ?: return
        if (opened.first != next.budgetId || opened.second != nextProfile) { if (shown) { shown = false; SearchPresence.open = false }; end(); return }
        if (opened.third != next.revision && (shown || returning)) refresh()
        else if (before.month != next.month && shown) refresh()
    }

    /** Amounts were hidden or shown: the context changes, and every reveal ends. */
    fun privacyChanged() { revealed.clear(); if (session != null && shown) refresh() }

    /** Local midnight passed with search open: the new day's context, and a reply asked for the day before is refused. */
    fun dayChanged() { if (session != null && shown && session?.context?.asOfDate != today().toString()) refresh() }

    /** The engine's id for the open budget, from the phone's own identity (App.kt: its library id); asked once per budget, as a session opens. */
    var engineId: () -> String? = { place.budgetId }
    private var engineIdFor: Pair<String, String?>? = null
    private fun engineBudget(): String? {
        val mine = place.budgetId ?: return null
        engineIdFor?.takeIf { it.first == mine }?.let { return it.second }
        return engineId().also { engineIdFor = mine to it }
    }

    fun context(): SearchContext = SearchContext(
        scene = "main", profile = profile, budget = engineBudget()?.let { BudgetIdentity(it, place.revision.orEmpty()) }, access = place.access,
        capabilities = SearchWire.CAPABILITIES, handlers = SearchRoutes.HANDLERS.map { HandlerInfo(it, titles[it]) }, language = language,
        hideAmounts = AmountPrivacy.hidden, viewMonth = place.month, asOfDate = today().toString(), page = place.page,
        pageAccount = place.account, pageCategory = place.category, dateFormat = place.dateFormat,
    )

    /** The window's own sources, read as a session opens: saved views, and its own attention groups. */
    var savedViews: () -> List<SavedViewSource> = { emptyList() }
    var attention: () -> ClientAttention? = { null }

    // Session ownership, callbacks and Compose state stay on the UI dispatcher. Only
    // the captured local reads and native operations run on the IO dispatcher.
    private suspend fun ensureSession(): SearchSession? = sessionLock.withLock {
        val life = lifetime
        val owner = Triple(place.budgetId, profile, place.revision)
        val existing = session
        if (existing != null && !sourcesDirty) return@withLock existing
        val loadViews = savedViews
        val loadAttention = attention
        val readId = engineId
        val budgetId = place.budgetId
        openedFor = owner
        val id = if (budgetId != null) withContext(io) { readId() } else null
        if (life != lifetime || owner != Triple(place.budgetId, profile, place.revision)) return@withLock null
        if (budgetId != null) engineIdFor = budgetId to id
        val next = context()
        val made = existing ?: SearchSession(service() ?: return@withLock null)
        try {
            withContext(io) {
                val views = runCatching { loadViews() }.getOrDefault(emptyList())
                val groups = runCatching { loadAttention() }.getOrNull()
                if (existing == null) made.open(next, views)
                if (existing != null || groups != null) made.sources(views, groups)
            }
            if (life != lifetime || owner != Triple(place.budgetId, profile, place.revision)) return@withLock null
            session = made
            sourcesDirty = false
            made
        } finally {
            if (existing == null && session !== made) withContext(io + NonCancellable) { made.close() }
        }
    }

    private fun refresh() {
        sourcesDirty = true
        val current = session
        if (current == null) {
            if (shown) search(immediately = true)
            return
        }
        val context = context()
        openedFor = Triple(place.budgetId, profile, place.revision)
        scope.launch {
            sessionLock.withLock {
                if (session === current) runCatching { withContext(io) { current.refresh(context) } }
            }
            if (session === current && shown) search(immediately = true)
        }
    }

    /** Runs the field's text in the scope: typed text settles a moment first; a stale reply never shows. */
    fun search(immediately: Boolean = false) {
        job?.cancel()
        groupJob?.cancel(); groupCursor = null
        job = scope.launch {
            if (!immediately) delay(120)
            loading = true
            val ask = text; val within = scopeChoice; val follow = link
            // While the budget's index is still being built the page says so, and asks again until
            // it's ready (about 30 s at most); Learn and Go to answer meanwhile.
            var waits = 0
            var retries = 0
            while (true) {
                val result = runCatching {
                    val open = ensureSession() ?: return@runCatching null
                    val current = context()
                    withContext(io) {
                        // A refresh that failed earlier left the session behind: brought up to date first.
                        val was = open.context
                        if (was?.asOfDate != current.asOfDate || was?.budget != current.budget || was?.access != current.access) open.refresh(current)
                        val (number, request) = open.next(ask, within, follow) ?: return@withContext null
                        open.query(number, request)
                    }
                }
                val failure = result.exceptionOrNull()
                if (failure is CancellationException) throw failure
                val code = failure?.serviceCode()
                if (retries < 2 && code == SearchWire.STALE_CONTEXT) {
                    // The budget moved on since the session's context: refreshed, its index kept.
                    sessionLock.withLock {
                        val open = session
                        if (open != null) runCatching { withContext(io) { open.refresh(context()) } }
                    }
                    retries++
                    continue
                }
                if (retries < 2 && code == SearchWire.NO_SESSION) {
                    sessionLock.withLock {
                        val old = session
                        session = null
                        openedFor = null
                        sourcesDirty = true
                        if (old != null) withContext(io + NonCancellable) { old.close() }
                    }
                    retries++
                    delay(BUILD_WAIT_MS)
                    continue
                }
                loading = false
                result.onSuccess { reply ->
                    if (reply != null) {
                        // Another question, or the budget's rows arriving after its build: the list starts at
                        // the top again (a keyed list would otherwise hold the row it showed first, the best
                        // match and the groups above it out of sight).
                        val question = Triple(ask, within, follow?.json?.toString())
                        if (question != shownQuestion || page?.source("budget") == SourceState.Loading) { shownQuestion = question; toTop = true }
                        page = reply; unavailable = false; groupRows = null; if (expanded != null) expand(expanded!!)
                    }
                    else if (session == null) unavailable = true
                }.onFailure {
                    unavailable = true
                    page = null
                }
                if (result.getOrNull()?.source("budget") != SourceState.Loading || ++waits > BUILD_WAITS) break
                delay(BUILD_WAIT_MS)
            }
        }
    }

    fun type(value: String) { text = value; link = null; related = null; expanded = null; groupRows = null; search() }
    fun choose(next: SearchScope) { if (next == scopeChoice) return; scopeChoice = next; expanded = null; groupRows = null; related = null; search(immediately = true) }

    /** A group's rows open in place: the group asked for by itself. */
    fun expand(kind: String, more: Boolean = false) {
        val cursor = if (more) groupCursor ?: return else null
        if (more && (expanded != kind || groupJob?.isActive == true)) return
        groupJob?.cancel()
        if (!more) { groupRows = null; groupCursor = null }
        expanded = kind
        val open = session ?: return
        val ask = text; val within = scopeChoice; val follow = link
        groupJob = scope.launch {
            val reply = withContext(io) {
                runCatching {
                    val (number, request) = open.next(ask, within, follow, group = kind, cursor = cursor, pageSize = 50) ?: return@runCatching null
                    open.query(number, request)
                }.getOrNull()
            } ?: return@launch
            if (session !== open || expanded != kind || ask != text || within != scopeChoice) return@launch
            val rows = reply.groups.firstOrNull { it.kind == kind } ?: return@launch
            groupRows = if (!more) rows else rows.copy(hits = (groupRows?.hits.orEmpty() + rows.hits).distinctBy { it.key })
            groupCursor = reply.nextCursor
        }
    }

    fun collapse() { groupJob?.cancel(); expanded = null; groupRows = null; groupCursor = null }

    /** A suggestion chosen: its words in the field. Never applied without the tap. */
    fun take(suggestion: Suggestion) {
        val phrase = suggestion.json.optString("text").ifEmpty { suggestion.phrase }
        val replaced = suggestion.json.optString("replaces")
        text = if (suggestion.kind == "correction" && replaced.isNotEmpty()) text.replace(replaced, phrase) else if (text.contains(phrase)) text else "$text $phrase".trim()
        search(immediately = true)
    }

    /** A related link: a destination, or a follow-up query run here. */
    fun follow(related: Related) {
        related.destination?.let { open(it); return }
        related.link?.let { link = it; this.related = null; search(immediately = true) }
    }

    /** Opens a row's destination once the engine says it's still valid; else says so and refreshes. */
    fun open(destination: SearchDestination) {
        val open = session ?: return
        scope.launch {
            val resolved = withContext(io) { runCatching { open.resolve(destination) }.getOrNull() }
            if (resolved == null || !resolved.valid) { notice = R.string.search_no_longer_there; search(immediately = true); return@launch }
            val route = SearchRoutes.route(resolved.destination ?: destination)
            when {
                route == null -> notice = R.string.search_no_longer_there
                route is SearchRoute.Confirm -> confirm = route.action
                else -> stepAside(route)
            }
        }
    }

    fun opened(request: RouteRequest) { if (route === request) route = null }

    /** Whether one figure (by [key]) was revealed while amounts are hidden; reveals end on close, background and budget switch. */
    fun revealedAt(key: String): Boolean = AmountPrivacy.hidden && revealed[key] == AmountPrivacy.epoch
    fun reveal(key: String) { revealed[key] = AmountPrivacy.epoch }

    /** The app is going behind another: the cover goes up first, whether or not amounts are hidden. */
    fun leave() {
        if (!shown && !returning && session == null) return
        covered = true
        background.leave()
        revealed.clear()
        // Kept in memory a minute at most: then the session and everything it showed go, even still in the background.
        expiry?.cancel()
        expiry = scope.launch { delay(SearchBackground.LIMIT_MS + 1); if (covered) { if (shown) { shown = false; SearchPresence.open = false }; end() } }
    }
    private var expiry: Job? = null

    /** Back in front: expired after a minute away; else the identity is checked and results refreshed before the cover comes off. */
    fun resume(budgetId: String?, nextProfile: String) {
        expiry?.cancel(); expiry = null
        if (!covered) return
        val expired = background.back()
        val opened = openedFor
        if (expired || opened != null && (opened.first != budgetId || opened.second != nextProfile)) {
            if (shown) { shown = false; SearchPresence.open = false }
            end(); return
        }
        val current = session
        if (current == null) { covered = false; background.uncover(); return }
        val life = lifetime
        scope.launch {
            sessionLock.withLock {
                if (life != lifetime || session !== current || !covered) return@withLock
                val next = context()
                sourcesDirty = true
                runCatching { withContext(io) { current.refresh(next) } }
            }
            if (life != lifetime || !covered || expiry != null) return@launch
            if (shown) search(immediately = true)
            covered = false
            background.uncover()
        }
    }
}

/**
 * The magnifier: "Search UrBudget" on Welcome, beside the budget library, a 48 dp target. The page
 * bars have none (Request 70): with a budget open, search is More's field ([SearchUrBudgetField]).
 */
@Composable
internal fun SearchLauncher(modifier: Modifier = Modifier) {
    val search = LocalSearch.current ?: return
    val label = stringResource(R.string.search_open)
    Box(modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = label) { search.show() }, contentAlignment = Alignment.Center) {
        Box(Modifier.size(42.dp).clip(CircleShape).background(ur.surface), contentAlignment = Alignment.Center) {
            Icon(Icons.Outlined.Search, label, Modifier.size(21.dp), tint = ur.text)
        }
    }
}

/**
 * Search UrBudget at the top of More (Request 70): it looks like the app's search fields and a tap
 * opens search's window, where the typing is. A 48 dp target, read as a button.
 */
@Composable
internal fun SearchUrBudgetField(modifier: Modifier = Modifier) {
    val search = LocalSearch.current ?: return
    val label = stringResource(R.string.search_open)
    Row(modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(12.dp)).background(searchFieldFill())
        .clickable(role = Role.Button, onClickLabel = label) { search.show() }.padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Icon(Icons.Outlined.Search, null, Modifier.size(20.dp), tint = ur.muted)
        Spacer(Modifier.width(8.dp))
        Text(label, color = ur.muted, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** A page's own search field's way out: its words, and only its words, to search everything (or Learn). */
@Composable
internal fun SearchEverywhereButton(text: String, scope: SearchScope = SearchScope.All, label: Int = R.string.search_all_of_urbudget) {
    val search = LocalSearch.current ?: return
    TextButton({ search.show(text, scope) }) {
        Icon(Icons.Outlined.Search, null, Modifier.size(18.dp), tint = ur.accent)
        Spacer(Modifier.width(6.dp))
        Text(stringResource(label), color = ur.accent)
    }
}

/**
 * Search's window, above Welcome, the pages and any sheet or dialog (a window of its own, made
 * last). It covers itself before the app goes behind another and keeps its state at most a minute.
 */
@Composable
internal fun SearchHost(search: SearchController, budgetId: String?, profile: String) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val latest = rememberUpdatedStateOf(budgetId to profile)
    DisposableEffect(lifecycle, search) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_PAUSE -> search.leave()
                Lifecycle.Event.ON_RESUME -> search.resume(latest.value.first, latest.value.second)
                else -> Unit
            }
        }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
    LaunchedEffect(search) {
        var seen = SearchKeys.requests.value
        SearchKeys.requests.collect { count -> if (count != seen) { seen = count; if (!search.shown && !SearchGuards.holding) search.show() } }
    }
    val hidden = AmountPrivacy.hidden
    LaunchedEffect(hidden) { search.privacyChanged() }
    // Open across local midnight: the new day's figures (due this week, today's spending), not the day it opened on.
    LaunchedEffect(search.shown) {
        while (search.shown) {
            val now = java.time.LocalDateTime.now()
            delay(java.time.Duration.between(now, now.toLocalDate().plusDays(1).atStartOfDay()).toMillis() + 1_000)
            search.dayChanged()
        }
    }
    if (search.shown) SearchWindow(search)
    search.confirm?.let { action ->
        AlertDialog(onDismissRequest = { search.confirm = null },
            title = { Text(stringResource(if (action == "undo") R.string.search_confirm_undo else R.string.search_confirm_redo)) },
            confirmButton = { TextButton({ search.confirm = null; search.route = RouteRequest(-1, SearchRoute.Confirm(action)) }) {
                Text(stringResource(if (action == "undo") R.string.common_undo else R.string.common_redo)) } },
            dismissButton = { TextButton({ search.confirm = null }) { Text(stringResource(R.string.common_cancel)) } }, containerColor = ur.surface)
    }
}

@Composable
private fun <T> rememberUpdatedStateOf(value: T) = androidx.compose.runtime.rememberUpdatedState(value)

/** The window: the whole screen on a phone; on a large screen a bounded panel at the top, clear of the hinge and the assistant. */
@Composable
private fun SearchWindow(search: SearchController) {
    val dark = ur.dark
    val wide = wideWindow()
    val area = LocalAppArea.current
    val hinge = verticalHinge()
    val ltr = LocalLayoutDirection.current == LayoutDirection.Ltr
    val density = androidx.compose.ui.platform.LocalDensity.current
    Dialog({ search.close() }, DialogProperties(dismissOnBackPress = false, dismissOnClickOutside = false, usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        val view = LocalView.current
        val window = (view.parent as? DialogWindowProvider)?.window
        androidx.compose.runtime.SideEffect {
            window?.setDimAmount(0f)
            window?.setWindowAnimations(0)
            @Suppress("DEPRECATION") window?.setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
            window?.let { androidx.core.view.WindowCompat.getInsetsController(it, view).apply { isAppearanceLightStatusBars = !dark; isAppearanceLightNavigationBars = !dark } }
            if (window != null && area != null) {
                window.setLayout(with(density) { area.roundToPx() }, android.view.ViewGroup.LayoutParams.MATCH_PARENT)
                window.setGravity(android.view.Gravity.TOP or if (ltr) android.view.Gravity.LEFT else android.view.Gravity.RIGHT)
            }
        }
        val keyboard = LocalSoftwareKeyboardController.current
        val ime = androidx.compose.foundation.layout.WindowInsets.ime
        val imeShown = ime.getBottom(density) > 0
        BackHandler { search.back(imeShown) }
        // Escape from a keyboard is Back without the on-screen keyboard's step. A dialog stops taking it as
        // Back once the app answers Back through OnBackInvokedCallback (the manifest turns that on).
        Box(Modifier.onPreviewKeyEvent { event ->
            if (event.key != Key.Escape) false else { if (event.type == KeyEventType.KeyUp) search.back(false); true }
        }) {
            FollowLanguage {
                if (!wide || area != null) {
                    Box(Modifier.fillMaxSize().background(ur.bg).windowInsetsPadding(RailInsets)) { SearchScreen(search, keyboard) }
                } else {
                    // A panel over the page, on the start side of a hinge, a readable width.
                    val width = (hinge?.start ?: windowWidth()) - 32.dp
                    val closeLabel = stringResource(R.string.common_close)
                    Box(Modifier.fillMaxSize()) {
                        Box(Modifier.fillMaxSize().background(ur.scrim).clickable(null, null, onClickLabel = closeLabel) { search.close() }.semantics { contentDescription = closeLabel })
                        Box(Modifier.statusBarsPadding().padding(top = 12.dp, start = 16.dp).widthIn(max = minOf(width, 640.dp)).fillMaxWidth().fillMaxHeight(.86f)
                            .clip(RoundedCornerShape(22.dp)).background(ur.bg).holdsTaps()) {
                            SearchScreen(search, keyboard)
                        }
                    }
                }
                if (search.covered) Box(Modifier.fillMaxSize().background(ur.bg).clearAndSetSemantics { })
            }
        }
    }
}

@Composable
private fun SearchScreen(search: SearchController, keyboard: androidx.compose.ui.platform.SoftwareKeyboardController?) {
    val focus = remember { FocusRequester() }
    val configuration = LocalConfiguration.current
    val hardware = configuration.keyboard == Configuration.KEYBOARD_QWERTY && configuration.hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO
    LaunchedEffect(Unit) {
        // Focused on the first tap; the on-screen keyboard only when there's no keyboard attached.
        runCatching { focus.requestFocus() }
        if (hardware) keyboard?.hide() else keyboard?.show()
    }
    val listState = rememberLazyListState(search.list.index, search.list.offset)
    LaunchedEffect(listState) {
        androidx.compose.runtime.snapshotFlow { listState.firstVisibleItemIndex to listState.firstVisibleItemScrollOffset }
            .collect { (i, o) -> search.list.index = i; search.list.offset = o }
    }
    // A page for another question starts at the top, asked for before the list measures it: a keyed list
    // otherwise keeps the row it showed first, and what the new page puts above it is out of sight.
    if (search.toTop) SideEffect { listState.requestScrollToItem(0); search.toTop = false }
    Column(Modifier.fillMaxSize().imePadding()) {
        // The field at the top, with Close.
        Row(Modifier.fillMaxWidth().padding(start = 12.dp, end = 4.dp, top = 8.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.weight(1f).heightIn(min = 48.dp).clip(RoundedCornerShape(14.dp)).background(ur.surface).padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Outlined.Search, null, Modifier.size(20.dp), tint = ur.muted)
                Spacer(Modifier.width(8.dp))
                Box(Modifier.weight(1f)) {
                    if (search.text.isEmpty()) Text(stringResource(R.string.search_open), color = ur.muted, style = MaterialTheme.typography.bodyLarge, maxLines = 1)
                    // The field keeps its own cursor. A query it didn't type (search coming back from a result,
                    // opened on one, or cleared) puts the cursor at the end, so typing adds to the query.
                    var typed by remember { mutableStateOf(TextFieldValue(search.text, TextRange(search.text.length))) }
                    val field = if (typed.text == search.text) typed else TextFieldValue(search.text, TextRange(search.text.length))
                    BasicTextField(field, { next -> typed = next; if (next.text != search.text) search.type(next.text) }, Modifier.fillMaxWidth().focusRequester(focus),
                        singleLine = true, textStyle = MaterialTheme.typography.bodyLarge.copy(color = ur.text), cursorBrush = SolidColor(ur.accent),
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search), keyboardActions = KeyboardActions(onSearch = { keyboard?.hide() }))
                }
                if (search.text.isNotEmpty()) Icon(Icons.Outlined.Cancel, stringResource(R.string.search_clear),
                    Modifier.size(32.dp).clip(CircleShape).clickable(role = Role.Button) { search.type("") }.padding(6.dp), tint = ur.muted)
            }
            Box(Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = stringResource(R.string.search_close)) { keyboard?.hide(); search.close() },
                contentAlignment = Alignment.Center) { Icon(Icons.Outlined.Close, stringResource(R.string.search_close), tint = ur.text) }
        }
        ScopeRow(search)
        search.notice?.let { notice ->
            LaunchedEffect(notice) { delay(4000); search.notice = null }
            Text(stringResource(notice), Modifier.padding(horizontal = Gutter, vertical = 6.dp), color = ur.warning, style = MaterialTheme.typography.bodyMedium)
        }
        Results(search, listState)
    }
}

private val Scopes = listOf(SearchScope.All to R.string.search_scope_all, SearchScope.Transactions to R.string.search_scope_transactions,
    SearchScope.Budget to R.string.search_scope_budget, SearchScope.GoTo to R.string.search_scope_go_to, SearchScope.Learn to R.string.search_scope_learn)

@Composable
private fun ScopeRow(search: SearchController) {
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Scopes.forEach { (scope, label) ->
            if (search.place.budgetId == null && (scope == SearchScope.Transactions || scope == SearchScope.Budget)) return@forEach
            val chosen = search.scopeChoice == scope
            val text = stringResource(label)
            Box(Modifier.semantics { selected = chosen }) { FilterPill(text, chosen, { search.choose(scope) }) }
        }
    }
}

@Composable
private fun Results(search: SearchController, listState: LazyListState) {
    val page = search.page
    val currency = search.place.currency
    LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = PaddingValues(start = 12.dp, end = 12.dp, top = 4.dp, bottom = 32.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (search.unavailable) { item("unavailable") { StateLine(stringResource(R.string.search_unavailable)) }; return@LazyColumn }
        if (page == null) { item("loading") { StateLine(stringResource(if (search.text.isEmpty()) R.string.search_zero_title else R.string.search_loading)) }; return@LazyColumn }
        // What was understood, both ends of the period, and the suggestions beside it.
        page.interpretation.period?.let { period ->
            item("period") { Text(stringResource(R.string.search_period, Money.date(period.from), Money.date(period.to)), color = ur.muted, style = MaterialTheme.typography.bodySmall) }
        }
        if (page.suggestions.isNotEmpty()) item("suggestions") {
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                page.suggestions.forEach { s ->
                    val label = when (s.kind) {
                        "correction" -> stringResource(R.string.search_did_you_mean, s.json.optString("text"))
                        "period", "date" -> stringResource(R.string.search_use_period, s.phrase)
                        else -> stringResource(R.string.search_add_filter, s.phrase)
                    }
                    FilterPill(label, false, { search.take(s) })
                }
            }
        }
        // How the budget's own rows stand: never an all-clear from a partial or unavailable source.
        val budgetState = page.source("budget")
        when (budgetState) {
            SourceState.Loading -> item("budget-loading") { StateLine(stringResource(R.string.search_budget_loading)) }
            SourceState.Partial -> item("budget-partial") { StateLine(stringResource(R.string.search_budget_partial)) }
            SourceState.Unavailable -> if (search.place.budgetId != null) item("budget-unavailable") { StateLine(stringResource(R.string.search_budget_unavailable)) }
            else -> Unit
        }
        if (search.text.isEmpty() && page.best == null && page.groups.all { it.hits.isEmpty() }) {
            item("zero") {
                Column(Modifier.padding(vertical = 12.dp)) {
                    Text(stringResource(R.string.search_zero_title), color = ur.text, style = MaterialTheme.typography.titleMedium)
                    Text(stringResource(R.string.search_zero_hint), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
                }
            }
        }
        page.best?.let { best ->
            item("best") {
                Column {
                    Text(stringResource(R.string.search_best_match), Modifier.semantics { heading() }.padding(start = 4.dp, bottom = 6.dp), color = ur.muted, style = MaterialTheme.typography.labelLarge)
                    HitCard(search, best, currency, true)
                }
            }
        }
        page.groups.filter { it.hits.isNotEmpty() || it.state != SourceState.Complete }.forEach { group ->
            val open = search.expanded == group.kind
            val rows = if (open) (search.groupRows?.hits ?: group.hits) else group.hits.take(3)
            item("group:${group.kind}") {
                Text(stringResource(searchGroupTitle(group.kind)), Modifier.semantics { heading() }.padding(start = 4.dp, top = 6.dp), color = ur.muted, style = MaterialTheme.typography.labelLarge)
            }
            if (rows.isEmpty() && group.state != SourceState.Complete) item("group-state:${group.kind}") {
                StateLine(stringResource(if (group.state == SourceState.Loading) R.string.search_budget_loading else R.string.search_budget_partial))
            }
            items(rows, key = { "${group.kind}:${it.key}" }) { hit -> HitCard(search, hit, currency, false) }
            if (open && search.groupCursor != null) item("next:${group.kind}") {
                TextButton({ search.expand(group.kind, more = true) }) {
                    Text(stringResource(R.string.search_show_more), color = ur.accent)
                }
            }
            if (group.more || open) item("more:${group.kind}") {
                TextButton({ if (open) search.collapse() else search.expand(group.kind) }) {
                    Text(stringResource(if (open) R.string.search_show_fewer else R.string.search_show_more), color = ur.accent)
                }
            }
            group.seeAll?.let { all -> item("all:${group.kind}") {
                TextButton({ search.open(all) }) { Text(stringResource(R.string.search_see_all_transactions), color = ur.accent) }
            } }
        }
        val any = page.best != null || page.groups.any { it.hits.isNotEmpty() }
        if (!any && search.text.isNotEmpty() && !search.loading) {
            // No matches only from complete sources; otherwise the states above say what's missing.
            val complete = if (search.place.budgetId == null) listOf("app", "learn").all { page.source(it) == SourceState.Complete } else page.allComplete
            if (complete) item("none") { StateLine(stringResource(R.string.search_no_matches, search.text)) }
        }
    }
}

@Composable
private fun StateLine(text: String) {
    Text(text, Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 10.dp), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
}

private fun searchGroupTitle(kind: String) = when (kind) {
    "payees" -> R.string.search_group_payees; "transactions" -> R.string.search_group_transactions; "savedViews" -> R.string.search_group_saved_views
    "categories" -> R.string.search_group_categories; "accounts" -> R.string.search_group_accounts; "bills" -> R.string.search_group_bills
    "loans" -> R.string.search_group_loans; "holdings" -> R.string.search_group_holdings; "attention" -> R.string.search_group_attention
    "learn" -> R.string.search_group_learn; else -> R.string.search_group_go_to
}

private fun hitIcon(kind: String): ImageVector = when (kind) {
    "transaction", "moneyMove" -> Icons.AutoMirrored.Outlined.ReceiptLong
    "payee" -> Icons.Outlined.Person
    "savedView" -> Icons.Outlined.Bookmark
    "category", "subcategory", "group" -> Icons.Outlined.Category
    "account", "loan" -> Icons.Outlined.AccountBalance
    "schedule" -> Icons.Outlined.Event
    "holding" -> Icons.Outlined.Insights
    "attentionGroup" -> Icons.Outlined.NotificationImportant
    "lesson", "term", "tour", "formTour", "task" -> Icons.Outlined.School
    "answer", "choices" -> Icons.AutoMirrored.Outlined.HelpOutline
    else -> Icons.Outlined.Settings
}

/** A related link's words by its role: the places' own titles (SearchTitles) where it opens one. */
internal val RelatedTitles = mapOf(
    "spendingThisMonth" to R.string.search_related_spending_this_month, "howItAddsUp" to R.string.search_related_how_it_adds_up,
    "activity" to R.string.search_related_activity, "target" to R.string.search_related_target, "definition" to R.string.search_related_definition,
    "lesson" to R.string.search_related_lesson, "payeeHistory" to R.string.search_related_payee_history, "payeeRules" to R.string.search_related_payee_rules,
    "cardPayment" to R.string.search_related_card_payment, "scenario" to R.string.search_related_scenario, "recordPayment" to R.string.search_related_record_payment,
    "setUpPlan" to R.string.search_related_set_up_plan, "schedule" to R.string.search_related_schedule, "register" to R.string.search_related_register,
    "reimbursedBy" to R.string.search_related_reimbursed_by, "reimburses" to R.string.search_related_reimburses, "explainCategory" to R.string.search_related_explain_category,
    "moves" to R.string.search_related_moves, "payCard" to R.string.search_related_pay_card,
    // A category's snoozing and forecast treatment (window follow-up 1), as Go to titles them.
    "snooze" to R.string.target_snooze, "forecastTreatment" to R.string.forecast_treatment,
)

/**
 * A subject the engine names by id (`SubjectRef`), in this budget's words: categories and accounts
 * from the budget's own names, a payee or a holding by itself; null when the budget doesn't know it.
 */
internal fun subjectName(search: SearchController, subject: org.json.JSONObject?): String? {
    subject ?: return null
    val names = search.place.names
    fun id(key: String) = subject.optString(key).takeIf { it.isNotEmpty() }
    return when (subject.optString("kind")) {
        "category" -> id("categoryId")?.let(names::get)
        "subcategory" -> names["${id("categoryId")}/${id("subcategoryId")}"] ?: id("categoryId")?.let(names::get)
        "account", "loan" -> id("accountId")?.let(names::get)
        "payee" -> id("payee")
        "holding" -> id("symbol")
        "group" -> id("group")
        else -> null
    } ?: subject.optString("name").takeIf { it.isNotEmpty() }
}

/** A figure: masked while amounts are hidden (read as "Amount hidden"), shown on its own tap until search closes or the app goes away. */
@Composable
private fun Amount(search: SearchController, key: String, cents: Long, currency: String, available: Boolean = false) {
    val masked = AmountPrivacy.hidden && !search.revealedAt(key)
    val hiddenLabel = stringResource(R.string.privacy_amount_hidden)
    val show = stringResource(R.string.privacy_show_amounts)
    if (masked) Text(AmountPrivacy.MASK, Modifier.clip(RoundedCornerShape(6.dp)).clickable(role = Role.Button, onClickLabel = show) { search.reveal(key) }
        .clearAndSetSemantics { contentDescription = hiddenLabel; onClick(show) { search.reveal(key); true } }, color = ur.text, style = MaterialTheme.typography.bodyLarge.merge(Tabular))
    else {
        val (text, tone) = hitFigure(cents, currency, available)
        Text(text, color = when (tone) { FigureTone.Positive -> ur.positive; FigureTone.Negative -> ur.negative; FigureTone.Plain -> ur.text },
            style = MaterialTheme.typography.bodyLarge.merge(Tabular), maxLines = 1)
    }
}

internal enum class FigureTone { Plain, Positive, Negative }

/**
 * A result's figure and its colour: a transaction's amount signed, money in green; a category's
 * Available ([available]) as the budget writes it, with no sign, red below zero and plain otherwise.
 */
internal fun hitFigure(cents: Long, currency: String, available: Boolean): Pair<String, FigureTone> =
    if (available) Money.exact(cents, currency) to (if (cents < 0) FigureTone.Negative else FigureTone.Plain)
    else Money.exactSigned(cents, currency) to (if (cents < 0) FigureTone.Plain else FigureTone.Positive)

@Composable
private fun HitCard(search: SearchController, hit: SearchHit, currency: String, best: Boolean) {
    val open = hit.destination
    ListCard {
        Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).then(if (open != null) Modifier.clickable(role = Role.Button) { search.focusKey = hit.key; search.open(open) } else Modifier)
            .padding(horizontal = 14.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(34.dp).clip(CircleShape).background(ur.accentSoft), contentAlignment = Alignment.Center) { Icon(hitIcon(hit.kind), null, Modifier.size(18.dp), tint = ur.accent) }
            Spacer(Modifier.width(12.dp))
            val detail = subtitle(search, hit)
            // A transaction's amount, or else a category's Available, beside the name; at large text
            // under it, rather than squeezing the name to a word a line.
            val amount = hit.fields.amount.takeIf { hit.answer == null }
            val available = hit.fields.available.takeIf { hit.answer == null && amount == null }
            val measurer = androidx.compose.ui.text.rememberTextMeasurer()
            val titleStyle = MaterialTheme.typography.bodyLarge
            val detailStyle = MaterialTheme.typography.bodySmall
            BesideOrUnder(Modifier.weight(1f), gap = 8.dp, fits = { room ->
                measurer.keepsWords(Money.own(hit.title), titleStyle, room, 2) && (detail.isEmpty() || measurer.keepsWords(detail, detailStyle, room, 2))
            }, start = {
                Column {
                    hit.answer?.let { answer ->
                        val text = answerText(search, answer, hit, currency)
                        Text(text, Modifier.spokenAmounts(text), color = ur.text, style = if (best) MaterialTheme.typography.titleMedium else MaterialTheme.typography.bodyLarge)
                        if (AmountPrivacy.hidden && AmountPrivacy.MASK in text) {
                            // In line with the words above it.
                            TextButton(onClick = { search.reveal("${hit.key}:answer") }, contentPadding = PaddingValues(vertical = 8.dp)) {
                                Text(stringResource(R.string.privacy_show_amounts))
                            }
                        }
                        if (answer.partial) Text(stringResource(R.string.search_answer_partial), color = ur.warning, style = MaterialTheme.typography.bodySmall)
                    } ?: Text(Money.own(hit.title), color = ur.text, style = titleStyle, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    if (detail.isNotEmpty()) Text(detail, color = ur.muted, style = detailStyle, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
            }) {
                amount?.let { Amount(search, "${hit.key}:amount", it, currency) }
                    ?: available?.let { Amount(search, "${hit.key}:available", it, currency, available = true) }
            }
        }
        // Choices: never applied without a tap on one. The tap asks the question about that one
        // (its `answer` link); a choice without one opens its record.
        if (hit.choices.isNotEmpty()) {
            Text(stringResource(R.string.search_choose_one), Modifier.padding(start = 60.dp, bottom = 4.dp), color = ur.muted, style = MaterialTheme.typography.labelMedium)
            hit.choices.forEach { choice ->
                val asks = choice.related.firstOrNull { it.role == "answer" && it.link != null }
                Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).then(asks?.let { r -> Modifier.clickable(role = Role.Button) { search.follow(r) } }
                    ?: choice.destination?.let { d -> Modifier.clickable(role = Role.Button) { search.open(d) } } ?: Modifier)
                    .padding(start = 60.dp, end = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(Money.own(choice.title), Modifier.weight(1f), color = ur.accent, style = MaterialTheme.typography.bodyMedium)
                    Icon(Icons.AutoMirrored.Outlined.ArrowForward, null, Modifier.size(16.dp), tint = ur.accent)
                }
            }
        }
        // Related: a separate control under the row, never the row's own tap.
        if (hit.related.isNotEmpty()) {
            val expanded = search.related == hit.key
            val label = stringResource(if (expanded) R.string.search_related_hide else R.string.search_related)
            // Its words say which way it goes (Related, Hide related), read the same by TalkBack.
            // Its words start at 60dp, under the title, the choices and the related rows (the button's own 12dp inside).
            TextButton({ search.related = if (expanded) null else hit.key }, Modifier.padding(start = 48.dp)) {
                Text(label, color = ur.accent)
            }
            if (expanded) Column(Modifier.padding(start = 60.dp, end = 14.dp, bottom = 8.dp)) {
                hit.related.forEach { r ->
                    val title = r.title ?: RelatedTitles[r.role]?.let { stringResource(it) }
                        ?: attentionText(r.role, hit.answer?.figure(r.role)?.count) ?: r.role
                    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Button) { search.follow(r) }, verticalAlignment = Alignment.CenterVertically) {
                        Text(Money.own(title), Modifier.weight(1f), color = ur.text, style = MaterialTheme.typography.bodyMedium)
                        Icon(Icons.AutoMirrored.Outlined.ArrowForward, null, Modifier.size(16.dp), tint = ur.muted)
                    }
                }
            }
        }
    }
}

/** The plural for each attention group (the engine's `AttentionKind`). */
private val AttentionPlurals = mapOf(
    "overspent" to R.plurals.search_attention_overspent, "underfunded" to R.plurals.search_attention_underfunded,
    "overdueBills" to R.plurals.search_attention_overdue_bills, "needsCategory" to R.plurals.search_attention_needs_category,
    "unapproved" to R.plurals.search_attention_unapproved, "flagged" to R.plurals.search_attention_flagged,
    "loanRepairs" to R.plurals.search_attention_loan_repairs, "fundingReview" to R.plurals.search_attention_funding_review,
    "incompleteForecast" to R.plurals.search_attention_incomplete_forecast, "syncReview" to R.plurals.search_attention_sync_review,
    "importReview" to R.plurals.search_attention_import_review, "savedViewRepair" to R.plurals.search_attention_saved_view_repair,
    "bankMessages" to R.plurals.search_attention_bank_messages,
)

/** An attention group as words: its count from the figure, or "—" when the source couldn't tell. */
@Composable
private fun attentionText(kind: String, count: Int?): String? {
    val plural = AttentionPlurals[kind] ?: return null
    return if (count != null) countText(plural, count) else androidx.compose.ui.res.pluralStringResource(plural, 2, "—")
}

/** A row's second line: where it is (path, date, account), what matched, and whether it's hidden or closed. */
@Composable
private fun subtitle(search: SearchController, hit: SearchHit): String {
    val f = hit.fields
    val parts = ArrayList<String>()
    // Where it sits, without its own name, which is the row's title. A place under a category
    // ("Snooze a target" for Rent) is under the whole of the category's path. As on desktop.
    val path = if (hit.kind == "destination" && f.categoryId != null) f.path else f.path.dropLast(1)
    if (path.isNotEmpty()) parts += path.joinToString(" › ")
    f.date?.let { parts += Money.date(it) }
    f.accountId?.let { id -> search.place.names[id]?.let { parts += it } }
    when {
        f.matched == "memo" && (AmountPrivacy.hidden || f.excerpt == null) -> parts += stringResource(R.string.search_matched_memo)
        f.excerpt != null && !AmountPrivacy.hidden -> parts += "“${f.excerpt}”"
    }
    if (f.inactive) parts += stringResource(R.string.search_inactive)
    return parts.joinToString(" · ")
}

/**
 * The sentence ids [answerText] words, with the figure roles each reads (the engine's answers.rs).
 * A sentence id not here would show only its row's title: the device check against the engine
 * (SearchEngineDeviceTest) fails on one, and on a role the engine no longer sends.
 */
internal val AnswerRoles: Map<String, List<String>> = mapOf(
    "spentAcross" to listOf("spent", "count"), "availableIn" to listOf("available"), "availableInParent" to listOf("available"),
    "balanceOf" to listOf("balance"), "howItAddsUp" to listOf("carried", "assigned", "activity", "available"), "payeeChoice" to listOf("today"),
    "refunds" to listOf("count"), "cardPayment" to listOf("available", "owed", "short"), "billsDue" to listOf("total"), "shortBills" to listOf("count"),
    "noShortBills" to emptyList(), "shortBillsUnknown" to emptyList(), "linkedEntry" to listOf("due"), "noLinkedEntry" to listOf("due"),
    "loanPayoff" to listOf("payoff", "paymentsLeft"), "planlessLoan" to emptyList(), "loanOwed" to listOf("totalRequired", "totalArrears", "totalExtra"),
    "extraPayment" to listOf("balance"), "holdingValue" to listOf("value"), "attention" to emptyList(), "nothingNeedsAttention" to emptyList(),
)

/** An answer's sentence, worded here from its id and figures; amounts masked while hidden (the sentence's own figure revealed with it). */
@Composable
private fun answerText(search: SearchController, answer: Answer, hit: SearchHit, currency: String): String {
    val key = "${hit.key}:answer"
    fun money(cents: Long?): String = cents?.let { if (AmountPrivacy.hidden && !search.revealedAt(key)) AmountPrivacy.MASK else Money.exact(it, currency) } ?: ""
    val subject = subjectName(search, answer.subject) ?: hit.title
    val count = { role: String -> answer.figure(role)?.count ?: answer.figures.firstNotNullOfOrNull { it.count } ?: 0 }
    fun period(): Pair<String, String> = (answer.period?.from?.let(Money::date).orEmpty()) to (answer.period?.to?.let(Money::date).orEmpty())
    return when (answer.summary) {
        "spentAcross" -> countText(R.plurals.search_answer_spent_across, count("count"), money(answer.figure("spent")?.amount))
        "availableIn", "availableInParent" -> stringResource(R.string.search_answer_available_in, money(answer.figure("available")?.amount),
            if (answer.summary == "availableIn") answer.period?.from?.take(7)?.let(::monthName) ?: subject else subject)
        "balanceOf" -> stringResource(R.string.search_answer_balance_of, subject, money(answer.figure("balance")?.amount))
        "payeeChoice" -> {
            val today = answer.figure("today")
            val gets = subjectName(search, today?.subject).orEmpty()
            val head = when (today?.detail) {
                "savedDefault" -> stringResource(R.string.search_answer_payee_default, subject, gets)
                "history" -> stringResource(R.string.search_answer_payee_history, subject, gets)
                else -> stringResource(R.string.search_answer_payee_none, subject)
            }
            val saved = answer.figures.filter { it.role == "saved" }.mapNotNull { subjectName(search, it.subject) }.distinct()
            if (saved.isEmpty()) head else head + " " + stringResource(R.string.search_answer_payee_saved_in, app.urbudget.nativeapp.Words.list(saved))
        }
        "refunds" -> countText(R.plurals.search_answer_refunds, count("count"))
        "billsDue" -> countText(R.plurals.search_answer_bills_due, count("total"), answer.period?.let { "${Money.date(it.from)} – ${Money.date(it.to)}" }.orEmpty())
        "shortBills" -> countText(R.plurals.search_answer_short_bills, count("count"))
        "noShortBills" -> stringResource(R.string.search_answer_no_short_bills, period().first, period().second)
        "shortBillsUnknown" -> stringResource(R.string.search_answer_short_bills_unknown, period().first, period().second)
        "linkedEntry", "noLinkedEntry" -> stringResource(if (answer.summary == "linkedEntry") R.string.search_answer_linked_entry else R.string.search_answer_no_linked_entry,
            subject, answer.figures.firstNotNullOfOrNull { it.date }?.let(Money::date).orEmpty())
        "loanPayoff" -> countText(R.plurals.search_answer_loan_payoff, count("count"), answer.figures.firstNotNullOfOrNull { it.date }?.take(7)?.let(::monthLabel).orEmpty())
        "planlessLoan" -> stringResource(R.string.search_answer_planless_loan)
        "loanOwed" -> stringResource(R.string.search_answer_loan_owed, money(answer.figure("totalRequired")?.amount ?: 0), money(answer.figure("totalArrears")?.amount ?: 0), money(answer.figure("totalExtra")?.amount ?: 0))
        "extraPayment" -> answer.figure("regularMonthly")?.amount?.let { stringResource(R.string.search_answer_extra_payment, money(answer.figure("balance")?.amount ?: 0), money(it)) }
            ?: stringResource(R.string.search_answer_extra_payment_planless, money(answer.figure("balance")?.amount ?: 0))
        "howItAddsUp" -> stringResource(R.string.search_answer_how_it_adds_up, money(answer.figure("carried")?.amount ?: 0), money(answer.figure("assigned")?.amount ?: 0),
            money(answer.figure("activity")?.amount ?: 0), money(answer.figure("available")?.amount ?: 0))
        "cardPayment" -> (answer.figure("short")?.amount ?: 0).let { short ->
            if (short > 0) stringResource(R.string.search_answer_card_payment_short, money(answer.figure("available")?.amount ?: 0), money(answer.figure("owed")?.amount ?: 0), money(short))
            else stringResource(R.string.search_answer_card_payment, money(answer.figure("available")?.amount ?: 0), money(answer.figure("owed")?.amount ?: 0))
        }
        "nothingNeedsAttention" -> stringResource(R.string.search_answer_nothing_needs_attention)
        "holdingValue" -> stringResource(R.string.search_answer_holding_value, subject, money(answer.figure("value")?.amount), answer.figures.firstNotNullOfOrNull { it.date }?.let(Money::date).orEmpty())
        // One part per group, in the engine's order and with its counts: none is counted here.
        "attention" -> answer.figures.mapNotNull { attentionText(it.role, it.count) }.joinToString(" · ").ifEmpty { hit.title }
        else -> hit.title
    }
}
