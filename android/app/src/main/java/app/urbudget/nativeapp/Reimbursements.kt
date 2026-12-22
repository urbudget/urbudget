package app.urbudget.nativeapp

import org.json.JSONObject

/**
 * Reimbursements as the engine works them out (crates/urbudget-core/src/reimburse.rs,
 * `reimbursements`): money in whose lines name the expense they pay back (`reimburses` on the line).
 * Nothing is kept on the expense: what it has had back is the sum of the lines that name it, and
 * only links that count do (one to an expense deleted, or made a transfer, is inert, and comes back
 * to life with it). Read once for each budget snapshot, for the register's chips and the
 * transaction form.
 */
internal class Reimbursements private constructor(
    /** Each expense with money back, and those asked about by ID that can be paid back. */
    private val expenses: Map<String, Back>,
    /** Money in that pays something back. */
    private val deposits: Set<String>,
    private val byId: Map<String, JSONObject>,
) {
    /** What an expense spent that can come back, what has come back of it, and so its state. */
    data class Back(val spent: Long, val reimbursed: Long, val state: State)

    enum class State { None, Partial, Full }

    /** The transaction with [id] in this snapshot. */
    fun transaction(id: String): JSONObject? = byId[id]

    /** The expense's figures: null when it can't be paid back, or has had nothing back and wasn't asked about. */
    fun of(t: JSONObject): Back? = expenses[t.optString("id")]

    /** The expenses [t] pays back, in its lines' order, each once: only those its links still count for. */
    fun paysBack(t: JSONObject): List<String> {
        val self = t.optString("id")
        if (self !in deposits) return emptyList()
        return t.records("splits").mapNotNullTo(LinkedHashSet()) { line -> link(line)?.takeIf { it != self && it in expenses } }.toList()
    }

    /** Whether [t] pays back something, wholly or in part: an expense that's here and can be reimbursed. */
    fun isReimbursement(t: JSONObject): Boolean = t.optString("id") in deposits

    companion object {
        /** The line field naming the expense a line pays back. */
        const val LINK = "reimburses"

        /** The most lines a deposit takes (the engine's `reimburse::MAX_LINES`): past it, money back drops subcategory detail. */
        const val MAX_LINES = 100

        /** None at all: before the engine's read, or for an index built without one. */
        val None = Reimbursements(emptyMap(), emptySet(), emptyMap())

        /** The expense a line names as the one it pays back, whether or not that link counts. */
        fun link(split: JSONObject): String? =
            (split.opt(LINK) as? String)?.takeIf { it.isNotEmpty() && split.optLong("amount") > 0 && split.opt("transferAccountId") !is String }

        /** [read], the engine's `reimbursements` for [budget], with [budget]'s transactions by ID. */
        fun of(budget: JSONObject, read: JSONObject): Reimbursements {
            val byId = HashMap<String, JSONObject>()
            budget.optJSONArray("transactions")?.let { all -> for (i in 0 until all.length()) all.optJSONObject(i)?.let { byId[it.optString("id")] = it } }
            val expenses = read.optJSONObject("expenses")?.let { e ->
                e.keys().asSequence().associateWith { id ->
                    val x = e.getJSONObject(id)
                    Back(x.optLong("spent"), x.optLong("reimbursed"), when (x.optString("state")) { "full" -> State.Full; "partial" -> State.Partial; else -> State.None })
                }
            }.orEmpty()
            val deposits = read.optJSONArray("deposits")?.let { d -> (0 until d.length()).mapTo(HashSet()) { d.optString(it) } }.orEmpty()
            return Reimbursements(expenses, deposits, byId)
        }

        /** The transaction with [id] in [budget], without listing them all. */
        fun find(budget: JSONObject, id: String): JSONObject? {
            val transactions = budget.optJSONArray("transactions") ?: return null
            for (i in 0 until transactions.length()) transactions.optJSONObject(i)?.takeIf { it.optString("id") == id }?.let { return it }
            return null
        }
    }
}
