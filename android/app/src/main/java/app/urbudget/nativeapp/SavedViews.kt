package app.urbudget.nativeapp

import android.content.Context
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flow
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.YearMonth
import java.util.UUID

/**
 * Saved transaction views (F07, Request 51): the register's filters, kept on this phone by name.
 *
 * They're device preferences, never budget data: opening, saving or deleting one changes neither the
 * budget nor anything waiting to sync. Each budget (its library id, [GuideMemory.budgetKey]) and
 * signed-in profile has its own list, so a view never shows in another budget, a Fresh Start or a
 * copy (each has a new id), or another profile. Trash keeps them, as the budget keeps its id; only
 * permanent removal forgets them ([forget], [forgetPurged]).
 *
 * A view keeps the rule, never what it matched: a date preset is its key (the desktop's: thisMonth,
 * lastMonth, last3, last6, last12, ytd, lastYear, all, custom), worked out again on opening, on
 * coming back to the app and as the month turns; a custom range keeps its days. Accounts and
 * categories are kept by id. A missing account, category or subcategory, or a filter this version
 * can't read, asks for repair before the view lists more than it did ([problems]).
 */
object SavedViews {
    const val VERSION = 1
    /**
     * The schema a view is written as (Request 57, register contract section 4): the register's query
     * as the shared matcher reads it (`query`), its account and its order (`{key, desc}`). Schema 1
     * views are read as they are and converted in memory, never rewritten as schema 2 until edited.
     */
    const val SCHEMA = 2
    /** The schemas this version reads; any other is listed as saved by a newer UrBudget, with no repair. */
    val SCHEMAS = setOf(1, 2)
    val PRESETS = listOf("thisMonth", "lastMonth", "last3", "last6", "last12", "ytd", "lastYear", "all", "custom")
    private val STATUSES = setOf("", "uncleared", "cleared", "reconciled", "notReconciled", "approval")
    private val ORDERS = setOf("newest", "oldest", "amount", "payee")
    private const val NEEDS_CATEGORY = "__none"
    private const val UNASSIGNED = "__rta"

    /** Where a list is kept: a key per profile and budget. */
    interface Store {
        fun get(key: String): String?
        fun put(key: String, value: String?)
        fun keys(): Set<String>
    }

    /** The phone's own: a preferences file of its own, so nothing else's keys are touched. */
    class PreferenceStore(context: Context) : Store {
        private val preferences = context.getSharedPreferences("saved-views", Context.MODE_PRIVATE)
        override fun get(key: String): String? = preferences.getString(key, null)
        override fun put(key: String, value: String?) { preferences.edit().apply { if (value == null) remove(key) else putString(key, value) }.apply() }
        override fun keys(): Set<String> = preferences.all.keys
    }

    /** Which list: the open budget's, for the signed-in profile. */
    data class Scope(val profile: String, val budget: String) {
        val key get() = "$profile:$budget"
    }

    /** The register's filters, as a view keeps and gives them back. Amounts are in minor units. */
    data class State(
        val account: String = "",
        val search: String = "",
        val status: String = "",
        val flag: String = "",
        val category: String = "",
        val preset: String = "all",
        val from: String = "",
        val through: String = "",
        val minimum: Long? = null,
        val maximum: Long? = null,
        val order: String = "newest",
        /** Which of [category]'s lines (SubcategoryChoice): all of them, the plain ones, or one child's. */
        val subcategory: String = "",
        /**
         * A schema 2 view's chips this register has no filter of its own for (a payee chip, a strict
         * amount bound, a second category), as a JSON array: sent with every query and written back
         * as they were. Empty for none.
         */
        val terms: String = "",
        /** A schema 2 view's order when it is one the phone doesn't sort by (the desktop's columns): written back unchanged. */
        val orderAs: String = "",
    ) {
        /** The carried chips as JSON. */
        fun carried(): JSONArray = if (terms.isEmpty()) JSONArray() else runCatching { JSONArray(terms) }.getOrDefault(JSONArray())
    }

    /**
     * A saved view. [raw] is its object's text as the list keeps it, for a view read from the store
     * and not changed since: written back as it is, byte for byte (a schema 1 view an earlier build
     * wrote, a newer schema's), whatever else in the list changes.
     */
    data class View(val id: String, val name: String, val json: JSONObject, val raw: String? = null)

    enum class Problem { ACCOUNT, CATEGORY, SUBCATEGORY, UNREADABLE, NEWER }

    /**
     * Whether a newer UrBudget wrote [view], listed as such with no repair and written back as found:
     * a schema this version doesn't know, or a query with keys it doesn't know at any level (a later
     * build's query fields: the shared matcher refuses them, so such a view is never sent to it).
     */
    fun newer(view: View): Boolean {
        val json = view.json
        if (json.optInt("schema", 1) !in SCHEMAS) return true
        val query = when {
            json.optInt("schema") == SCHEMA -> json.optJSONObject("query")
            // The desktop's schema 1: its chips are sent as kept; its text and dates are read into a query of this version's own.
            chips1(json) -> JSONObject().put("terms", json.getJSONObject("predicates").getJSONArray("terms"))
            else -> null
        } ?: return false
        return !RegisterQueries.known(query)
    }

    /** FNV-1a, 64 bits, as hex: the same as the desktop's and the iPhone's, and no email in a key. */
    fun fnv1a64(text: String): String {
        var hash = -0x340d631b7bdddcdbL // 0xcbf29ce484222325
        for (byte in text.toByteArray(Charsets.UTF_8)) {
            hash = hash xor (byte.toLong() and 0xff)
            hash *= 0x100000001b3L
        }
        return java.lang.Long.toUnsignedString(hash, 16).padStart(16, '0')
    }
    fun profileKey(email: String?): String {
        val normalized = email.orEmpty().trim().lowercase()
        return if (normalized.isEmpty()) "local" else "p${fnv1a64(normalized)}"
    }
    /** The signed-in profile from the engine's sync status, or null while it isn't known. */
    fun profileOf(status: JSONObject?): String? = status?.let { profileKey(if (it.isNull("email")) null else it.optString("email")) }

    fun relative(preset: String) = preset in PRESETS && preset != "custom" && preset != "all"

    /** Today's date, again whenever it changes (checked each minute while collected): what moves a preset on. */
    fun days(clock: () -> LocalDate = LocalDate::now): Flow<LocalDate> = flow {
        while (true) {
            emit(clock())
            delay(60_000)
        }
    }.distinctUntilChanged()

    /** The days a preset covers on [today] (rolling months include this one; year to date to this month's end, as the desktop's). */
    fun range(preset: String, today: LocalDate = LocalDate.now()): Pair<String, String> {
        val now = YearMonth.from(today)
        fun months(back: Long) = now.minusMonths(back).atDay(1).toString() to now.atEndOfMonth().toString()
        return when (preset) {
            "thisMonth" -> months(0)
            "lastMonth" -> now.minusMonths(1).let { it.atDay(1).toString() to it.atEndOfMonth().toString() }
            "last3" -> months(2)
            "last6" -> months(5)
            "last12" -> months(11)
            "ytd" -> now.withMonth(1).atDay(1).toString() to now.atEndOfMonth().toString()
            "lastYear" -> YearMonth.of(now.year - 1, 1).atDay(1).toString() to YearMonth.of(now.year - 1, 12).atEndOfMonth().toString()
            else -> "" to ""
        }
    }

    fun load(store: Store, scope: Scope): List<View> {
        val text = store.get(scope.key) ?: return emptyList()
        val stored = runCatching { JSONObject(text) }.getOrNull() ?: return emptyList()
        if (stored.optInt("version") != VERSION) return emptyList()
        val views = stored.optJSONArray("views") ?: return emptyList()
        // Each view's text as stored, so one this version doesn't change goes back as it came.
        val raws = JsonSpans.items(text, "views")?.takeIf { it.size == views.length() }
        return (0 until views.length()).mapNotNull { i ->
            val json = views.optJSONObject(i) ?: return@mapNotNull null
            val id = json.optString("id").takeIf { it.isNotEmpty() && !json.isNull("id") } ?: return@mapNotNull null
            View(id, json.optString("name"), json, raws?.get(i))
        }
    }
    /** Whether this version may write the list: one a newer version wrote is left as it is. */
    fun writable(store: Store, scope: Scope) = read(store, scope)?.let { it.optInt("version") == VERSION } ?: true
    private fun read(store: Store, scope: Scope): JSONObject? = store.get(scope.key)?.let { runCatching { JSONObject(it) }.getOrNull() }
    /** The list as the contract's bytes: a view read and not changed as it was stored, any other sorted and compact. */
    private fun write(store: Store, scope: Scope, views: List<View>) {
        if (!writable(store, scope)) return
        store.put(scope.key, if (views.isEmpty()) null else
            views.joinToString(",", "{\"version\":$VERSION,\"views\":[", "]}") { it.raw ?: CanonicalJson.write(it.json) })
    }

    /**
     * The view of [state], as schema 2: a preset as its key, never as the days it covers now. [old] is
     * the view it replaces, whose fields this version doesn't know are kept as found, at every level.
     */
    fun viewOf(scope: Scope, name: String, state: State, id: String = "v-${UUID.randomUUID()}", old: JSONObject? = null, names: Map<String, String> = emptyMap()): View {
        val json = JSONObject().put("id", id).put("name", name.trim()).put("schema", SCHEMA).put("budget", scope.budget)
            .put("account", state.account).put("query", RegisterQueries.saved(state, names)).put("order", orderOf(state))
        val merged = if (old != null && old.optInt("schema") == SCHEMA) RegisterQueries.keepUnknown(old, json) else json
        return View(id, name.trim(), merged)
    }

    /** The phone's orders as the contract keeps them; one it doesn't sort by goes back as it came. */
    private fun orderOf(state: State): JSONObject {
        if (state.order == "newest" && state.orderAs.isNotEmpty()) runCatching { return JSONObject(state.orderAs) }
        return when (state.order) {
            "oldest" -> JSONObject().put("key", "date").put("desc", false)
            "amount" -> JSONObject().put("key", "amount").put("desc", false)
            "payee" -> JSONObject().put("key", "payee").put("desc", false)
            else -> JSONObject().put("key", "date").put("desc", true)
        }
    }

    /** A schema 2 order as the phone's: newest first for one it doesn't sort by. */
    private fun orderFrom(order: JSONObject?): Pair<String, String> {
        val key = order?.optString("key").orEmpty()
        val desc = order?.optBoolean("desc", false) ?: true
        return when {
            key == "date" && desc -> "newest" to ""
            key == "date" -> "oldest" to ""
            key == "amount" && !desc -> "amount" to ""
            key == "payee" && !desc -> "payee" to ""
            order == null -> "newest" to ""
            else -> "newest" to CanonicalJson.write(order)
        }
    }

    fun save(store: Store, scope: Scope, name: String, state: State, names: Map<String, String> = emptyMap(), id: String = "v-${UUID.randomUUID()}"): View {
        val view = viewOf(scope, name, state, id, names = names)
        write(store, scope, load(store, scope) + view)
        return view
    }
    /** Writes [state] over a view: as schema 2, whatever it was, keeping what a schema 2 view had that this version doesn't know. */
    fun update(store: Store, scope: Scope, id: String, state: State, names: Map<String, String> = emptyMap()): View? {
        val views = load(store, scope)
        val old = views.firstOrNull { it.id == id } ?: return null
        if (newer(old)) return null
        val view = viewOf(scope, old.name, state, id, old.json, names)
        write(store, scope, views.map { if (it.id == id) view else it })
        return view
    }
    /** Renames a view, writing it as schema 2 (contract section 4); a newer schema's is left as it is. */
    fun rename(store: Store, scope: Scope, id: String, name: String, names: Map<String, String> = emptyMap()) =
        write(store, scope, load(store, scope).map { if (it.id == id && !newer(it)) renamed(it, name.trim(), scope, names) else it })

    private fun renamed(view: View, name: String, scope: Scope, names: Map<String, String>): View {
        val json = view.json
        if (json.optInt("schema") == SCHEMA) return View(view.id, name, JSONObject(json.toString()).put("name", name))
        // Schema 1 as schema 2: its query and order as it reads, and any field this version doesn't know as found.
        val out = JSONObject()
        json.keys().forEach { key -> if (key !in SCHEMA1_FIELDS) out.put(key, json.get(key)) }
        out.put("id", view.id).put("name", name).put("schema", SCHEMA).put("budget", json.optString("budget").ifEmpty { scope.budget })
            .put("account", json.optString("account")).put("query", queryOf(view, names = names)).put("order", orderOf(view))
        return View(view.id, name, out)
    }
    private val SCHEMA1_FIELDS = setOf("id", "name", "schema", "budget", "account", "dates", "predicates", "order", "category")

    /**
     * A schema 1 view the desktop wrote: its `predicates` are already the register's text and chips
     * (`{text, terms}`), and its order is `{key, desc}`. A phone's schema 1 view keeps its filters
     * as fields (`search`, `status`, `minimum`...) and its order as a word.
     */
    private fun chips1(json: JSONObject) = json.optInt("schema") == 1 && json.optJSONObject("predicates")?.opt("terms") is JSONArray

    /** Whether [json] keeps its filters as the register's query (schema 2, or the desktop's schema 1). */
    private fun asQuery(json: JSONObject) = json.optInt("schema") == SCHEMA || chips1(json)

    /** A schema 1 view's dates as the query keeps them: none for all dates. */
    private fun dates1(json: JSONObject): JSONObject? =
        json.optJSONObject("dates")?.takeIf { it.optString("preset", "all") != "all" }?.let { JSONObject(it.toString()) }

    /**
     * The view's query as the shared matcher reads it, in memory (contract section 4): schema 2's as
     * saved, a schema 1 view's converted with its inclusive bounds, preset, fixed dates and order
     * kept. Null for a schema this version doesn't know.
     */
    fun queryOf(view: View, today: LocalDate = LocalDate.now(), names: Map<String, String> = emptyMap()): JSONObject? {
        val json = view.json
        return when {
            newer(view) -> null
            json.optInt("schema") == SCHEMA -> json.optJSONObject("query")
            chips1(json) -> {
                val predicates = json.getJSONObject("predicates")
                JSONObject().put("text", predicates.opt("text") as? String ?: "")
                    .put("terms", JSONArray(predicates.getJSONArray("terms").toString()))
                    .apply { dates1(json)?.let { put("dates", it) } }
            }
            else -> RegisterQueries.saved(stateOf(view, today), names, named = names.isNotEmpty())
        }
    }

    /** The view's order as `{key, desc}`: schema 2's and the desktop's as saved, a phone's schema 1 word as the contract writes it. */
    fun orderOf(view: View): JSONObject =
        if (asQuery(view.json)) view.json.optJSONObject("order")?.let { JSONObject(it.toString()) } ?: orderOf(State())
        else orderOf(State(order = view.json.optString("order").takeIf { it in ORDERS } ?: "newest"))
    /** Deletes one view; what it returns puts it back where it was. */
    fun delete(store: Store, scope: Scope, id: String): () -> Unit {
        val views = load(store, scope)
        write(store, scope, views.filter { it.id != id })
        return {
            val now = load(store, scope)
            val index = views.indexOfFirst { it.id == id }
            if (index >= 0 && now.none { it.id == id }) write(store, scope, now.toMutableList().apply { add(minOf(index, size), views[index]) })
        }
    }
    /** Puts a repaired view in the place of the one it repairs. */
    fun replace(store: Store, scope: Scope, view: View) = write(store, scope, load(store, scope).map { if (it.id == view.id) view else it })

    private fun budgetOf(key: String) = key.substringAfter(':', "")
    /** Forgets a budget's views for every profile: it was removed for good. */
    fun forget(store: Store, budget: String) { store.keys().filter { budgetOf(it) == budget }.forEach { store.put(it, null) } }
    /** The key a library entry's views are kept under: its file's, as [GuideMemory.budgetKey] gives the open budget's. */
    fun keyOf(entry: JSONObject) = GuideMemory.budgetKey(entry.optString("path").ifEmpty { entry.optString("id") })
    /**
     * Forgets the views of budgets the library lists as purged (removed for good, here or on another
     * device). Trash keeps them, to come back with the budget on Restore.
     */
    fun forgetPurged(store: Store, entries: List<JSONObject>) {
        entries.filter { it.optString("lifecycle") == "purged" }.forEach { forget(store, keyOf(it)) }
    }

    /**
     * What stops [view] opening as saved in [budget]. Hidden categories, archived subcategories and
     * closed accounts with history are all still there, so they're no problem.
     */
    fun problems(view: View, budget: JSONObject): List<Problem> {
        val json = view.json
        if (newer(view)) return listOf(Problem.NEWER)
        if (json.optInt("schema") == 2) return problems2(json, budget)
        if (chips1(json)) {
            val dates = json.optJSONObject("dates")
            val text = json.getJSONObject("predicates").opt("text")
            if (dates == null || dates.optString("preset") !in PRESETS || text != null && text !is String) return listOf(Problem.UNREADABLE)
            return problems2(JSONObject().put("account", json.opt("account") ?: "").put("order", json.optJSONObject("order") ?: JSONObject())
                .put("query", queryOf(view)), budget)
        }
        val dates = json.optJSONObject("dates")
        val predicates = json.optJSONObject("predicates")
        if (json.optInt("schema") != 1 || dates == null || dates.optString("preset") !in PRESETS || predicates == null || json.optString("order") !in ORDERS) return listOf(Problem.UNREADABLE)
        val found = linkedSetOf<Problem>()
        if (predicates.optString("status") !in STATUSES || !amountReadable(predicates, "minimum") || !amountReadable(predicates, "maximum")) found += Problem.UNREADABLE
        val accounts = ids(budget, "accounts")
        val account = json.optString("account")
        if (account.isNotEmpty() && account !in accounts) found += Problem.ACCOUNT
        json.optJSONObject("category")?.let { category ->
            val id = category.optString("id")
            if (id != NEEDS_CATEGORY && id != UNASSIGNED && id !in ids(budget, "categories")) found += Problem.CATEGORY
            else if (category.has("subcategory")) {
                // The register narrows to plain lines or one child's; a child gone, or now another category's, asks first.
                val choice = choiceOf(category)
                when {
                    choice == null || id == NEEDS_CATEGORY || id == UNASSIGNED -> found += Problem.UNREADABLE
                    choice != SubcategoryChoice.PLAIN && SubcategoryIndex.of(budget).children(id).none { it.id == choice } -> found += Problem.SUBCATEGORY
                }
            }
        }
        return found.toList()
    }
    /** What stops a schema 2 view opening as saved: a chip or date rule this version can't read, an account, category or child gone. */
    private fun problems2(json: JSONObject, budget: JSONObject): List<Problem> {
        val query = json.optJSONObject("query")
        if (query == null || !RegisterQueries.readable(query) || json.opt("account") !is String || json.optJSONObject("order") == null) return listOf(Problem.UNREADABLE)
        val found = linkedSetOf<Problem>()
        val accounts = ids(budget, "accounts")
        val account = json.optString("account")
        if (account.isNotEmpty() && account !in accounts) found += Problem.ACCOUNT
        val categories = ids(budget, "categories")
        val terms = query.optJSONArray("terms") ?: JSONArray()
        for (i in 0 until terms.length()) {
            val term = terms.optJSONObject(i) ?: continue
            when (term.optString("field")) {
                "account" -> if (term.has("id") && term.optString("id") !in accounts) found += Problem.ACCOUNT
                "category" -> {
                    if (!term.has("id")) continue
                    val id = term.optString("id")
                    if (id != UNASSIGNED && id !in categories) found += Problem.CATEGORY
                    else if (term.has("subcategory")) {
                        val choice = choiceOf(term)
                        if (choice == null || id == UNASSIGNED) found += Problem.UNREADABLE
                        else if (choice != SubcategoryChoice.PLAIN && SubcategoryIndex.of(budget).children(id).none { it.id == choice }) found += Problem.SUBCATEGORY
                    }
                }
            }
        }
        return found.toList()
    }

    /** A saved selector as the register's choice: plain or a child's id; null for one this version can't read. */
    private fun choiceOf(category: JSONObject): String? {
        val selector = category.opt("subcategory") as? JSONObject ?: return null
        val keys = selector.keys().asSequence().toSet()
        return when (selector.opt("mode")) {
            "none" -> SubcategoryChoice.PLAIN.takeIf { keys == setOf("mode") }
            "id" -> (selector.opt("id") as? String)?.takeIf { keys == setOf("mode", "id") && it.isNotBlank() && it != SubcategoryChoice.PLAIN }
            else -> null
        }
    }
    private fun amountReadable(predicates: JSONObject, key: String) = !predicates.has(key) || predicates.isNull(key) || predicates.opt(key) is Number
    private fun ids(budget: JSONObject, key: String): Set<String> {
        val rows = budget.optJSONArray(key) ?: return emptySet()
        return (0 until rows.length()).mapNotNullTo(HashSet()) { rows.optJSONObject(it)?.optString("id") }
    }

    /** The view without what [problems] found: what opening it anyway lists. Never for a newer one's. */
    fun withoutProblems(view: View, budget: JSONObject): View {
        if (newer(view)) return view
        val state = stateOf(view, LocalDate.now(), lenient = true)
        val accounts = ids(budget, "accounts")
        val categories = ids(budget, "categories")
        // A category whose child doesn't fit goes with it, rather than list all of that category.
        val problems = problems(view, budget)
        val category = if (asQuery(view.json)) {
            state.category.takeIf { it == NEEDS_CATEGORY || it == UNASSIGNED || it in categories && Problem.SUBCATEGORY !in problems }.orEmpty()
        } else {
            val fits = problems.none { it == Problem.SUBCATEGORY } && (view.json.optJSONObject("category")?.let { !it.has("subcategory") || choiceOf(it) != null } ?: true)
            state.category.takeIf { it == NEEDS_CATEGORY || it == UNASSIGNED || it in categories && fits }.orEmpty()
        }
        // Carried chips naming an account or category that's gone go too, and a chip this version can't
        // read: the matcher would refuse the query that carried it.
        val carried = state.carried()
        val kept = JSONArray()
        for (i in 0 until carried.length()) {
            val term = carried.optJSONObject(i) ?: continue
            val gone = !RegisterQueries.readableTerm(term) || when (term.optString("field")) {
                "account" -> term.has("id") && term.optString("id") !in accounts
                "category" -> term.has("id") && term.optString("id").let { it != UNASSIGNED && it !in categories } ||
                    term.has("subcategory") && choiceOf(term).let { c -> c == null || c != SubcategoryChoice.PLAIN && SubcategoryIndex.of(budget).children(term.optString("id")).none { it.id == c } }
                else -> false
            }
            if (!gone) kept.put(term)
        }
        val repaired = state.copy(account = state.account.takeIf { it in accounts }.orEmpty(), category = category,
            subcategory = if (category.isEmpty() || category == NEEDS_CATEGORY || category == UNASSIGNED) "" else state.subcategory,
            terms = if (kept.length() == 0) "" else kept.toString())
        return viewOf(Scope("", view.json.optString("budget")), view.name, repaired, view.id, view.json)
    }

    /** The register's filters a view opens on, on [today]: a preset worked out again, a custom range as saved. */
    fun stateOf(view: View, today: LocalDate = LocalDate.now(), lenient: Boolean = false): State {
        val json = view.json
        if (asQuery(json)) {
            val state = RegisterQueries.stateOf(queryOf(view) ?: JSONObject(), json.optString("account"), today)
            val (order, orderAs) = orderFrom(json.optJSONObject("order"))
            return state.copy(order = order, orderAs = orderAs)
        }
        val dates = json.optJSONObject("dates") ?: JSONObject()
        val preset = dates.optString("preset").takeIf { it in PRESETS } ?: "all"
        val (from, through) = if (preset == "custom") dates.optString("from") to dates.optString("to") else range(preset, today)
        val predicates = json.optJSONObject("predicates") ?: JSONObject()
        fun amount(key: String) = if (predicates.opt(key) is Number) predicates.optLong(key) else null
        fun choice(value: String, allowed: Set<String>) = if (!lenient || value in allowed) value else ""
        return State(
            account = json.optString("account"),
            search = predicates.optString("search"),
            status = choice(predicates.optString("status"), STATUSES),
            flag = predicates.optString("flag"),
            category = json.optJSONObject("category")?.optString("id").orEmpty(),
            subcategory = json.optJSONObject("category")?.let(::choiceOf).orEmpty(),
            preset = preset,
            from = from,
            through = through,
            minimum = amount("minimum"),
            maximum = amount("maximum"),
            order = json.optString("order").takeIf { it in ORDERS } ?: "newest",
        )
    }

    /** Whether the register shows what [view] says (to offer Update when it doesn't). */
    fun shows(view: View, state: State, today: LocalDate = LocalDate.now()) = rule(stateOf(view, today)) == rule(state)
    /** What a state lists: its account, query and order as a view would keep them. */
    private fun rule(state: State) = CanonicalJson.write(JSONObject().put("account", state.account).put("query", RegisterQueries.saved(state, emptyMap(), named = false)).put("order", orderOf(state)))
    /** A view opened from another account's register, for that register to start on. */
    private var pending: Triple<String, String, Pair<String, State>>? = null
    fun hand(budget: String, account: String, id: String, state: State) { pending = Triple(budget, account, id to state) }
    fun take(budget: String, account: String): Pair<String, State>? =
        pending?.takeIf { it.first == budget && it.second == account }?.third.also { pending = null }

    /**
     * A view search chose that can't open as saved (a newer UrBudget's, or one with a problem): the
     * register opens on its views with what the views list says of it, as choosing it there does.
     */
    private var asking: Pair<String, String>? = null
    fun handAsking(budget: String, id: String) { asking = budget to id }
    fun takeAsking(budget: String): String? = asking?.takeIf { it.first == budget }?.second.also { asking = null }

    /** What search opens a chosen view as: its filters, or (newer, or with a problem) the views list's word on it. */
    fun opensAsSaved(view: View, budget: JSONObject) = !newer(view) && problems(view, budget).isEmpty()
}
