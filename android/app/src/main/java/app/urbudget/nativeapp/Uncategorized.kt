package app.urbudget.nativeapp

import org.json.JSONObject

/**
 * Lines with no category, as the budget reads them. Which ones need a category is never worked out
 * here: it's the engine's one set (`needsCategory`, attention.rs; ledger::needs_category per line),
 * read as [Counts], whose [Counts.lines] say which lines of a transaction need one. This keeps only
 * the money's side of a line with none: Unassigned's income, or a line taken from Unassigned on
 * purpose ([unassigned]), for a row's label.
 */
class Uncategorized(budget: JSONObject) {
    private val onBudget = HashMap<String, Boolean>()

    init {
        budget.optJSONArray("accounts")?.let { accounts ->
            for (i in 0 until accounts.length()) {
                val a = accounts.optJSONObject(i) ?: continue
                onBudget[a.optString("id")] = a.optString("kind") != "tracking" && a.optBoolean("onBudget", true)
            }
        }
    }

    private fun JSONObject.textOrNull(key: String) = if (isNull(key) || !has(key)) null else optString(key).ifBlank { null }

    /** Whether the line was left for Unassigned on purpose (income), as desktop's leftUnassigned. */
    private fun leftUnassigned(t: JSONObject, s: JSONObject, single: Boolean): Boolean {
        if (s.has("unassigned") && !s.isNull("unassigned")) return s.optBoolean("unassigned")
        val source = s.optJSONObject("source") ?: if (single) t.optJSONObject("source") else null
        val name = source?.optString("category_name")
        return name == "Inflow: Ready to Assign" || name == "Inflow: To be Budgeted" || t.optString("payee") == "Reconciliation adjustment"
    }

    /**
     * The line's amount seen from the budget, or null when it moves nothing across the budget's
     * edge: a tracking account's own line, or a move between two accounts on the same side.
     */
    private fun budgetAmount(t: JSONObject, s: JSONObject): Long? {
        val self = onBudget[t.optString("accountId")] ?: false
        val line = s.optLong("amount")
        val peer = s.textOrNull("transferAccountId") ?: t.textOrNull("transferAccountId") ?: return if (self) line else null
        val other = onBudget[peer] ?: false
        return if (self == other) null else if (self) line else -line
    }

    /** The engine validates the opening marker against the entire original posting. */
    private fun opening(t: JSONObject): Boolean {
        if (!t.optBoolean("startingBalance") || t.textOrNull("transferAccountId") != null ||
            t.optString("parentPayee", t.optString("payee")) != "Starting Balance") return false
        val lines = t.records("splits")
        return lines.isNotEmpty() && lines.all {
            it.textOrNull("categoryId") == null && it.textOrNull("transferAccountId") == null && it.opt("unassigned") != false
        }
    }

    /**
     * Whether a line is Unassigned's, as ledger::classify's income: no category and no transfer of
     * its own, and money into the budget, or money out taken from Unassigned on purpose. Money in
     * needs no mark for it: imports, bank texts and the assistant leave income with none, so a test
     * of the `unassigned` mark alone calls their income uncategorized.
     */
    fun unassigned(t: JSONObject, s: JSONObject): Boolean {
        if (s.textOrNull("categoryId") != null || s.textOrNull("transferAccountId") != null) return false
        if (opening(t)) return false
        val amount = budgetAmount(t, s) ?: return s.optBoolean("unassigned")
        return amount >= 0 || leftUnassigned(t, s, (t.optJSONArray("splits")?.length() ?: 0) == 1)
    }

    /**
     * The engine's Needs-a-category set through a day (`needsCategory`, attention.rs): how many
     * transactions, how much they spend, how many per budget account, and which ([ids], newest
     * first), with the lines of each that need one ([lines]: the splits' places in the saved record)
     * and the budget accounts whose money they spend ([accounts]).
     */
    data class Counts(val total: Int, val amount: Long, val byAccount: Map<String, Int>, val ids: List<String> = emptyList(), val day: String = "",
                      val lines: Map<String, Set<Int>> = emptyMap(), val accounts: Map<String, List<String>> = emptyMap()) {
        companion object {
            /** The engine's reply to `needsCategory`. */
            fun of(read: JSONObject): Counts {
                val byAccount = HashMap<String, Int>()
                read.optJSONObject("byAccount")?.let { counts -> counts.keys().forEach { byAccount[it] = counts.optInt(it) } }
                val entries = read.records("transactions")
                val ids = entries.map { it.optString("transactionId") }
                val lines = entries.associate { e -> e.optString("transactionId") to e.records("lines").mapTo(HashSet()) { it.optInt("ordinal") } }
                val accounts = entries.associate { e ->
                    e.optString("transactionId") to e.optJSONArray("budgetAccountIds").let { a -> (0 until (a?.length() ?: 0)).map { a!!.optString(it) } }
                }
                return Counts(read.optInt("count"), read.optLong("amount"), byAccount, ids, read.optString("asOfDate"), lines, accounts)
            }
        }
    }
}
