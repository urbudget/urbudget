package app.urbudget.nativeapp

import org.json.JSONObject

/**
 * Reimbursements as the engine keeps them (crates/urbudget-core/src/reimburse.rs): money in whose
 * lines name the expense they pay back (`reimburses` on the line). Nothing is kept on the expense:
 * what it has had back is the sum of the lines, on other transactions, that name it. A line's link
 * counts only while the expense it names is in the budget and can still be reimbursed: one to an
 * expense deleted (or made a transfer) is inert, and comes back to life with it (an Undo). Worked out
 * once for each budget snapshot, for the register's chips and the transaction form.
 */
internal class Reimbursements private constructor(
    private val back: Map<String, Long>,
    /** The expenses links name that are here and can be reimbursed: the links that count. */
    private val live: Set<String>,
    private val budgetAccounts: Set<String>,
    private val byId: Map<String, JSONObject>,
) {
    /** What an expense spent that can come back, and what has come back of it. */
    data class Back(val spent: Long, val reimbursed: Long) {
        val state: State get() = when {
            reimbursed <= 0 -> State.None
            reimbursed >= spent -> State.Full
            else -> State.Partial
        }
    }

    enum class State { None, Partial, Full }

    /** The transaction with [id] in this snapshot. */
    fun transaction(id: String): JSONObject? = byId[id]

    /** What has come back for the expense [id] so far. */
    fun reimbursed(id: String): Long = back[id] ?: 0L

    fun eligible(t: JSONObject): Boolean = eligible(t, budgetAccounts)

    /** The expense's spending and what has come back of it, or null when it can't be reimbursed. */
    fun of(t: JSONObject): Back? = if (eligible(t)) Back(spent(t), reimbursed(t.optString("id"))) else null

    /** The expenses [t] pays back, in its lines' order, each once: only those its links still count for. */
    fun paysBack(t: JSONObject): List<String> {
        if (!canReturn(t, budgetAccounts)) return emptyList()
        val self = t.optString("id")
        return lines(t).mapNotNullTo(LinkedHashSet()) { line -> link(line)?.takeIf { it != self && it in live } }.toList()
    }

    /** Whether [t] pays back something, wholly or in part: an expense that's here and can be reimbursed. */
    fun isReimbursement(t: JSONObject): Boolean {
        if (!canReturn(t, budgetAccounts)) return false
        val self = t.optString("id")
        return lines(t).any { line -> link(line)?.let { it != self && it in live } == true }
    }

    companion object {
        /** The line field naming the expense a line pays back. */
        const val LINK = "reimburses"

        /** The most lines a deposit takes (the engine's `reimburse::MAX_LINES`): past it, money back drops subcategory detail. */
        const val MAX_LINES = 100

        /** The expense a line names as the one it pays back, whether or not that link counts. */
        fun link(split: JSONObject): String? = (split.opt(LINK) as? String)?.takeIf { it.isNotEmpty() && split.optLong("amount") > 0 && !transfer(split) }

        private fun canReturn(t: JSONObject, accounts: Set<String>) =
            !transfer(t) && (t.opt("accountId") as? String) in accounts && !writtenByApp(t)

        /** What an expense spent that can come back: its money-out lines that aren't transfers, as a positive amount. */
        fun spent(t: JSONObject): Long = lines(t).sumOf { line ->
            val amount = line.optLong("amount")
            if (amount < 0 && !transfer(line)) -amount else 0L
        }

        /** The accounts whose money is in the budget. */
        fun budgetAccounts(budget: JSONObject): Set<String> =
            budget.records("accounts").filter(AccountTypes::onBudget).mapTo(HashSet()) { it.optString("id") }

        /**
         * Whether money can come back for [t], as the engine checks it: spending to a category (or
         * Unassigned) from a budget account, not a transfer, and not money the app wrote (a broker's
         * values, a starting balance).
         */
        fun eligible(t: JSONObject, budgetAccounts: Set<String>): Boolean =
            !transfer(t) && (t.opt("accountId") as? String) in budgetAccounts && !writtenByApp(t) && t.optLong("amount") < 0 && spent(t) > 0

        fun eligible(t: JSONObject, budget: JSONObject): Boolean = eligible(t, budgetAccounts(budget))

        /** What has come back for each expense in [budget], the links that count, and its transactions by id. */
        fun of(budget: JSONObject): Reimbursements {
            val accounts = budgetAccounts(budget)
            val byId = HashMap<String, JSONObject>()
            val transactions = budget.optJSONArray("transactions")?.let { all -> (0 until all.length()).mapNotNull(all::optJSONObject) }.orEmpty()
            transactions.forEach { byId[it.optString("id")] = it }
            // Each expense a link names is looked up once: whether it's here, and can be reimbursed.
            val counts = HashMap<String, Boolean>()
            val back = HashMap<String, Long>()
            transactions.forEach { t ->
                if (!canReturn(t, accounts)) return@forEach
                val id = t.optString("id")
                val splits = t.optJSONArray("splits") ?: return@forEach
                for (j in 0 until splits.length()) {
                    val line = splits.optJSONObject(j) ?: continue
                    val expense = link(line)?.takeIf { it != id } ?: continue
                    if (counts.getOrPut(expense) { byId[expense]?.let { eligible(it, accounts) } == true })
                        back[expense] = (back[expense] ?: 0L) + line.optLong("amount")
                }
            }
            return Reimbursements(back, counts.filterValues { it }.keys, accounts, byId)
        }

        /** The transaction with [id] in [budget], without listing them all. */
        fun find(budget: JSONObject, id: String): JSONObject? {
            val transactions = budget.optJSONArray("transactions") ?: return null
            for (i in 0 until transactions.length()) transactions.optJSONObject(i)?.takeIf { it.optString("id") == id }?.let { return it }
            return null
        }

        private fun lines(t: JSONObject): List<JSONObject> = t.records("splits")

        /** A transfer, as the engine reads one: a transfer account named on the transaction or the line. */
        private fun transfer(record: JSONObject) = record.opt("transferAccountId") is String

        /** Money the app wrote rather than the person: a broker's values and starting balances (ledger::starting_balance). */
        private fun writtenByApp(t: JSONObject): Boolean {
            if (t.has("investment") && !t.isNull("investment")) return true
            if (t.opt("startingBalance") != true) return false
            val payee = (t.opt("parentPayee") as? String) ?: (t.opt("payee") as? String).orEmpty()
            val splits = lines(t)
            return payee == "Starting Balance" && !transfer(t) && splits.isNotEmpty() &&
                splits.all { it.isNull("categoryId") && !transfer(it) && it.opt("unassigned") != false }
        }
    }
}
