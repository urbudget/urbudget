package app.urbudget.nativeapp

import org.json.JSONObject
import java.time.LocalDate

/**
 * Spending with no category yet, as YNAB's "This needs a category" (desktop/src/uncategorized.ts):
 * the engine's line rule (ledger::needs_category), for a row's label and the register's chip.
 * Only money leaving the budget needs one: money coming in with none is income for Unassigned, and
 * a transfer between budget accounts needs none. Categories named "Uncategorized" (YNAB's) count
 * as none, and a starting balance never needs one. How many need one, and which, is never counted
 * here: it's the engine's one set (`needsCategory`, attention.rs), read as [Counts].
 */
class Uncategorized(budget: JSONObject, private val today: String = LocalDate.now().toString()) {
    private val onBudget = HashMap<String, Boolean>()
    private val placeholders = HashSet<String>().apply { add("local-uncategorized") }

    init {
        budget.optJSONArray("accounts")?.let { accounts ->
            for (i in 0 until accounts.length()) {
                val a = accounts.optJSONObject(i) ?: continue
                onBudget[a.optString("id")] = a.optString("kind") != "tracking" && a.optBoolean("onBudget", true)
            }
        }
        budget.optJSONArray("categories")?.let { categories ->
            for (i in 0 until categories.length()) {
                val c = categories.optJSONObject(i) ?: continue
                val name = c.optString("name")
                if (name == "Uncategorized" || name == "Uncategorized Transactions") placeholders.add(c.optString("id"))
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

    /** An opening entry as imports mark it (ledger::starting_balance): Unassigned's, never spending. */
    private fun startingBalance(t: JSONObject): Boolean {
        if (!t.optBoolean("startingBalance")) return false
        val payee = t.textOrNull("parentPayee") ?: t.optString("payee")
        val splits = t.optJSONArray("splits") ?: return false
        if (payee != "Starting Balance" || t.textOrNull("transferAccountId") != null || splits.length() == 0) return false
        for (i in 0 until splits.length()) {
            val s = splits.optJSONObject(i) ?: return false
            if (s.textOrNull("categoryId") != null || s.textOrNull("transferAccountId") != null || s.opt("unassigned") == false) return false
        }
        return true
    }

    /** How much a line spends with no category: its money out, seen from the budget, or 0. */
    fun missing(t: JSONObject, s: JSONObject): Long {
        if (t.optString("date") > today || startingBalance(t)) return 0
        val amount = budgetAmount(t, s) ?: return 0
        if (amount >= 0) return 0
        val category = s.textOrNull("categoryId")
        val splits = t.optJSONArray("splits")
        val none = if (category == null) !leftUnassigned(t, s, (splits?.length() ?: 0) == 1) else category in placeholders
        return if (none) -amount else 0
    }

    fun needs(t: JSONObject, s: JSONObject) = missing(t, s) > 0

    /**
     * Whether a line is Unassigned's, as ledger::classify's income: no category and no transfer of
     * its own, and money into the budget, or money out taken from Unassigned on purpose. Money in
     * needs no mark for it: imports, bank texts and the assistant leave income with none, so a test
     * of the `unassigned` mark alone calls their income uncategorized.
     */
    fun unassigned(t: JSONObject, s: JSONObject): Boolean {
        if (s.textOrNull("categoryId") != null || s.textOrNull("transferAccountId") != null) return false
        val amount = budgetAmount(t, s) ?: return s.optBoolean("unassigned")
        return amount >= 0 || leftUnassigned(t, s, (t.optJSONArray("splits")?.length() ?: 0) == 1)
    }

    fun needs(t: JSONObject): Boolean {
        val splits = t.optJSONArray("splits") ?: return false
        for (i in 0 until splits.length()) if (missing(t, splits.optJSONObject(i) ?: continue) > 0) return true
        return false
    }

    /**
     * The engine's Needs-a-category set through a day (`needsCategory`, attention.rs): how many
     * transactions, how much they spend, how many per budget account, and which.
     */
    data class Counts(val total: Int, val amount: Long, val byAccount: Map<String, Int>, val ids: List<String> = emptyList(), val day: String = "") {
        companion object {
            /** The engine's reply to `needsCategory`. */
            fun of(read: JSONObject): Counts {
                val byAccount = HashMap<String, Int>()
                read.optJSONObject("byAccount")?.let { counts -> counts.keys().forEach { byAccount[it] = counts.optInt(it) } }
                val transactions = read.optJSONArray("transactions")
                val ids = (0 until (transactions?.length() ?: 0)).mapNotNull { transactions?.optJSONObject(it)?.optString("transactionId") }
                return Counts(read.optInt("count"), read.optLong("amount"), byAccount, ids, read.optString("asOfDate"))
            }
        }
    }
}
