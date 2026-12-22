package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate

/**
 * The register's filters as the shared matcher's query (Request 57, register contract section 2):
 * `{text, terms[], dates?}`. The register keeps its own filter model ([SavedViews.State]); this is
 * the one place it becomes the wire form, for a `register_query` and for a schema 2 saved view.
 *
 * The phone's amount fields are inclusive (At least, At most), so they are `>=` and `<=`; a strict
 * bound (`>`, `<`) or an amount typed into the search text stays as it was written.
 */
object RegisterQueries {
    private const val NEEDS_CATEGORY = "__none"
    private val STATUSES = mapOf("uncleared" to "uncleared", "cleared" to "cleared", "reconciled" to "reconciled", "notReconciled" to "unreconciled")
    private val FIELDS = setOf("text", "payee", "memo", "category", "account", "amount", "flag", "status", "approval", "categorization", "kind")
    private val OPS = setOf("=", ">", "<", ">=", "<=")
    /**
     * The keys the shared matcher reads, at every level of a query (engine `search::query`: `Query`,
     * each `Term` by its field, `Dates` and a category's `SubcategorySelector`). It refuses any other
     * (`deny_unknown_fields`), so a query with one is never sent ([known]).
     */
    private val QUERY_KEYS = setOf("text", "terms", "dates")
    private val DATE_KEYS = setOf("preset", "from", "to")
    private val SELECTOR_KEYS = setOf("mode", "id")
    private val TERM_KEYS = mapOf(
        "text" to setOf("value"), "payee" to setOf("value", "exact"), "memo" to setOf("value"),
        "category" to setOf("value", "id", "subcategory", "detail"), "account" to setOf("value", "id"),
        "amount" to setOf("op", "value", "scope"), "flag" to setOf("value"), "status" to setOf("value"),
        "approval" to setOf("value"), "categorization" to setOf("value"), "kind" to setOf("value", "scope"),
    )
    /** The values the matcher reads for its fixed-choice chips (`StatusValue`, `Needed`, `Kind`, `AmountScope`). */
    private val STATUS_VALUES = setOf("uncleared", "cleared", "reconciled", "unreconciled")
    private val KINDS = setOf("split", "transfer", "inflow", "outflow")
    private val SCOPES = setOf("receipt", "split")
    /** The chips whose `value` the matcher requires. */
    private val VALUE_REQUIRED = setOf("text", "payee", "memo", "flag", "status", "approval", "categorization", "kind")

    /** The query a live register sends: its dates as the days the pills show, so the list and the pills agree. */
    fun live(state: SavedViews.State): JSONObject = query(state, emptyMap(), names = false, live = true)

    /** The query a schema 2 view keeps: a preset as its key. [categoryNames] names category chips (`value`) when [named]. */
    fun saved(state: SavedViews.State, categoryNames: Map<String, String>, named: Boolean = true): JSONObject = query(state, categoryNames, named, live = false)

    private fun query(state: SavedViews.State, categoryNames: Map<String, String>, names: Boolean, live: Boolean): JSONObject {
        val terms = JSONArray()
        when (state.status) {
            "" -> Unit
            "approval" -> terms.put(JSONObject().put("field", "approval").put("value", "needed"))
            else -> STATUSES[state.status]?.let { terms.put(JSONObject().put("field", "status").put("value", it)) }
        }
        when (state.flag) {
            "" -> Unit
            "__any" -> terms.put(JSONObject().put("field", "flag").put("value", "any"))
            "__none" -> terms.put(JSONObject().put("field", "flag").put("value", "none"))
            else -> terms.put(JSONObject().put("field", "flag").put("value", state.flag))
        }
        when (state.category) {
            "" -> Unit
            NEEDS_CATEGORY -> terms.put(JSONObject().put("field", "categorization").put("value", "needed"))
            else -> terms.put(JSONObject().put("field", "category").put("value", if (names) categoryNames[state.category].orEmpty() else "").put("id", state.category).apply {
                SubcategoryChoice.selector(state.subcategory)?.let { put("subcategory", it) }
            })
        }
        state.minimum?.let { terms.put(JSONObject().put("field", "amount").put("op", ">=").put("value", kotlin.math.abs(it))) }
        state.maximum?.let { terms.put(JSONObject().put("field", "amount").put("op", "<=").put("value", kotlin.math.abs(it))) }
        val carried = state.carried()
        for (i in 0 until carried.length()) carried.optJSONObject(i)?.let(terms::put)
        val json = JSONObject().put("text", state.search).put("terms", terms)
        if (live) {
            if (state.from.isNotEmpty() || state.through.isNotEmpty()) json.put("dates", JSONObject().put("preset", "custom").apply {
                if (state.from.isNotEmpty()) put("from", state.from)
                if (state.through.isNotEmpty()) put("to", state.through)
            })
        } else {
            // All dates is no `dates` at all (contract section 4).
            val preset = if (state.preset in SavedViews.PRESETS) state.preset else "all"
            if (preset != "all") json.put("dates", JSONObject().put("preset", preset).apply {
                if (preset == "custom") {
                    if (state.from.isNotEmpty()) put("from", state.from)
                    if (state.through.isNotEmpty()) put("to", state.through)
                }
            })
        }
        return json
    }

    /**
     * Whether a saved [query] reads as a whole, as the engine's `saved_view_problems` has it: its
     * text, its list of chips, and a preset it knows with days that are text. Each chip is
     * [readableTerm]'s question, and a key or a chip kind it doesn't know makes the query a newer
     * UrBudget's ([known]), which [SavedViews.problems] asks first.
     */
    fun readable(query: JSONObject): Boolean {
        if (query.opt("text") !is String || query.opt("terms") !is JSONArray) return false
        if (!query.has("dates")) return true
        val dates = query.opt("dates") as? JSONObject ?: return false
        return dates.opt("preset") in SavedViews.PRESETS && listOf("from", "to").all { !dates.has(it) || dates.opt(it) is String }
    }

    /**
     * Whether this version reads a saved chip as the shared matcher does (engine `search::query::Term`):
     * one of the kinds it knows, each field of the type the matcher takes (a missing optional one, or a
     * null id, detail or choice of lines, is none) and a value it takes for that kind.
     */
    fun readableTerm(term: JSONObject): Boolean {
        val field = term.optString("field")
        if (field !in FIELDS) return false
        val value = term.opt("value")
        if (field in VALUE_REQUIRED && value !is String) return false
        if (term.has("scope") && term.opt("scope") !in SCOPES) return false
        fun text(key: String) = !term.has(key) || term.opt(key) is String
        fun optionalText(key: String) = text(key) || term.isNull(key)
        return when (field) {
            "payee" -> !term.has("exact") || term.opt("exact") is Boolean
            "category" -> text("value") && optionalText("id") && optionalText("detail") && readableChoice(term)
            "account" -> text("value") && optionalText("id")
            "amount" -> term.opt("op") in OPS && (value is Int || value is Long)
            "status" -> value in STATUS_VALUES
            "approval", "categorization" -> value == "needed"
            "kind" -> value in KINDS
            else -> true
        }
    }
    /** A category chip's choice of lines: none, plain lines (`{"mode": "none"}`) or a child by id. */
    private fun readableChoice(term: JSONObject): Boolean {
        if (term.isNull("subcategory")) return true
        val selector = term.opt("subcategory") as? JSONObject ?: return false
        return when (selector.opt("mode")) {
            "none" -> true
            "id" -> selector.opt("id") is String
            else -> false
        }
    }

    /**
     * Whether a saved [query] is all this version knows (register contract section 4): every key at
     * every level (the query's, its dates', each chip's and a category's choice of lines) and every
     * chip's kind. The matcher refuses anything else, so a view keeping it was saved by a newer
     * UrBudget ([SavedViews.newer]): listed as such, never sent and never rewritten. A chip of a
     * known kind with a value this version can't read is [readable]'s to judge.
     */
    fun known(query: JSONObject): Boolean {
        fun keys(json: JSONObject, allowed: Set<String>) = json.keys().asSequence().all { it in allowed }
        if (!keys(query, QUERY_KEYS)) return false
        query.optJSONObject("dates")?.let { if (!keys(it, DATE_KEYS)) return false }
        val terms = query.optJSONArray("terms") ?: return true
        for (i in 0 until terms.length()) {
            val term = terms.optJSONObject(i) ?: continue
            val field = term.opt("field") as? String ?: continue
            val allowed = TERM_KEYS[field] ?: return false
            if (!keys(term, allowed + "field")) return false
            term.optJSONObject("subcategory")?.let { if (!keys(it, SELECTOR_KEYS)) return false }
        }
        return true
    }

    /**
     * A schema 2 query as the register's filters on [today]: the chips it has a filter for become
     * that filter (one each); the rest ride along in [SavedViews.State.terms], sent and written back
     * as they were.
     */
    fun stateOf(query: JSONObject, account: String, today: LocalDate): SavedViews.State {
        var status = ""; var flag = ""; var category = ""; var subcategory = ""
        var minimum: Long? = null; var maximum: Long? = null
        val carried = JSONArray()
        val terms = query.optJSONArray("terms") ?: JSONArray()
        for (i in 0 until terms.length()) {
            val term = terms.optJSONObject(i) ?: continue
            val value = term.optString("value")
            val receipt = !term.has("scope") || term.optString("scope") == "receipt"
            val taken = when (term.optString("field")) {
                "status" -> {
                    val mapped = STATUSES.entries.firstOrNull { it.value == value }?.key
                    (status.isEmpty() && mapped != null && term.length() == 2).also { if (it) status = mapped!! }
                }
                "approval" -> (status.isEmpty() && value == "needed" && term.length() == 2).also { if (it) status = "approval" }
                "flag" -> (flag.isEmpty() && value.isNotEmpty() && term.length() == 2).also {
                    if (it) flag = when (value) { "any" -> "__any"; "none" -> "__none"; else -> value }
                }
                "categorization" -> (category.isEmpty() && value == "needed" && term.length() == 2).also { if (it) category = NEEDS_CATEGORY }
                "category" -> {
                    val id = if (term.has("id") && !term.isNull("id")) term.optString("id") else ""
                    val choice = term.optJSONObject("subcategory")?.let { s ->
                        // A child named like the register's plain lines rides along as saved.
                        when (s.optString("mode")) { "none" -> SubcategoryChoice.PLAIN; "id" -> s.optString("id").takeUnless { it.isEmpty() || it == SubcategoryChoice.PLAIN }; else -> null }
                    }
                    val known = term.keys().asSequence().all { it in setOf("field", "value", "id", "subcategory", "detail") }
                    (category.isEmpty() && id.isNotEmpty() && known && (term.isNull("subcategory") || choice != null) && !term.has("detail")).also {
                        if (it) { category = id; subcategory = choice ?: "" }
                    }
                }
                "amount" -> {
                    val op = term.optString("op")
                    val bound = term.optLong("value")
                    val plain = receipt && term.length() == 3 && term.opt("value") is Number
                    when {
                        plain && op == ">=" && minimum == null -> { minimum = bound; true }
                        plain && op == "<=" && maximum == null -> { maximum = bound; true }
                        else -> false
                    }
                }
                else -> false
            }
            if (!taken) carried.put(term)
        }
        val dates = query.optJSONObject("dates")
        val preset = dates?.optString("preset")?.takeIf { it in SavedViews.PRESETS } ?: "all"
        val (from, through) = if (preset == "custom") day(dates?.optString("from").orEmpty(), false) to day(dates?.optString("to").orEmpty(), true)
            else SavedViews.range(preset, today)
        return SavedViews.State(account = account, search = query.optString("text"), status = status, flag = flag, category = category,
            preset = preset, from = from, through = through, minimum = minimum, maximum = maximum, subcategory = subcategory,
            terms = if (carried.length() == 0) "" else carried.toString())
    }

    /**
     * Search's handoff chips (the engine's FilterChips) as the register's filters, with [text] as its
     * search: the ones it has a filter for become that filter, the rest ride along as chips.
     */
    fun fromChips(chips: JSONArray, text: String, account: String): SavedViews.State {
        var state = SavedViews.State(account = account, search = text)
        val carried = JSONArray()
        for (i in 0 until chips.length()) {
            val chip = chips.optJSONObject(i) ?: continue
            when (chip.optString("kind")) {
                "dateRange" -> state = state.copy(preset = "custom", from = chip.optString("from"), through = chip.optString("to"))
                "account" -> carried.put(JSONObject().put("field", "account").put("value", "").put("id", chip.optString("accountId")))
                "category" -> {
                    val sub = if (chip.optBoolean("plain")) SubcategoryChoice.PLAIN else chip.optString("subcategoryId").takeIf { chip.has("subcategoryId") && !chip.isNull("subcategoryId") }.orEmpty()
                    if (state.category.isEmpty()) state = state.copy(category = chip.optString("categoryId"), subcategory = sub)
                    else carried.put(JSONObject().put("field", "category").put("value", "").put("id", chip.optString("categoryId")).apply { SubcategoryChoice.selector(sub)?.let { put("subcategory", it) } })
                }
                "payeeIs" -> carried.put(JSONObject().put("field", "payee").put("value", chip.optString("payee")).put("exact", true))
                "inflow", "outflow", "split", "transfer" -> carried.put(JSONObject().put("field", "kind").put("value", chip.optString("kind")))
                "needsCategory" -> if (state.category.isEmpty()) state = state.copy(category = NEEDS_CATEGORY) else carried.put(JSONObject().put("field", "categorization").put("value", "needed"))
                "unapproved" -> if (state.status.isEmpty()) state = state.copy(status = "approval") else carried.put(JSONObject().put("field", "approval").put("value", "needed"))
                "flagged" -> if (state.flag.isEmpty()) state = state.copy(flag = "__any") else carried.put(JSONObject().put("field", "flag").put("value", "any"))
            }
        }
        return state.copy(terms = if (carried.length() == 0) "" else carried.toString())
    }

    /** A month bound as an inclusive day (the desktop's custom ranges may keep months). */
    private fun day(value: String, end: Boolean): String {
        if (value.length != 7) return value
        val month = runCatching { java.time.YearMonth.parse(value) }.getOrNull() ?: return value
        return (if (end) month.atEndOfMonth() else month.atDay(1)).toString()
    }

    /**
     * [written] with every field of [old] this version doesn't know kept as found, at every level:
     * objects merge key by key, and a chip keeps its own unknown keys when the same chip (same field
     * and known values) is written again.
     */
    fun keepUnknown(old: JSONObject, written: JSONObject): JSONObject = merge(old, written, TOP)

    private val TOP = setOf("id", "name", "schema", "budget", "account", "query", "order")
    private val KNOWN = mapOf(
        "query" to setOf("text", "terms", "dates"), "dates" to setOf("preset", "from", "to"), "order" to setOf("key", "desc"),
    )

    private fun merge(old: JSONObject, written: JSONObject, known: Set<String>): JSONObject {
        val out = JSONObject()
        old.keys().forEach { key -> if (key !in known) out.put(key, old.get(key)) }
        written.keys().forEach { key ->
            val now = written.get(key)
            val before = old.opt(key)
            out.put(key, when {
                now is JSONObject && before is JSONObject && key in KNOWN -> merge(before, now, KNOWN.getValue(key))
                now is JSONArray && before is JSONArray && key == "terms" -> mergeTerms(before, now)
                else -> now
            })
        }
        return out
    }

    private fun mergeTerms(old: JSONArray, written: JSONArray): JSONArray {
        val unused = (0 until old.length()).mapNotNull { old.optJSONObject(it) }.toMutableList()
        val out = JSONArray()
        for (i in 0 until written.length()) {
            val term = written.optJSONObject(i) ?: continue
            val same = unused.firstOrNull { before -> term.keys().asSequence().all { CanonicalJson.write(before.opt(it)) == CanonicalJson.write(term.opt(it)) } }
            if (same == null) { out.put(term); continue }
            unused.remove(same)
            val merged = JSONObject()
            same.keys().forEach { merged.put(it, same.get(it)) }
            term.keys().forEach { merged.put(it, term.get(it)) }
            out.put(merged)
        }
        return out
    }
}

/**
 * JSON written the same way on every platform (register contract section 4, "Bytes"): compact, object
 * keys sorted by code point at every level, slashes and non-ASCII text as they are, integers as
 * integers. What `JSON.stringify` of sorted objects and `JSONSerialization` with `.sortedKeys` and
 * `.withoutEscapingSlashes` write.
 */
object CanonicalJson {
    fun write(value: Any?): String = StringBuilder().also { append(it, value) }.toString()

    private val byCodePoint = Comparator<String> { a, b ->
        var i = 0; var j = 0
        while (i < a.length && j < b.length) {
            val x = a.codePointAt(i); val y = b.codePointAt(j)
            if (x != y) return@Comparator x.compareTo(y)
            i += Character.charCount(x); j += Character.charCount(y)
        }
        (a.length - i).compareTo(b.length - j)
    }

    private fun append(out: StringBuilder, value: Any?) {
        when (value) {
            null, JSONObject.NULL -> out.append("null")
            is JSONObject -> {
                out.append('{')
                value.keys().asSequence().toList().sortedWith(byCodePoint).forEachIndexed { i, key ->
                    if (i > 0) out.append(',')
                    string(out, key); out.append(':'); append(out, value.opt(key))
                }
                out.append('}')
            }
            is JSONArray -> {
                out.append('[')
                for (i in 0 until value.length()) { if (i > 0) out.append(','); append(out, value.opt(i)) }
                out.append(']')
            }
            is String -> string(out, value)
            is Boolean -> out.append(value)
            is Int, is Long, is Short, is Byte -> out.append(value.toString())
            is Double -> out.append(if (value == Math.floor(value) && !value.isInfinite() && kotlin.math.abs(value) < 1e15) value.toLong().toString() else value.toString())
            is Float -> append(out, value.toDouble())
            is Number -> out.append(JSONObject.numberToString(value))
            else -> string(out, value.toString())
        }
    }

    private fun string(out: StringBuilder, text: String) {
        out.append('"')
        for (c in text) {
            when (c) {
                '"' -> out.append("\\\"")
                '\\' -> out.append("\\\\")
                '\n' -> out.append("\\n")
                '\r' -> out.append("\\r")
                '\t' -> out.append("\\t")
                '\b' -> out.append("\\b")
                '\u000C' -> out.append("\\f")
                else -> if (c < ' ') out.append("\\u").append(String.format("%04x", c.code)) else out.append(c)
            }
        }
        out.append('"')
    }
}

/**
 * Where each value of a stored list sits in its text, so a view this version doesn't change is
 * written back as it was stored (contract section 4: an earlier build's schema 1 view keeps its
 * bytes, and so does a newer schema's).
 */
internal object JsonSpans {
    /** The text of each element of the top-level object's [key] array; null when [text] isn't such an object. */
    fun items(text: String, key: String): List<String>? = runCatching { Scan(text).items(key) }.getOrNull()

    private class Scan(val text: String) {
        var i = 0
        fun items(key: String): List<String>? {
            var found: List<String>? = null
            space(); expect('{'); space()
            if (peek() == '}') return null
            while (true) {
                space(); val name = string(); space(); expect(':'); space()
                if (name == key && peek() == '[') found = array() else value()
                space()
                if (peek() == ',') { i++; continue }
                expect('}'); return found
            }
        }
        private fun array(): List<String> {
            val out = mutableListOf<String>()
            expect('['); space()
            if (peek() == ']') { i++; return out }
            while (true) {
                space(); val start = i; value(); out += text.substring(start, i); space()
                if (peek() == ',') { i++; continue }
                expect(']'); return out
            }
        }
        private fun value() {
            when (peek()) {
                '{' -> { i++; space(); if (peek() == '}') { i++; return }
                    while (true) { space(); string(); space(); expect(':'); space(); value(); space(); if (peek() == ',') { i++; continue }; expect('}'); return } }
                '[' -> array()
                '"' -> string()
                else -> { val start = i; while (i < text.length && text[i] !in ",]} \t\r\n") i++; require(i > start) }
            }
        }
        private fun string(): String {
            expect('"')
            val out = StringBuilder()
            while (true) {
                val c = text[i++]
                when (c) {
                    '"' -> return out.toString()
                    '\\' -> { val e = text[i++]; if (e == 'u') { out.append(text.substring(i, i + 4).toInt(16).toChar()); i += 4 } else out.append(e) }
                    else -> out.append(c)
                }
            }
        }
        private fun peek() = text[i]
        private fun space() { while (i < text.length && text[i].isWhitespace()) i++ }
        private fun expect(c: Char) { require(text[i] == c); i++ }
    }
}
