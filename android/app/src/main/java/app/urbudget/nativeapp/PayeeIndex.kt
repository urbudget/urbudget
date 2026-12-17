package app.urbudget.nativeapp

import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import org.json.JSONArray
import org.json.JSONObject
import java.util.UUID

private fun JSONObject.str(key: String) = if (isNull(key)) "" else optString(key)

/**
 * A payee as the Payees page lists it (desktop payees.ts): how often and when it was last used,
 * its saved default category, and the category its latest single-category transaction used.
 * A category is "__rta" for Unassigned and blank for spending left without one; `lastUsed` is null
 * when no transaction says.
 */
internal data class PayeeInfo(val name: String, val record: JSONObject, val count: Int, val last: String, val lastUsed: String?, val default: String?) {
    /** The default, else the category used last (payees.ts's categoryId). */
    val category: String? get() = default ?: lastUsed
    val fixed: Boolean get() = default != null
}

/** Every payee with usage counts, most used first; payees only in schedules, splits or rules come last. */
internal suspend fun payeeIndex(budget: JSONObject): List<PayeeInfo> {
    val context = currentCoroutineContext()
    context.ensureActive()
    class Usage(var count: Int = 0, var last: String = "", var category: String? = null)
    val usage = LinkedHashMap<String, Usage>()
    val others = LinkedHashSet<String>()
    val transactions = budget.optJSONArray("transactions") ?: JSONArray()
    val uncategorized = Uncategorized(budget)
    for (i in 0 until transactions.length()) {
        if (i % 256 == 0) context.ensureActive()
        val t = transactions.optJSONObject(i) ?: continue
        t.records("splits").forEach { s -> s.str("payee").trim().takeIf { it.isNotEmpty() }?.let(others::add) }
        val name = t.str("payee").trim()
        if (name.isEmpty() || t.str("transferAccountId").isNotBlank()) continue
        val info = usage.getOrPut(name) { Usage() }
        info.count++
        val date = t.str("date")
        if (date >= info.last) {
            info.last = date
            val splits = t.records("splits")
            val only = splits.singleOrNull()
            if (only != null && only.str("transferAccountId").isBlank())
                // No category: Unassigned's when the money says so (income, or taken from it on purpose).
                info.category = only.str("categoryId").ifBlank { if (uncategorized.unassigned(t, only)) "__rta" else "" }
        }
    }
    budget.records("schedules").forEach { s -> s.optJSONObject("transaction")?.str("payee")?.trim()?.takeIf { it.isNotEmpty() }?.let(others::add) }
    budget.records("payeeRules").forEach { r -> r.str("payee").trim().takeIf { it.isNotEmpty() }?.let(others::add) }
    val categories = budget.records("categories").map { it.str("id") }.toSet()
    val saved = HashMap<String, JSONObject>()
    val fixed = HashMap<String, String>()
    for (p in budget.records("payees")) {
        val name = p.str("name")
        // YNAB's own transfer payees ("Transfer : Savings") are offered as real transfers instead.
        if (name.isBlank() || p.str("transfer_account_id").isNotBlank() || p.optBoolean("deleted") || name.startsWith("Transfer : ")) continue
        saved.putIfAbsent(name, p)
        usage.getOrPut(name) { Usage() }
        val category = p.str("categoryId")
        // A default category (skipped if that category has since been deleted) beats the last one used.
        if (category.isNotBlank() && (category == "__rta" || category in categories) && name !in fixed) fixed[name] = category
    }
    context.ensureActive()
    fun record(name: String) = saved[name] ?: JSONObject().put("id", UUID.nameUUIDFromBytes(("payee:$name").toByteArray(Charsets.UTF_8)).toString()).put("name", name)
    val listed = usage.map { (name, info) -> PayeeInfo(name, record(name), info.count, info.last, info.category, fixed[name]) }
        .sortedWith(compareBy<PayeeInfo>({ -it.count }, { it.name.lowercase() }, { it.name }))
    val extra = others.filter { it !in usage }.sortedWith(compareBy<String>({ it.lowercase() }, { it }))
        .map { PayeeInfo(it, record(it), 0, "", null, null) }
    return listed + extra
}

/** One of a payee's recent transactions, as its page lists them. */
internal data class PayeeRecent(val id: String, val date: String, val accountId: String, val splits: Int, val categoryId: String, val amount: Long,
                                 val unassigned: Boolean = false, val needsCategory: Boolean = false)

/** A payee's page: how many transactions, their total, and the latest six. */
internal data class PayeeDetail(val count: Int, val total: Long, val recent: List<PayeeRecent>)

internal suspend fun payeeDetail(budget: JSONObject, name: String): PayeeDetail {
    val context = currentCoroutineContext()
    context.ensureActive()
    val matching = ArrayList<JSONObject>()
    val transactions = budget.optJSONArray("transactions") ?: JSONArray()
    for (i in 0 until transactions.length()) {
        if (i % 256 == 0) context.ensureActive()
        val t = transactions.optJSONObject(i) ?: continue
        if (t.str("payee") == name) matching.add(t)
    }
    val newest = matching.sortedWith(compareByDescending<JSONObject> { it.str("date") }.thenByDescending { it.str("createdAt") })
    val uncategorized = Uncategorized(budget)
    return PayeeDetail(matching.size, matching.sumOf { it.optLong("amount") }, newest.take(6).map { t ->
        val splits = t.records("splits")
        val first = splits.firstOrNull()
        PayeeRecent(t.str("id"), t.str("date"), t.str("accountId"), splits.size, first?.str("categoryId").orEmpty(), t.optLong("amount"),
            first != null && uncategorized.unassigned(t, first), first != null && uncategorized.needs(t, first))
    })
}

/**
 * The payee rules as Rust runs them (workflows.rs), mirrored to say what a rule would change
 * before it runs (desktop bankNames.ts). The engine stays the authority when they're applied.
 */
internal object PayeeRules {
    private val separators = Regex("[^\\p{IsAlphabetic}\\p{N}]+")

    /** Bank text as rules read it: lower case, with punctuation and runs of spaces as one space. */
    fun normalize(text: String) = text.lowercase().replace(separators, " ").trim()

    private class Pattern(val rule: JSONObject, val text: String, val length: Int)

    private fun patterns(rules: List<JSONObject>) = rules.map { rule ->
        val text = normalize(rule.str("match"))
        Pattern(rule, text, text.codePointCount(0, text.length))
    }

    /** Of the rules whose text the bank text contains from the start of a word, the longest; ties go in list order. */
    private fun best(list: List<Pattern>, text: String): JSONObject? {
        val padded = " ${normalize(text)}"
        var found: JSONObject? = null
        var length = 0
        for (p in list) if (p.text.isNotEmpty() && p.length > length && padded.contains(" ${p.text}")) { found = p.rule; length = p.length }
        return found
    }

    private fun placeholder(categories: Map<String, String>, id: String) =
        id == "local-uncategorized" || categories[id].let { it == "Uncategorized" || it == "Uncategorized Transactions" }

    /**
     * How many transactions running `rules` again would rename or categorize; with `only`, just
     * where a transaction's best rule is one of those ids.
     */
    suspend fun changes(budget: JSONObject, rules: List<JSONObject>, only: Set<String>? = null): Int {
        val context = currentCoroutineContext()
        context.ensureActive()
        val list = patterns(rules)
        if (list.none { it.text.isNotEmpty() }) return 0
        val categories = budget.records("categories").associate { it.str("id") to it.str("name") }
        val onBudget = budget.records("accounts").associate { it.str("id") to AccountTypes.onBudget(it) }
        val defaults = HashMap<String, String>()
        budget.records("payees").forEach { p -> if (p.str("name") !in defaults) defaults[p.str("name")] = p.str("categoryId") }
        var count = 0
        val unassigned = Uncategorized(budget)
        val transactions = budget.optJSONArray("transactions") ?: JSONArray()
        for (i in 0 until transactions.length()) {
            if (i % 256 == 0) context.ensureActive()
            val t = transactions.optJSONObject(i) ?: continue
            if (t.str("transferAccountId").isNotBlank()) continue
            val imported = if (t.has("importedPayee") && !t.isNull("importedPayee")) t.optString("importedPayee") else null
            val rule = best(list, if (!imported.isNullOrBlank()) imported else t.str("payee"))
            if (only != null && (rule == null || rule.str("id") !in only)) continue
            val name = rule?.str("payee")?.trim()?.ifEmpty { null }
            val payee = name ?: t.str("payee")
            val splits = t.records("splits")
            val split = splits.firstOrNull()
            val before = split?.str("categoryId").orEmpty()
            var category = before
            if (split != null && splits.size == 1 && onBudget[t.str("accountId")] == true && split.str("transferAccountId").isBlank()) {
                // An inflow without a category is in Ready to Assign, and so is money out taken from it
                // on purpose: neither is a gap for a rule to fill (workflows::fill_category).
                val empty = if (before.isEmpty()) t.optLong("amount") < 0 && !unassigned.unassigned(t, split) else placeholder(categories, before)
                val fallback = if (name != null || imported != null) defaults[payee]?.ifBlank { null } else null
                val pick = rule?.str("categoryId")?.ifBlank { null } ?: fallback
                if (empty && pick != null && !placeholder(categories, pick) && pick in categories) category = pick
            }
            if (payee != t.str("payee") || category != before) count++
        }
        return count
    }
}

/**
 * The category an editor fills in for a payee, and what the editor did with it (B01, B04). The
 * engine works every suggestion out once per budget revision (`payeeChoices`, payee_choice.rs);
 * the transaction form only looks a payee up in it. The form keeps its category with where it
 * came from, so a suggestion nobody touched follows the payee (and clears when the new payee has
 * none) while a choice made on purpose stays: one picked, Unassigned picked, the record's own, a
 * split's lines, a widget's. Every step is checked against shared/fixtures/payee-choices.json, as
 * the desktop's and the iPhone's are.
 */
internal object PayeeChoices {
    const val UNASSIGNED = "__rta"
    /** The account context the engine has suggestions for; off the budget and in a transfer there are none. */
    const val BUDGET = "budget"

    /** A payee as the engine groups them (`workflows::normalize_payee`): letters and digits in lower case, anything else one space between words. */
    fun normalize(text: String): String {
        val out = StringBuilder()
        var i = 0
        while (i < text.length) {
            val cp = text.codePointAt(i)
            i += Character.charCount(cp)
            val type = Character.getType(cp)
            if (Character.isAlphabetic(cp) || type == Character.DECIMAL_DIGIT_NUMBER.toInt() || type == Character.LETTER_NUMBER.toInt() || type == Character.OTHER_NUMBER.toInt())
                out.append(String(Character.toChars(cp)).lowercase(java.util.Locale.ROOT))
            else if (out.isNotEmpty() && out.last() != ' ') out.append(' ')
        }
        return out.trimEnd().toString()
    }

    fun context(budget: JSONObject, account: String, transfer: String): String = when {
        transfer.isNotBlank() -> "transfer"
        budget.records("accounts").firstOrNull { it.str("id") == account }?.let { !AccountTypes.onBudget(it) } == true -> "offBudget"
        else -> BUDGET
    }

    fun key(context: String, direction: String, payee: String) = "$context|$direction|${normalize(payee)}"

    /** The engine's answer for one budget revision. */
    class Projection(private val json: JSONObject) {
        fun find(key: String): JSONObject? {
            val parts = key.split("|", limit = 3)
            if (parts.size < 3) return null
            return json.optJSONObject("contexts")?.optJSONObject(parts[0])?.optJSONObject(parts[1])?.optJSONObject(parts[2])
        }
    }

    /** The form's category ("" for none, [UNASSIGNED]) and where it came from: none, suggested, manual, existing, split or preset. */
    data class Choice(val category: String = "", val provenance: String = "none", val subcategory: String? = null, val key: String? = null,
                      val pending: String? = null, val settled: Boolean = false, val childUnavailable: Boolean = false) {
        val follows get() = provenance == "none" || provenance == "suggested"

        /** What a checkpoint keeps. */
        fun draft(): JSONObject = JSONObject().put("categoryId", category).put("provenance", provenance)
            .also { d -> subcategory?.let { d.put("subcategoryId", it) }; key?.let { d.put("key", it) } }
    }

    private val NONE = Choice()

    private fun resolve(choices: Projection, key: String): Choice {
        val found = choices.find(key) ?: return NONE.copy(key = key)
        return Choice(found.str("categoryId"), "suggested", found.str("subcategoryId").ifBlank { null }, key, null,
            found.optBoolean("settled"), found.optBoolean("childUnavailable"))
    }

    /** A payee committed (chosen, or about to be saved): an untouched suggestion follows it, or clears when it has none. Until the engine answers, the lookup waits. */
    fun committed(c: Choice, key: String, choices: Projection?): Choice = when {
        !c.follows -> c.copy(pending = null)
        choices == null -> c.copy(pending = key)
        else -> resolve(choices, key)
    }

    /** The engine's answer settles the lookup still waiting, and nothing else: not one since replaced, nor after a choice made by hand. */
    fun answered(c: Choice, key: String, choices: Projection): Choice = if (!c.follows || c.pending != key) c else resolve(choices, key)

    /** The payee's text changed: what was being looked up no longer applies. */
    fun typed(c: Choice) = c.copy(pending = null)

    /** Chosen by hand, even the category already showing: kept from then on. A clear is a choice too. */
    fun picked(category: String, subcategory: String? = null) = Choice(category, "manual", subcategory)

    /** The direction, the account or a transfer changed: an untouched suggestion is looked up again for the payee committed last. */
    fun reevaluated(c: Choice, key: String, choices: Projection?): Choice = if (!c.follows || (c.key == null && c.pending == null)) c else committed(c, key, choices)

    /** Before saving, an untouched suggestion must answer the payee as it is now; without the engine's answer it can't, and isn't saved. */
    fun saving(c: Choice, key: String, choices: Projection?): Choice = when {
        !c.follows || (c.key == key && c.pending == null) -> c.copy(pending = null)
        choices != null -> resolve(choices, key)
        else -> NONE.copy(key = key)
    }

    fun reset() = NONE

    /** What the form opens with: a new transaction's preset (a widget's category), a saved one's own category (even none) with its
     * subcategory as it is ([ownChild], even one that no longer holds, until changed), or its split. */
    fun opening(isNew: Boolean, splits: Int, own: String, preset: String = "", ownChild: String? = null): Choice = when {
        isNew -> if (preset.isNotBlank()) Choice(preset, "preset") else NONE
        splits > 1 -> Choice("", "split")
        else -> Choice(own, "existing", ownChild?.ifBlank { null })
    }

    /** One category again, after a split is taken back to one line: that line's, as chosen, with its subcategory. */
    fun collapsed(isNew: Boolean, category: String, subcategory: String? = null) = when {
        !isNew -> Choice(category, "existing", subcategory?.ifBlank { null })
        category.isNotBlank() -> Choice(category, "manual", subcategory?.ifBlank { null })
        else -> NONE
    }

    /** A kept draft. One from before choices had a source is taken as chosen on purpose when it has a category; an untouched suggestion is checked again once the engine answers. */
    fun restored(d: JSONObject?): Choice {
        val category = d?.str("categoryId").orEmpty()
        val provenance = d?.str("provenance").orEmpty()
        val key = d?.str("key")?.ifBlank { null }
        return when {
            provenance.isBlank() -> if (category.isNotBlank()) Choice(category, "manual") else NONE
            provenance == "suggested" && key != null -> Choice(category, "suggested", d?.str("subcategoryId")?.ifBlank { null }, key, key)
            provenance == "none" || provenance == "suggested" -> if (category.isNotBlank()) Choice(category, "manual") else NONE
            else -> Choice(category, provenance, d?.str("subcategoryId")?.ifBlank { null })
        }
    }
}

/**
 * A split line's identity when lines are rewritten (A16): the fields that belong to one saved line
 * only, which a new line never copies and a line taken away takes with it.
 */
internal object SplitIdentity {
    val unique = listOf("id", "legId", "bankImportIds", Reimbursements.LINK, "reimbursementDeposit", "loanAllocations", "loanCharge")

    /** A saved line's own fields, with the category chosen; another parent drops the old one's detail. */
    fun kept(original: JSONObject?, category: String): JSONObject {
        val line = original?.let { JSONObject(it.toString()) } ?: JSONObject()
        val before = line.str("categoryId")
        val now = if (category.isBlank() || category == PayeeChoices.UNASSIGNED) "" else category
        if (line.has("subcategoryId") && before != now) line.remove("subcategoryId")
        return line
    }

    /** The saved line's subcategory while [category] is still its own, else none. */
    fun child(original: JSONObject?, category: String): String? {
        val now = if (category.isBlank() || category == PayeeChoices.UNASSIGNED) "" else category
        return original?.takeIf { it.str("categoryId") == now }?.str("subcategoryId")?.ifBlank { null }
    }

    /** [line] with [subcategory] as its subcategory, or none. */
    fun withChild(line: JSONObject, subcategory: String?): JSONObject =
        if (subcategory.isNullOrEmpty()) line.apply { remove("subcategoryId") } else line.put("subcategoryId", subcategory)
}
