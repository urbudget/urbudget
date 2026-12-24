package app.urbudget.nativeapp

import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import org.json.JSONObject
import java.util.Locale

/**
 * Read-only presentation index, prepared on a worker once per published budget snapshot. Which
 * receipts match a search or filter is the shared matcher's (`register_query`); this scopes them to
 * an account, orders them and keeps what drawing a row needs.
 */
internal class RegisterIndex private constructor(private val entries: List<Entry>) {
    data class Side(val memo: String, val flag: String)

    data class Entry(
        val transaction: JSONObject, val id: String, val date: String, val created: String,
        val payeeOrder: String, val amount: Long, val accountAmounts: Map<String, Long>,
        val status: String, val accountStatuses: Map<String, List<String>>, val approved: Boolean,
        val primary: Side, val receiving: Map<String, Side>,
        /** Which lines need a category (the engine's `needsCategory`), by split index. */
        val needsCategory: Set<Int> = emptySet(),
        /** An expense that has had money back: what it spent and what came back (Reimbursements). */
        val back: Reimbursements.Back? = null,
        /** Money in that pays something back. */
        val reimbursement: Boolean = false,
    ) {
        fun side(account: String) = receiving[account] ?: primary
        fun amountFor(account: String) = if (account.isBlank()) amount else accountAmounts[account] ?: 0L
    }

    data class Filter(
        val account: String = "", val status: String = "", val category: String = "", val flag: String = "",
        val from: String = "", val through: String = "", val minimum: Long? = null, val maximum: Long? = null,
        val invalidAmount: Boolean = false, val search: String = "", val order: String = "newest",
        /** With [category], which of its lines (SubcategoryChoice): all of them, the plain ones, or one child's, on a single line. */
        val subcategory: String = "",
    )

    /** How many transactions wait for approval in an account (or all of them). */
    fun awaitingApproval(account: String = "") = entries.count { !it.approved && (account.isBlank() || account in it.accountAmounts) }

    /**
     * The receipts in [members] (the shared matcher's, Request 57; null for every one) that this
     * register's account shows, in [order].
     */
    suspend fun select(members: Set<String>?, account: String, order: String): List<Entry> {
        val context = currentCoroutineContext()
        val found = ArrayList<Entry>(minOf(members?.size ?: entries.size, entries.size))
        entries.forEachIndexed { index, row ->
            if (index % 1024 == 0) context.ensureActive()
            if ((members == null || row.id in members) && (account.isEmpty() || account in row.accountAmounts)) found.add(row)
        }
        return sorted(found, order, account)
    }

    /** The entry with [id], for a focused receipt; null when it's gone. */
    fun entry(id: String): Entry? = entries.firstOrNull { it.id == id }

    private suspend fun sorted(found: ArrayList<Entry>, order: String, account: String): List<Entry> {
        val context = currentCoroutineContext()
        val comparison = when (order) {
            "oldest" -> compareBy<Entry> { it.date }
            "amount" -> compareBy { it.amountFor(account) }
            "payee" -> compareBy { it.payeeOrder }
            else -> compareByDescending<Entry> { it.date }.thenByDescending { it.created }
        }
        var comparisons = 0
        found.sortWith { a, b ->
            if (++comparisons % 1024 == 0) context.ensureActive()
            comparison.compare(a, b)
        }
        context.ensureActive()
        return found
    }

    companion object {
        /** The register and account badges count a transaction once per affected account. */
        fun accountIds(transaction: JSONObject, splits: List<JSONObject> = transaction.records("splits")): Set<String> = buildSet {
            add(transaction.indexText("accountId"))
            transaction.indexText("transferAccountId").takeIf { !transaction.isNull("transferAccountId") && it.isNotBlank() }?.let(::add)
            splits.forEach { part -> part.indexText("transferAccountId").takeIf { !part.isNull("transferAccountId") && it.isNotBlank() }?.let(::add) }
        }

        /** The day the register reads the Needs-a-category set through: every date, later ones too. */
        const val NEEDS_ALL_DAYS = "9999-12-31"

        /** A category and one of its subcategories (none: its plain lines) as a single key. */
        fun pair(category: String, child: String?) = "$category\u0000${child.orEmpty()}"

        /**
         * [reimbursements]: the engine's money-back marks for [budget] (none when it hasn't been read).
         * [needs]: the engine's Needs-a-category set for [budget] with no day limit ([NEEDS_ALL_DAYS]):
         * what a line is doesn't wait for its date, as the desktop register says (none when unread).
         */
        suspend fun build(budget: JSONObject, reimbursements: Reimbursements = Reimbursements.None, needs: Uncategorized.Counts? = null, previous: RegisterIndex? = null): RegisterIndex {
            val context = currentCoroutineContext()
            val transactions = budget.optJSONArray("transactions")
            val entries = ArrayList<Entry>(transactions?.length() ?: 0)
            // Patches share immutable JSON records. Check the common stable-position case first,
            // and build a lookup only if a deletion, insertion or reorder shifted records.
            val byId by lazy { previous?.entries?.associateBy { it.id } }
            for (index in 0 until (transactions?.length() ?: 0)) {
                if (index % 128 == 0) context.ensureActive()
                val transaction = transactions?.optJSONObject(index) ?: continue
                val id = transaction.indexText("id")
                val back = reimbursements.of(transaction)?.takeIf { it.reimbursed > 0 }
                val reimbursement = reimbursements.isReimbursement(transaction)
                val missing = needs?.lines?.get(id).orEmpty()
                val prior = previous?.entries?.getOrNull(index)
                val old = if (prior == null || prior.id == id) prior else byId?.get(id)
                // Other records can change these engine-derived marks without changing the receipt.
                if (old != null && old.transaction === transaction && old.back == back &&
                    old.reimbursement == reimbursement && old.needsCategory == missing) {
                    entries.add(old)
                    continue
                }
                val splits = transaction.records("splits")
                val accountIds = accountIds(transaction, splits)
                val amount = transaction.optLong("amount")
                val amounts = accountIds.associateWith { registerAmount(transaction, it) }
                val memo = transaction.indexText("memo")
                val receiving = if (accountIds.size == 1) emptyMap() else
                    (accountIds - transaction.indexText("accountId")).associateWith { id ->
                        val sources = if (transaction.indexText("transferAccountId") == id)
                            listOfNotNull(transaction.optJSONObject("transferSource"))
                        else splits.filter { it.indexText("transferAccountId") == id }.mapNotNull { it.optJSONObject("transferSource") }
                        fun first(key: String) = sources.firstNotNullOfOrNull { it.indexText(key).takeIf(String::isNotBlank) }.orEmpty()
                        Side(first("memo").ifBlank { memo }, first("flag_color"))
                    }
                entries.add(Entry(transaction, id, transaction.indexText("date"), transaction.indexText("createdAt"),
                    transaction.indexText("payee").lowercase(Locale.ROOT), amount,
                    amounts, transaction.indexText("status"),
                    accountIds.associateWith { registerStatuses(transaction, it) }, transaction.optBoolean("approved", true),
                    Side(memo, transaction.indexText("flag")), receiving,
                    missing, back, reimbursement))
            }
            context.ensureActive()
            return RegisterIndex(entries)
        }
    }
}

private fun JSONObject.indexText(key: String, fallback: String = ""): String = if (isNull(key)) fallback else optString(key, fallback)
