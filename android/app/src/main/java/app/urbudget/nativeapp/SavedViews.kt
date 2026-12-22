package app.urbudget.nativeapp

import android.content.Context
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flow
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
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
     * The schema a view is read and written as (Request 57, register contract section 4): the
     * register's query as the shared matcher reads it (`query`), its account and its order
     * (`{key, desc}`). A newer schema is listed as saved by a newer UrBudget, with no repair; an
     * older one (schema 1, written only by test builds on 17 Dec 2026) can't be read, and its
     * repair writes it as schema 2 with no filters.
     */
    const val SCHEMA = 2
    val PRESETS = listOf("thisMonth", "lastMonth", "last3", "last6", "last12", "ytd", "lastYear", "all", "custom")
    private const val NEEDS_CATEGORY = "__none"
    private const val UNASSIGNED = "__rta"
    /** The account chip for lines with no account: never gone. */
    private const val NO_ACCOUNT = "__no_account"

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
     * and not changed since: written back as it is, byte for byte (a newer schema's, one this version
     * can't read), whatever else in the list changes.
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
        val schema = schemaOf(json) ?: return false
        if (schema > SCHEMA) return true
        val query = (json.opt("query") as? JSONObject)?.takeIf { schema == SCHEMA.toLong() } ?: return false
        return !RegisterQueries.known(query)
    }
    /** A view's schema as the engine reads it: a whole number, or none ("2" and 2.5 are none). */
    private fun schemaOf(json: JSONObject): Long? = when (val schema = json.opt("schema")) {
        is Int -> schema.toLong()
        is Long -> schema
        else -> null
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

    /**
     * The days a preset covers on [today], as the engine works them out for every app ([DatePresets]).
     * All dates, a custom range and a preset not known have none of their own ("" to ""), and so
     * does every preset while the engine can't answer.
     */
    fun range(preset: String, today: LocalDate = LocalDate.now()): Pair<String, String> =
        if (!relative(preset)) "" to "" else runCatching { DatePresets.on(today)[preset] }.getOrNull() ?: ("" to "")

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
    /** Renames a view; a newer UrBudget's, or one of another schema, is left as it is. */
    fun rename(store: Store, scope: Scope, id: String, name: String) = write(store, scope, load(store, scope).map {
        if (it.id == id && it.json.optInt("schema") == SCHEMA && !newer(it)) View(it.id, name.trim(), JSONObject(it.json.toString()).put("name", name.trim())) else it
    })

    /** The view's query as the shared matcher reads it (contract section 4); null for one of another schema, or a newer UrBudget's. */
    fun queryOf(view: View): JSONObject? = view.json.takeIf { it.optInt("schema") == SCHEMA && !newer(view) }?.optJSONObject("query")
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
     * What stops [view] opening as saved in [budget], as the engine's `saved_view_problems` answers it
     * (search/views.rs; the iPhone asks the engine, this stays synchronous): [Problem.NEWER] or
     * [Problem.UNREADABLE] alone for a view that can't be read as a whole, else any of account,
     * category, subcategory and unreadable (a chip this version can't read), in that order. Hidden
     * categories, archived subcategories and closed accounts with history are all still there, so
     * they're no problem.
     */
    fun problems(view: View, budget: JSONObject): List<Problem> {
        val json = view.json
        if (newer(view)) return listOf(Problem.NEWER)
        // The schema, query, dates, order and account: a view whose envelope doesn't read is listed only.
        val query = json.opt("query") as? JSONObject
        val order = json.opt("order") as? JSONObject
        if (schemaOf(json) != SCHEMA.toLong() || query == null || !RegisterQueries.readable(query) || order == null || order.opt("key") !is String ||
            order.opt("desc") !is Boolean || json.has("account") && json.opt("account") !is String) return listOf(Problem.UNREADABLE)
        val found = sortedSetOf<Problem>()
        val accounts = ids(budget, "accounts")
        val account = json.optString("account")
        if (account.isNotEmpty() && account !in accounts) found += Problem.ACCOUNT
        val categories = ids(budget, "categories")
        val terms = query.getJSONArray("terms")
        for (i in 0 until terms.length()) chipProblem(terms.opt(i), budget, accounts, categories)?.let { found += it }
        return found.toList()
    }

    /**
     * What stops one chip opening as saved: one this version can't read, an account or category
     * that's gone (an empty id is no id; Unassigned and lines with no account are always there), or a
     * choice of lines naming no child of its category (archived ones count). A choice of lines needs
     * its category, and Unassigned has none.
     */
    private fun chipProblem(raw: Any?, budget: JSONObject, accounts: Set<String>, categories: Set<String>): Problem? {
        val term = raw as? JSONObject
        if (term == null || !RegisterQueries.readableTerm(term)) return Problem.UNREADABLE
        val id = (term.opt("id") as? String).orEmpty()
        return when (term.optString("field")) {
            "account" -> Problem.ACCOUNT.takeIf { id.isNotEmpty() && id != NO_ACCOUNT && id !in accounts }
            "category" -> {
                val selector = term.opt("subcategory") as? JSONObject
                when {
                    id.isNotEmpty() && id != UNASSIGNED && id !in categories -> Problem.CATEGORY
                    selector == null -> null
                    id.isEmpty() || id == UNASSIGNED -> Problem.UNREADABLE
                    selector.opt("mode") == "none" -> null
                    selector.getString("id").isBlank() -> Problem.UNREADABLE
                    else -> Problem.SUBCATEGORY.takeUnless { hasChild(budget, id, selector.getString("id")) }
                }
            }
            else -> null
        }
    }
    /** Whether [child] is one of [category]'s subcategories, archived ones included. */
    private fun hasChild(budget: JSONObject, category: String, child: String) =
        SubcategoryIndex.of(budget).list.any { it.id == child && it.categoryId == category }
    private fun ids(budget: JSONObject, key: String): Set<String> {
        val rows = budget.optJSONArray(key) ?: return emptySet()
        return (0 until rows.length()).mapNotNullTo(HashSet()) { rows.optJSONObject(it)?.optString("id") }
    }

    /** The view without what [problems] found: what opening it anyway lists. Never for a newer one's. */
    fun withoutProblems(view: View, budget: JSONObject): View {
        if (newer(view)) return view
        val state = stateOf(view, LocalDate.now())
        val accounts = ids(budget, "accounts")
        val categories = ids(budget, "categories")
        // A category whose child doesn't fit goes with it, rather than list all of that category; a
        // broken carried chip must not remove an unrelated primary filter.
        val child = state.subcategory
        val fits = child.isEmpty() || child == SubcategoryChoice.PLAIN || hasChild(budget, state.category, child)
        val category = state.category.takeIf { it == NEEDS_CATEGORY || it == UNASSIGNED || it in categories && fits }.orEmpty()
        // Carried chips with a problem go too (an account or category that's gone, a chip this version
        // can't read): the matcher would refuse the query that carried it.
        val carried = state.carried()
        val kept = JSONArray()
        for (i in 0 until carried.length()) {
            val term = carried.optJSONObject(i) ?: continue
            if (chipProblem(term, budget, accounts, categories) == null) kept.put(term)
        }
        val repaired = state.copy(account = state.account.takeIf { it in accounts }.orEmpty(), category = category,
            subcategory = if (category.isEmpty() || category == NEEDS_CATEGORY || category == UNASSIGNED) "" else state.subcategory,
            terms = if (kept.length() == 0) "" else kept.toString())
        return viewOf(Scope("", view.json.optString("budget")), view.name, repaired, view.id, view.json)
    }

    /**
     * The register's filters a view opens on, on [today]: a preset worked out again, a custom range
     * as saved. None for a view of another schema, which only its repair opens.
     */
    fun stateOf(view: View, today: LocalDate = LocalDate.now()): State {
        val json = view.json
        val state = RegisterQueries.stateOf(queryOf(view) ?: JSONObject(), json.optString("account"), today)
        val (order, orderAs) = orderFrom(json.optJSONObject("order"))
        return state.copy(order = order, orderAs = orderAs)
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

/**
 * The days each date preset covers on a day, as the engine works them out for every app
 * (`date_presets`, search/query.rs `presets`): this month, the last 3 months and the rest. The last
 * day asked is kept, as the register asks again whenever it draws.
 */
object DatePresets {
    /** `date_presets` for a day ("YYYY-MM-DD"). A test answers with a reply of its own. */
    @Volatile var ask: (String) -> JSONObject = { NativeServices.call("date_presets", JSONObject().put("today", it)) as JSONObject }
    @Volatile private var kept: Pair<String, Map<String, Pair<String, String>>>? = null

    /** Each preset's first and last day on [today], "" for an open end. */
    fun on(today: LocalDate): Map<String, Pair<String, String>> {
        val day = today.toString()
        kept?.takeIf { it.first == day }?.let { return it.second }
        return days(ask(day)).also { kept = day to it }
    }

    /** The reply's `presets` as `preset` to its days. */
    fun days(reply: JSONObject): Map<String, Pair<String, String>> {
        val presets = reply.optJSONArray("presets") ?: return emptyMap()
        fun JSONObject.end(key: String) = if (isNull(key)) "" else optString(key)
        return (0 until presets.length()).mapNotNull { presets.optJSONObject(it) }.associate { it.optString("preset") to (it.end("from") to it.end("to")) }
    }

    /** Forgets the kept day, so the next [on] asks again (a test's own [ask]). */
    fun forget() { kept = null }
}
