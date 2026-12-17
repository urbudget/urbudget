package app.urbudget.nativeapp.search

import org.json.JSONArray
import org.json.JSONObject

/**
 * Search UrBudget's wire contract (Request 57), as Android reads and writes it: the engine's
 * `docs/plans/2026-12-17-search-review/contract.md`, version [CONTRACT]. Every key is camelCase and
 * the Rust types (`crates/urbudget-core/src/search/contract.rs`) are the source of truth. Amounts are
 * integer hundredths: the engine never formats money, and this side formats and masks it.
 *
 * Nothing here is kept on disk or in saved state: a session's text and ids live in memory only.
 */
object SearchWire {
    /** The contract version this build speaks; `search_open` sends it, and a page with another is refused. */
    const val CONTRACT = 2

    /** Capabilities this Android build has (`registry::CAPABILITIES`): no desktop updates, no AI connectors. */
    val CAPABILITIES = listOf("assistant", "cloudAccount", "billing", "bankSync", "ibkr", "widgets", "bankMessages")

    /** The error prefixes the engine returns, untranslated. */
    const val NO_SESSION = "SEARCH_NO_SESSION:"
    const val STALE_REQUEST = "SEARCH_STALE_REQUEST:"
    const val STALE_CONTEXT = "SEARCH_STALE_CONTEXT:"
    const val VERSION = "SEARCH_VERSION:"
    const val BAD_DESTINATION = "SEARCH_BAD_DESTINATION:"
}

/** Search's scopes (plan section 3, "Type"). [wire] is the contract's name. */
enum class SearchScope(val wire: String) { All("all"), Transactions("transactions"), Budget("budget"), GoTo("goTo"), Learn("learn");
    companion object { fun of(wire: String?) = values().firstOrNull { it.wire == wire } ?: All }
}

/** How a source stands for one request: loading, complete, partial or unavailable. */
enum class SourceState(val wire: String) { Loading("loading"), Complete("complete"), Partial("partial"), Unavailable("unavailable");
    companion object { fun of(wire: String?) = values().firstOrNull { it.wire == wire } ?: Complete }
}

/** The budget the session indexes: library id, committed save token, and a draft generation (phones send 0). */
data class BudgetIdentity(val id: String, val token: String) {
    fun json(): JSONObject = JSONObject().put("id", id).put("token", token).put("draftGeneration", 0)
}

/** A handler this client opens, with its own visible title in the UI language (absent: the catalog's). */
data class HandlerInfo(val key: String, val title: String? = null) {
    fun json(): JSONObject = JSONObject().put("key", key).apply { title?.let { put("title", it) } }
}

/**
 * Everything a search depends on besides its text (contract section 2). One session keeps one context
 * until it is refreshed: a new month, language, privacy setting or budget token is a refresh.
 */
data class SearchContext(
    val scene: String,
    val profile: String,
    val budget: BudgetIdentity?,
    /** `open`, `practice`, `updateRequired` or `noBudget`. */
    val access: String,
    val capabilities: List<String>,
    val handlers: List<HandlerInfo>,
    val language: String,
    val hideAmounts: Boolean,
    val viewMonth: String,
    val asOfDate: String,
    val page: String,
    val pageAccount: String? = null,
    val pageCategory: String? = null,
    val dateFormat: String? = null,
    val decimal: String? = null,
) {
    fun json(): JSONObject = JSONObject()
        .put("scene", scene)
        .put("profile", profile)
        .apply { budget?.let { put("budget", it.json()) } }
        .put("access", access)
        .put("platform", "android")
        .put("capabilities", JSONArray(capabilities))
        .put("handlers", JSONArray(handlers.map { it.json() }))
        .put("language", language)
        .put("formatting", JSONObject().apply { dateFormat?.let { put("dateFormat", it) }; decimal?.let { put("decimal", it) } })
        .put("privacy", JSONObject().put("hideAmounts", hideAmounts))
        .put("calculation", JSONObject().put("viewMonth", viewMonth).put("asOfMonth", asOfDate.take(7)).put("asOfDate", asOfDate))
        .put("page", JSONObject().put("page", page).apply { pageAccount?.let { put("accountId", it) }; pageCategory?.let { put("categoryId", it) } })

    /** Whether a reply's budget source may hold private rows: an open or practice budget only. */
    val privateRows: Boolean get() = access == "open" || access == "practice"
}

/** A follow-up that runs as a query (a category's Spending this month): sent back as the request's `link`. */
data class QueryLink(val json: JSONObject) {
    val intent: String get() = json.optString("intent")
}

/** A destination: a registered key and typed arguments. Never routed by a label, raw text or list position. */
data class SearchDestination(val key: String, val args: JSONObject) {
    fun json(): JSONObject = JSONObject().put("key", key).put("args", args)
    fun text(name: String): String? = if (args.has(name) && !args.isNull(name)) args.optString(name).takeIf { it.isNotEmpty() } else null
    fun list(name: String): List<String>? = args.optJSONArray(name)?.let { a -> (0 until a.length()).map { a.optString(it) } }
    /** `transactionIds` as the contract reads them: absent is no id restriction; present (even `[]`) is the whole membership. */
    val transactionIds: List<String>? get() = if (args.has("transactionIds")) list("transactionIds").orEmpty() else null
    val filters: JSONArray get() = args.optJSONArray("filters") ?: JSONArray()

    companion object {
        fun of(json: JSONObject?): SearchDestination? = json?.optString("key")?.takeIf { it.isNotEmpty() }?.let { SearchDestination(it, json.optJSONObject("args") ?: JSONObject()) }
    }
}

/** A link under a row: another destination or a follow-up query. [role] is a stable id the client titles. */
data class Related(val role: String, val destination: SearchDestination?, val link: QueryLink?, val title: String?)

/** One figure of an answer: a role and an amount in hundredths, or a count, a date, a subject. */
data class Figure(val role: String, val amount: Long?, val count: Int?, val date: String?, val subject: JSONObject?, val detail: String?)

/** A structured answer: a sentence id the client words, figures from the same read as its destination. */
data class Answer(val intent: String, val summary: String, val asOf: String, val figures: List<Figure>, val period: Period?,
                  val subject: JSONObject?, val transactions: List<String>, val partial: Boolean) {
    fun figure(role: String) = figures.firstOrNull { it.role == role }
}

/** A resolved period: inclusive local days, and its rule ("thisMonth", "fixed"...). */
data class Period(val from: String, val to: String, val rule: String, val wholeMonths: Boolean)

/** A matching line: its key within the revision, and its signed amount on the visible side. */
data class LineRef(val lineKey: String, val categoryId: String?, val amount: Long)

/** A row's display fields: ids and raw values; formatting and masking are this side's. */
data class HitFields(
    val date: String?, val accountId: String?, val categoryId: String?, val path: List<String>, val amount: Long?, val available: Long?,
    val month: String?, val count: Int?, val lines: List<LineRef>, val matched: String?, val excerpt: String?, val inactive: Boolean,
    val labels: Map<String, String>,
)

/** A row (contract section 3). */
data class SearchHit(
    val key: String, val kind: String, val reason: String, val title: String, val fields: HitFields, val answer: Answer?,
    val choices: List<SearchHit>, val destination: SearchDestination?, val related: List<Related>,
)

/** One group of rows, with its own source state; `seeAll` on Transactions is the temporary register view. */
data class SearchGroup(val kind: String, val hits: List<SearchHit>, val total: Int?, val more: Boolean, val state: SourceState, val seeAll: SearchDestination?)

/** A suggestion beside the results: never applied without a choice. */
data class Suggestion(val kind: String, val json: JSONObject) {
    val phrase: String get() = json.optString("phrase").ifEmpty { json.optString("text") }
}

/** What the engine understood: the intent, subject, period (both endpoints shown), chips and remaining words. */
data class Interpretation(val intent: String?, val period: Period?, val filters: JSONArray, val terms: List<String>, val catalogVersion: Int)

/** A page of results, bound to its session, request, context key and language epoch. */
data class SearchPage(
    val contract: Int, val session: String, val request: Long, val contextKey: String, val languageEpoch: Int,
    val interpretation: Interpretation, val best: SearchHit?, val groups: List<SearchGroup>, val sources: Map<String, SourceState>,
    val suggestions: List<Suggestion>, val nextCursor: String?, val superseded: Boolean,
) {
    /** The page's source states as the contract names them: never an all-clear from a partial or unavailable one. */
    fun source(name: String): SourceState? = sources[name]
    val allComplete: Boolean get() = sources.values.all { it == SourceState.Complete }
}

/** `search_open` and `search_refresh`'s reply. */
data class Opened(val session: String, val contextKey: String, val languageEpoch: Int, val budget: SourceState)

/** `search_resolve`'s reply: open only when [valid]. */
data class Resolved(val valid: Boolean, val destination: SearchDestination?, val reason: String?)

/** Reads the engine's replies. Unknown fields are ignored; missing optional ones are null or empty. */
object SearchReplies {
    fun opened(json: JSONObject) = Opened(json.getString("session"), json.optString("contextKey"), json.optInt("languageEpoch"), SourceState.of(json.optString("budget")))

    fun resolved(json: JSONObject) = Resolved(json.optBoolean("valid"), SearchDestination.of(json.optJSONObject("destination")), json.optString("reason").ifEmpty { null })

    fun page(json: JSONObject): SearchPage {
        val sources = LinkedHashMap<String, SourceState>()
        json.optJSONArray("sources")?.let { a -> for (i in 0 until a.length()) a.optJSONObject(i)?.let { s -> sources[s.optString("source")] = SourceState.of(s.optString("state")) } }
        val interpretation = json.optJSONObject("interpretation") ?: JSONObject()
        return SearchPage(
            contract = json.optInt("contract"), session = json.optString("session"), request = json.optLong("request"),
            contextKey = json.optString("contextKey"), languageEpoch = json.optInt("languageEpoch"),
            interpretation = Interpretation(interpretation.optString("intent").ifEmpty { null }, period(interpretation.optJSONObject("period")),
                interpretation.optJSONArray("filters") ?: JSONArray(), strings(interpretation.optJSONArray("terms")), interpretation.optInt("catalogVersion")),
            best = json.optJSONObject("best")?.let(::hit),
            groups = objects(json.optJSONArray("groups")).map { g ->
                SearchGroup(g.optString("kind"), objects(g.optJSONArray("hits")).map(::hit), if (g.has("total")) g.optInt("total") else null, g.optBoolean("more"),
                    SourceState.of(g.optString("state")), SearchDestination.of(g.optJSONObject("seeAll")))
            },
            sources = sources,
            suggestions = objects(json.optJSONArray("suggestions")).map { Suggestion(it.optString("kind"), it) },
            nextCursor = json.optString("nextCursor").ifEmpty { null },
            superseded = json.optBoolean("superseded"),
        )
    }

    fun hit(json: JSONObject): SearchHit {
        val fields = json.optJSONObject("fields") ?: JSONObject()
        val labels = fields.optJSONObject("labels")?.let { l -> l.keys().asSequence().associateWith { l.optString(it) } }.orEmpty()
        return SearchHit(
            key = json.optString("key"), kind = json.optString("kind"), reason = json.optString("reason"), title = json.optString("title"),
            fields = HitFields(text(fields, "date"), text(fields, "accountId"), text(fields, "categoryId"), strings(fields.optJSONArray("path")),
                long(fields, "amount"), long(fields, "available"), text(fields, "month"), if (fields.has("count")) fields.optInt("count") else null,
                objects(fields.optJSONArray("lines")).map { LineRef(it.optString("lineKey"), text(it, "categoryId"), it.optLong("amount")) },
                text(fields, "matched"), text(fields, "excerpt"), fields.optBoolean("inactive"), labels),
            answer = json.optJSONObject("answer")?.let(::answer),
            choices = objects(json.optJSONArray("choices")).map(::hit),
            destination = SearchDestination.of(json.optJSONObject("destination")),
            related = objects(json.optJSONArray("related")).map { r ->
                Related(r.optString("role"), SearchDestination.of(r.optJSONObject("destination")), r.optJSONObject("link")?.let(::QueryLink), text(r, "title"))
            },
        )
    }

    private fun answer(json: JSONObject) = Answer(
        intent = json.optString("intent"), summary = json.optString("summary"), asOf = json.optString("asOf"),
        figures = objects(json.optJSONArray("figures")).map { f ->
            Figure(f.optString("role"), long(f, "amount"), if (f.has("count")) f.optInt("count") else null, text(f, "date"), f.optJSONObject("subject"), text(f, "detail"))
        },
        period = period(json.optJSONObject("period")), subject = json.optJSONObject("subject"),
        transactions = strings(json.optJSONArray("transactions")), partial = json.optBoolean("partial"),
    )

    private fun period(json: JSONObject?) = json?.let { Period(it.optString("from"), it.optString("to"), it.optString("rule"), it.optBoolean("wholeMonths")) }
    private fun text(json: JSONObject, key: String) = if (json.has(key) && !json.isNull(key)) json.optString(key).ifEmpty { null } else null
    private fun long(json: JSONObject, key: String) = if (json.has(key) && !json.isNull(key)) json.optLong(key) else null
    private fun strings(array: JSONArray?) = (0 until (array?.length() ?: 0)).map { array!!.optString(it) }
    private fun objects(array: JSONArray?) = (0 until (array?.length() ?: 0)).mapNotNull { array!!.optJSONObject(it) }
}
