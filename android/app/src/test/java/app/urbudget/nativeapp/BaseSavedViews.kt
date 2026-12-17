package app.urbudget.nativeapp

// Test helper (Request 57): SavedViews.kt exactly as it was at de282f1f, the build before schema 2,
// renamed BaseSavedViews. SavedViewsV2Test reads and writes through it to check the downgrade:
// what an earlier UrBudget does with a list this version wrote. Not compiled into the app.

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
object BaseSavedViews {
    const val VERSION = 1
    const val SCHEMA = 1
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
    )

    data class View(val id: String, val name: String, val json: JSONObject)

    enum class Problem { ACCOUNT, CATEGORY, SUBCATEGORY, UNREADABLE }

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
        val stored = read(store, scope) ?: return emptyList()
        if (stored.optInt("version") != VERSION) return emptyList()
        val views = stored.optJSONArray("views") ?: return emptyList()
        return (0 until views.length()).mapNotNull { i ->
            val json = views.optJSONObject(i) ?: return@mapNotNull null
            val id = json.optString("id").takeIf { it.isNotEmpty() && !json.isNull("id") } ?: return@mapNotNull null
            View(id, json.optString("name"), json)
        }
    }
    /** Whether this version may write the list: one a newer version wrote is left as it is. */
    fun writable(store: Store, scope: Scope) = read(store, scope)?.let { it.optInt("version") == VERSION } ?: true
    private fun read(store: Store, scope: Scope): JSONObject? = store.get(scope.key)?.let { runCatching { JSONObject(it) }.getOrNull() }
    private fun write(store: Store, scope: Scope, views: List<View>) {
        if (!writable(store, scope)) return
        store.put(scope.key, if (views.isEmpty()) null else JSONObject().put("version", VERSION).put("views", JSONArray(views.map { it.json })).toString())
    }

    /** The view of [state]: a preset as its key, never as the days it covers now. */
    fun viewOf(scope: Scope, name: String, state: State, id: String = "v-${UUID.randomUUID()}"): View {
        val dates = JSONObject().put("preset", if (state.preset in PRESETS) state.preset else "all")
        if (state.preset == "custom") {
            if (state.from.isNotEmpty()) dates.put("from", state.from)
            if (state.through.isNotEmpty()) dates.put("to", state.through)
        }
        val predicates = JSONObject().put("search", state.search).put("status", state.status).put("flag", state.flag)
        state.minimum?.let { predicates.put("minimum", it) }
        state.maximum?.let { predicates.put("maximum", it) }
        val json = JSONObject().put("id", id).put("name", name.trim()).put("schema", SCHEMA).put("budget", scope.budget)
            .put("account", state.account).put("dates", dates).put("predicates", predicates).put("order", state.order)
        // A real category id (or the register's own choices), with a subcategory selector beside a real one's.
        if (state.category.isNotEmpty()) json.put("category", JSONObject().put("id", state.category).apply {
            if (state.category != NEEDS_CATEGORY && state.category != UNASSIGNED) SubcategoryChoice.selector(state.subcategory)?.let { put("subcategory", it) }
        })
        return View(id, name.trim(), json)
    }

    fun save(store: Store, scope: Scope, name: String, state: State): View {
        val view = viewOf(scope, name, state)
        write(store, scope, load(store, scope) + view)
        return view
    }
    fun update(store: Store, scope: Scope, id: String, state: State): View? {
        val views = load(store, scope)
        val old = views.firstOrNull { it.id == id } ?: return null
        val view = viewOf(scope, old.name, state, id)
        write(store, scope, views.map { if (it.id == id) view else it })
        return view
    }
    fun rename(store: Store, scope: Scope, id: String, name: String) =
        write(store, scope, load(store, scope).map { if (it.id == id) View(id, name.trim(), JSONObject(it.json.toString()).put("name", name.trim())) else it })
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
        val dates = json.optJSONObject("dates")
        val predicates = json.optJSONObject("predicates")
        if (json.optInt("schema") != SCHEMA || dates == null || dates.optString("preset") !in PRESETS || predicates == null || json.optString("order") !in ORDERS) return listOf(Problem.UNREADABLE)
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

    /** The view without what [problems] found: what opening it anyway lists. */
    fun withoutProblems(view: View, budget: JSONObject): View {
        val state = stateOf(view, LocalDate.now(), lenient = true)
        val accounts = ids(budget, "accounts")
        val categories = ids(budget, "categories")
        // A category whose child doesn't fit goes with it, rather than list all of that category.
        val fits = problems(view, budget).none { it == Problem.SUBCATEGORY } && (view.json.optJSONObject("category")?.let { !it.has("subcategory") || choiceOf(it) != null } ?: true)
        val category = state.category.takeIf { it == NEEDS_CATEGORY || it == UNASSIGNED || it in categories && fits }.orEmpty()
        val repaired = state.copy(account = state.account.takeIf { it in accounts }.orEmpty(), category = category,
            subcategory = if (category.isEmpty() || category == NEEDS_CATEGORY || category == UNASSIGNED) "" else state.subcategory)
        return viewOf(Scope("", view.json.optString("budget")), view.name, repaired, view.id)
    }

    /** The register's filters a view opens on, on [today]: a preset worked out again, a custom range as saved. */
    fun stateOf(view: View, today: LocalDate = LocalDate.now(), lenient: Boolean = false): State {
        val json = view.json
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
    fun shows(view: View, state: State) = canonical(viewOf(Scope("", view.json.optString("budget")), view.name, state, view.id).json) == canonical(view.json)
    /** JSON with its keys in order, so two of the same content read the same. */
    private fun canonical(value: Any?): String = when (value) {
        is JSONObject -> value.keys().asSequence().sorted().joinToString(",", "{", "}") { "${JSONObject.quote(it)}:${canonical(value.opt(it))}" }
        is JSONArray -> (0 until value.length()).joinToString(",", "[", "]") { canonical(value.opt(it)) }
        is String -> JSONObject.quote(value)
        else -> value.toString()
    }

    /** A view opened from another account's register, for that register to start on. */
    private var pending: Triple<String, String, Pair<String, State>>? = null
    fun hand(budget: String, account: String, id: String, state: State) { pending = Triple(budget, account, id to state) }
    fun take(budget: String, account: String): Pair<String, State>? =
        pending?.takeIf { it.first == budget && it.second == account }?.third.also { pending = null }
}
