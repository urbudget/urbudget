package app.urbudget.nativeapp.search

import org.json.JSONArray
import org.json.JSONObject

/**
 * The engine's search calls through `NativeBridge.service` (`Runtime::dispatch`'s independent branch:
 * never behind the command queue). Tests and debug builds started with the search double give their
 * own ([SearchBackends.override]); a release build only ever has [NativeSearchService].
 */
fun interface SearchService {
    /** Calls [method] with [params]; returns the reply's result, or throws with the engine's message (its prefix intact). */
    fun call(method: String, params: JSONObject): Any?
}

/** The engine's own, through the services bridge (NativeServices.call). */
class NativeSearchService(private val call: (String, JSONObject) -> Any?) : SearchService {
    override fun call(method: String, params: JSONObject): Any? = call.invoke(method, params)
}

/**
 * Where search and the register get their engine: the native one, unless a test or a debug build
 * started with `--ez searchDouble true` put a stand-in here. Never set in a release build.
 */
object SearchBackends {
    @Volatile var override: SearchService? = null
    /** The open budget, for the debug build's stand-in only: set while [override] is, never read otherwise. */
    @Volatile var debugBudget: JSONObject? = null
}

/**
 * One window's search session (contract section 1): opens it, numbers each request, and keeps only
 * replies bound to the latest one — the same session, request number, context key and language
 * epoch. A newer request, a refresh or a language change makes every earlier reply stale, even after
 * switching back. Nothing it holds is written anywhere: it ends with [close], and the window's
 * private state with it.
 */
class SearchSession(private val service: SearchService) {
    /** The open session, its context key and language epoch, from the last open or refresh. */
    var opened: Opened? = null
        private set
    /** The context the session was opened or refreshed with. */
    var context: SearchContext? = null
        private set
    private var request = 0L
    /** The latest request's number; a page for any other is dropped. */
    val latest: Long get() = request

    @Synchronized
    fun open(context: SearchContext, savedViews: List<SavedViewSource> = emptyList(), expectedToken: String? = null): Opened {
        val params = JSONObject().put("contract", SearchWire.CONTRACT).put("context", context.json())
            .put("sources", JSONObject().put("savedViews", JSONArray(savedViews.map { it.json() })))
        expectedToken?.let { params.put("expectedToken", it) }
        val reply = SearchReplies.opened(service.call("search_open", params) as JSONObject)
        opened = reply; this.context = context
        return reply
    }

    /**
     * After an edit, undo, import or sync ([patch] relative to [baseToken]), a new day or month, a
     * language or privacy change: the session keeps its id, gets a new context key, and every reply
     * to an earlier request is refused.
     */
    @Synchronized
    fun refresh(context: SearchContext, patch: JSONObject? = null, baseToken: String? = null, expectedToken: String? = null): Opened {
        val session = opened?.session ?: return open(context, expectedToken = expectedToken)
        val params = JSONObject().put("session", session).put("context", context.json())
        patch?.let { params.put("patch", it) }
        baseToken?.let { params.put("baseToken", it) }
        expectedToken?.let { params.put("expectedToken", it) }
        val reply = SearchReplies.opened(service.call("search_refresh", params) as JSONObject)
        opened = reply; this.context = context
        request++ // whatever was asked before the refresh is stale now
        return reply
    }

    /** The next request's number and its JSON: strictly increasing within the session. */
    @Synchronized
    fun next(text: String, scope: SearchScope, link: QueryLink? = null, filters: JSONArray? = null, group: String? = null, cursor: String? = null, pageSize: Int? = null): Pair<Long, JSONObject>? {
        val session = opened?.session ?: return null
        val number = ++request
        val json = JSONObject().put("session", session).put("request", number).put("text", text).put("scope", scope.wire)
        link?.let { json.put("link", it.json) }
        if (filters != null && filters.length() > 0) json.put("filters", filters)
        group?.let { json.put("group", it) }
        cursor?.let { json.put("cursor", it) }
        pageSize?.let { json.put("pageSize", it) }
        return number to json
    }

    /** Runs a request made by [next]; a reply that isn't the latest's comes back null, never shown. */
    fun query(number: Long, request: JSONObject): SearchPage? {
        val context = context ?: return null
        val reply = try {
            service.call("search_query", JSONObject().put("context", context.json()).put("request", request)) as JSONObject
        } catch (stale: Exception) {
            if (stale.message.orEmpty().startsWith(SearchWire.STALE_REQUEST)) return null
            throw stale
        }
        return SearchReplies.page(reply).takeIf { accepts(it) && it.request == number }
    }

    /** Whether [page] is bound to the latest request: session, request, context key and language epoch all match, and nothing superseded it. */
    @Synchronized
    fun accepts(page: SearchPage): Boolean {
        val open = opened ?: return false
        return !page.superseded && page.contract == SearchWire.CONTRACT && page.session == open.session && page.request == request &&
            page.contextKey == open.contextKey && page.languageEpoch == open.languageEpoch
    }

    /** Revalidates a destination at selection: open it only when the reply says it's valid. */
    fun resolve(destination: SearchDestination): Resolved {
        val open = opened ?: return Resolved(false, destination, "stale")
        val context = context ?: return Resolved(false, destination, "stale")
        return SearchReplies.resolved(service.call("search_resolve", JSONObject().put("session", open.session).put("context", context.json()).put("destination", destination.json())) as JSONObject)
    }

    /**
     * The client's own sources: saved views by name and id (their predicates stay here), and the
     * attention groups only this client knows (Android's waiting bank messages), each with the
     * count its own source keeps. The budget's attention groups are the engine's, never counted here.
     */
    fun sources(savedViews: List<SavedViewSource>, attention: ClientAttention? = null) {
        val open = opened ?: return
        val sources = JSONObject().put("savedViews", JSONArray(savedViews.map { it.json() }))
        attention?.let { sources.put("attention", it.json()) }
        service.call("search_sources", JSONObject().put("session", open.session).put("sources", sources))
    }

    /** Releases the index and every private thing the session held. Safe to call twice. */
    @Synchronized
    fun close() {
        val open = opened ?: return
        opened = null; context = null; request++
        runCatching { service.call("search_close", JSONObject().put("session", open.session)) }
    }
}

/**
 * `ClientAttentionState` (contract section 1, `search_sources`): only this client's own groups. On
 * Android that's the bank messages waiting for review, opened by `bankMessages.pending` with the
 * [handle] given here and revalidated on opening.
 */
data class ClientAttention(val profileId: String, val budgetId: String, val sourceRevision: String, /** RFC 3339 instant. */ val asOf: String, val groups: List<Group>) {
    /** [availability]: complete, partial, unavailable or unsupported; [destination] a registered key (Rust's `ClientAttentionGroup`, which takes no other field). */
    data class Group(val kind: String, val availability: String, val count: Int?, val destination: String, val handle: String) {
        fun json(): JSONObject = JSONObject().put("kind", kind).put("availability", availability).put("destination", destination).put("handle", handle)
            .also { json -> count?.let { json.put("count", it) } }
    }
    fun json(): JSONObject = JSONObject().put("profileId", profileId).put("budgetId", budgetId).put("sourceRevision", sourceRevision).put("asOf", asOf)
        .put("groups", JSONArray(groups.map { it.json() }))
}

/** A saved view as search lists it: name, id, its account and whether it can't run as saved. */
data class SavedViewSource(val id: String, val name: String, val account: String, val broken: Boolean) {
    fun json(): JSONObject = JSONObject().put("id", id).put("name", name).put("account", account).put("broken", broken)
}

/**
 * How long a covered search lives behind another app (plan section 6, "App switching"): up to
 * [LIMIT_MS] in memory, then it expires. On coming back the cover stays until the identity is
 * checked and results are refreshed. [clock] is the device's monotonic clock.
 */
class SearchBackground(private val clock: () -> Long) {
    companion object { const val LIMIT_MS = 60_000L }
    private var leftAt: Long? = null
    /** Whether the cover is up: from leaving the front until a refresh on return. */
    var covered = false
        private set

    fun leave() { covered = true; if (leftAt == null) leftAt = clock() }

    /** Coming back: whether the session outlived its time (expire it) or may be refreshed and uncovered. */
    fun back(): Boolean {
        val left = leftAt ?: return false.also { covered = false }
        leftAt = null
        return clock() - left > LIMIT_MS
    }

    /** The identity was checked and the results refreshed: the cover can come off. */
    fun uncover() { covered = false; leftAt = null }
}

/**
 * The order Back takes inside search, and on return from a result (plan section 3, "From opening to
 * return"): the keyboard first, then an expanded group or Related list, then search itself. A result
 * opened from search comes back to the same query, scope, group, scroll and focus.
 */
object SearchBack {
    enum class Step { HideKeyboard, CollapseRelated, CollapseGroup, Close }

    fun step(keyboard: Boolean, relatedOpen: Boolean, groupOpen: Boolean): Step = when {
        keyboard -> Step.HideKeyboard
        relatedOpen -> Step.CollapseRelated
        groupOpen -> Step.CollapseGroup
        else -> Step.Close
    }
}

/**
 * What search keeps while a result is open, to come back to: in memory only, never a saved-state
 * bundle. [origin] is captured once, when search first opened from a screen; trips from results keep it.
 */
data class SearchReturn(val text: String, val scope: SearchScope, val group: String?, val firstVisible: Int, val offset: Int, val focusedKey: String?)
