package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject

/**
 * The category an imported purchase gets, and why, as a review shows it (filing.rs, the desktop's
 * BankCategories.tsx, iOS Filing.swift). The engine finds what the same payee got before; this only
 * reads its answer beside what was chosen here and the payee's rule.
 */
data class Filing(val origin: Origin, val category: String = "", val child: String? = null, val past: Suggestion? = null) {
    /** Where the category on screen comes from. */
    enum class Origin { Chosen, Rule, History, None }

    /** What the same payee's purchases got before (filing.rs `Suggestion`). */
    data class Suggestion(val category: String, val child: String?, /** Sure enough to use unless it's changed; otherwise it's offered. */ val automatic: Boolean,
                          val matches: Int, val total: Int, val price: Boolean, val account: Boolean) {
        /** "Same as the last 6 times", "3 of the last 5 times · Similar amount". */
        val reason: String get() = listOfNotNull(
            if (total == 1) Words[R.string.filing_last_time] else if (matches == total) Words.count(R.plurals.filing_same_times, total.toLong())
            else Words.countAs(R.plurals.filing_some_times, total.toLong(), Money.count(matches.toLong()), Money.count(total.toLong())),
            if (price) Words[R.string.filing_price] else null, if (account) Words[R.string.filing_account] else null).let(Money::joined)

        val pick: JSONObject get() = pick(category, child)

        companion object {
            fun of(json: JSONObject?): Suggestion? = json?.takeIf { it.id("categoryId") != null }?.let {
                Suggestion(it.id("categoryId")!!, it.id("subcategoryId"), it.optBoolean("automatic"), it.optInt("matches"), it.optInt("total"), it.optBoolean("price"), it.optBoolean("account"))
            }
        }
    }

    /** Why it's that category; null once it was chosen here. */
    val reason: String? get() = when (origin) { Origin.Rule -> Words[R.string.filing_rule]; Origin.History -> past?.reason; else -> null }

    /** What past purchases suggest, while nothing is chosen. */
    val offer: Suggestion? get() = past.takeIf { origin == Origin.None }

    companion object {
        /**
         * [source]: the row, with the category its payee's rule gives; [pick]: the choice made here
         * (its `categoryId` null when left without one); [suggests]: Suggest categories is on.
         */
        fun of(source: JSONObject, suggestion: JSONObject?, pick: JSONObject?, suggests: Boolean): Filing {
            val past = if (suggests) Suggestion.of(suggestion) else null
            val chosen = pick?.id("categoryId")
            return when {
                chosen != null -> Filing(Origin.Chosen, chosen, pick.id("subcategoryId"), past)
                pick != null -> Filing(Origin.None, past = past)
                source.id("categoryId") != null -> Filing(Origin.Rule, source.id("categoryId")!!, source.id("subcategoryId"), past)
                past?.automatic == true -> Filing(Origin.History, past.category, past.child, past)
                else -> Filing(Origin.None, past = past)
            }
        }

        /** A choice made here, as a review keeps it and the engine checks it. */
        fun pick(category: String, child: String? = null): JSONObject = JSONObject().put("source", "manual")
            .put("categoryId", category.ifEmpty { null } ?: JSONObject.NULL).put("subcategoryId", child ?: JSONObject.NULL)

        /** The edits that give each purchase its category, one for each category chosen. */
        fun edits(chosen: List<Pair<String, Filing>>): List<JSONObject> = chosen.filter { it.second.category.isNotEmpty() }
            .groupBy { it.second.category to it.second.child }.map { (pair, rows) ->
                JSONObject().put("type", "bulk").put("operation", "category").put("onlyUncategorized", true)
                    .put("ids", JSONArray(rows.map { it.first })).put("value", pair.first).put("subcategoryId", pair.second ?: JSONObject.NULL)
            }
    }
}

private fun JSONObject.id(key: String): String? = if (isNull(key)) null else optString(key).ifEmpty { null }
