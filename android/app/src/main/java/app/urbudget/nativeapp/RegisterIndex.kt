package app.urbudget.nativeapp

import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import org.json.JSONObject
import java.util.Locale

/** Read-only presentation index, prepared on a worker once per published budget snapshot. */
internal class RegisterIndex private constructor(private val entries: List<Entry>) {
    data class Side(val memo: String, val flag: String, val terms: List<String>)

    data class Entry(
        val transaction: JSONObject, val id: String, val date: String, val created: String,
        val payeeOrder: String, val amount: Long, val accountAmounts: Map<String, Long>,
        val status: String, val accountStatuses: Map<String, List<String>>, val approved: Boolean,
        val categories: Set<String>, val searchFields: List<String>,
        val primary: Side, val receiving: Map<String, Side>,
        /** Which lines need a category (desktop's uncategorized rule), by split index. */
        val needsCategory: Set<Int> = emptySet(),
        /** An expense that has had money back: what it spent and what came back (Reimbursements). */
        val back: Reimbursements.Back? = null,
        /** Money in that pays something back. */
        val reimbursement: Boolean = false,
        /** Each categorized line's category with the subcategory it counts under there ([pair]; none for a plain line). */
        val pairs: Set<String> = emptySet(),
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

    suspend fun matching(filter: Filter): List<Entry> {
        val context = currentCoroutineContext()
        context.ensureActive()
        if (filter.invalidAmount) return emptyList()
        val found = ArrayList<Entry>()
        val terms = filter.search.trim().split(Regex("\\s+")).filter { it.isNotBlank() }
        entries.forEachIndexed { index, row ->
            if (index % 256 == 0) context.ensureActive()
            if (filter.account.isNotEmpty() && filter.account !in row.accountAmounts) return@forEachIndexed
            val statuses = if (filter.account.isBlank()) listOf(row.status) else row.accountStatuses[filter.account].orEmpty()
            when (filter.status) {
                "" -> Unit
                "approval" -> if (row.approved) return@forEachIndexed
                "notReconciled" -> if ("reconciled" in statuses) return@forEachIndexed
                else -> if (filter.status !in statuses) return@forEachIndexed
            }
            if (filter.category.isNotEmpty() && filter.category !in row.categories) return@forEachIndexed
            // A child narrows its own category's lines, never widens: without a category it finds nothing.
            if (filter.subcategory.isNotEmpty() &&
                pair(filter.category, filter.subcategory.takeUnless { it == SubcategoryChoice.PLAIN }) !in row.pairs) return@forEachIndexed
            val side = row.side(filter.account)
            when (filter.flag) {
                "" -> Unit
                "__any" -> if (side.flag.isEmpty()) return@forEachIndexed
                "__none" -> if (side.flag.isNotEmpty()) return@forEachIndexed
                else -> if (side.flag != filter.flag) return@forEachIndexed
            }
            if (filter.from.isNotBlank() && row.date < filter.from || filter.through.isNotBlank() && row.date > filter.through) return@forEachIndexed
            // Amounts match by size, so a range finds outflows and inflows alike, as on the desktop.
            val size = kotlin.math.abs(row.amountFor(filter.account))
            if (filter.minimum != null && size < kotlin.math.abs(filter.minimum) || filter.maximum != null && size > kotlin.math.abs(filter.maximum)) return@forEachIndexed
            // Every word must appear in some field.
            if (terms.isNotEmpty() && terms.any { term ->
                row.searchFields.none { it.contains(term, ignoreCase = true) } &&
                    side.terms.none { it.contains(term, ignoreCase = true) }
            }) return@forEachIndexed
            found.add(row)
        }
        return sorted(found, filter.order, filter.account)
    }

    /**
     * The shared matcher's members (Request 57, `register_query`): the receipts in [members] that
     * this register's account shows, in [order]. Membership is the matcher's; the account scope, the
     * order and the drawing stay here.
     */
    suspend fun select(members: Set<String>, account: String, order: String): List<Entry> {
        val context = currentCoroutineContext()
        val found = ArrayList<Entry>(minOf(members.size, entries.size))
        entries.forEachIndexed { index, row ->
            if (index % 1024 == 0) context.ensureActive()
            if (row.id in members && (account.isEmpty() || account in row.accountAmounts)) found.add(row)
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
        /** A line's category and subcategory as [Entry.pairs] keeps them. */
        fun pair(category: String, child: String?) = "$category\u0000${child.orEmpty()}"

        /**
         * The words a row's money-back label says (Request 57: "Reimbursed" on spending with money back,
         * in full or in part, "Reimbursement" on money in that pays something back), in the app's language
         * and in English, as the shared matcher reads them (matcher.rs `Labels`), for the register's own
         * filter where the matcher isn't asked. English alone until the app's words are loaded.
         */
        fun moneyBackWords(): Pair<String, String> {
            val loaded = Words.source != null
            val reimbursed = if (loaded) listOf(Words[R.string.reimburse_chip_full], Words[R.string.reimburse_chip_partial, ""].trim()) else emptyList()
            val reimbursement = if (loaded) listOf(Words[R.string.reimburse_chip_deposit]) else emptyList()
            return (reimbursed + "Reimbursed").joinToString("\n") to (reimbursement + "Reimbursement").joinToString("\n")
        }

        /** [reimbursements]: what has come back for each expense in [budget], when it's been worked out already. */
        suspend fun build(budget: JSONObject, reimbursements: Reimbursements = Reimbursements.of(budget)): RegisterIndex {
            val context = currentCoroutineContext()
            val accounts = budget.records("accounts").associate { it.indexText("id") to it.indexText("name") }
            val categories = budget.records("categories").associate { it.indexText("id") to it.indexText("name") }
            // What a line is doesn't wait for its date: spending dated later needs a category too (the
            // counts wait until it has happened), as the engine and the desktop register say.
            val uncategorized = Uncategorized(budget, "9999-12-31")
            val children = SubcategoryIndex.of(budget)
            val (reimbursedWords, reimbursementWords) = moneyBackWords()
            val transactions = budget.optJSONArray("transactions")
            val entries = ArrayList<Entry>(transactions?.length() ?: 0)
            for (index in 0 until (transactions?.length() ?: 0)) {
                if (index % 128 == 0) context.ensureActive()
                val transaction = transactions?.optJSONObject(index) ?: continue
                val splits = transaction.records("splits")
                val accountIds = buildSet {
                    add(transaction.indexText("accountId"))
                    transaction.indexText("transferAccountId").takeIf { !transaction.isNull("transferAccountId") && it.isNotBlank() }?.let(::add)
                    splits.forEach { part -> part.indexText("transferAccountId").takeIf { !part.isNull("transferAccountId") && it.isNotBlank() }?.let(::add) }
                }
                val needs = HashSet<Int>()
                val tags = buildSet {
                    splits.forEachIndexed { i, part ->
                        // A category wins over a mark left from before it was given one.
                        if (uncategorized.unassigned(transaction, part)) add("__rta")
                        val category = part.indexText("categoryId").takeUnless { part.isNull("categoryId") || it.isBlank() }
                        if (category != null) add(category)
                        // "Uncategorized" means what desktop counts: money leaving the budget with no category.
                        if (uncategorized.needs(transaction, part)) { add("__none"); needs.add(i) }
                    }
                }
                // The child each line counts under, where it holds (a stale or another category's counts as plain).
                val lineChildren = splits.map { part -> (children.resolve(transaction, part) as? SubcategoryResolution.Valid)?.subcategory }
                val pairs = splits.mapIndexedNotNullTo(HashSet()) { i, part ->
                    part.indexText("categoryId").takeUnless { part.isNull("categoryId") || it.isBlank() }?.let { pair(it, lineChildren[i]?.id) }
                }
                val amount = transaction.optLong("amount")
                val amounts = accountIds.associateWith { registerAmount(transaction, it) }
                val memo = transaction.indexText("memo")
                fun side(text: String, flag: String, value: Long): Side {
                    val size = kotlin.math.abs(value)
                    // The figure as typed: an ordinary space where the display keeps the code on its line.
                    return Side(text, flag, listOf(text, Money.editable(size), Money.exact(size, budget.optString("currency")).replace(Money.CodeSpace, " ")))
                }
                val receiving = if (accountIds.size == 1) emptyMap() else
                    (accountIds - transaction.indexText("accountId")).associateWith { id ->
                        val sources = if (transaction.indexText("transferAccountId") == id)
                            listOfNotNull(transaction.optJSONObject("transferSource"))
                        else splits.filter { it.indexText("transferAccountId") == id }.mapNotNull { it.optJSONObject("transferSource") }
                        fun first(key: String) = sources.firstNotNullOfOrNull { it.indexText(key).takeIf(String::isNotBlank) }.orEmpty()
                        side(first("memo").ifBlank { memo }, first("flag_color"), amounts.getValue(id))
                    }
                val back = reimbursements.of(transaction)?.takeIf { it.reimbursed > 0 }
                val reimbursement = reimbursements.isReimbursement(transaction)
                entries.add(Entry(transaction, transaction.indexText("id"), transaction.indexText("date"), transaction.indexText("createdAt"),
                    transaction.indexText("payee").lowercase(Locale.ROOT), amount,
                    amounts, transaction.indexText("status"),
                    accountIds.associateWith { registerStatuses(transaction, it) }, transaction.optBoolean("approved", true), tags,
                    listOf(transaction.indexText("payee"), transaction.indexText("date"),
                        accounts[transaction.indexText("accountId")].orEmpty(), accounts[transaction.indexText("transferAccountId")].orEmpty(),
                        splits.withIndex().joinToString(" ") { (i, it) -> "${categories[it.indexText("categoryId")].orEmpty()} ${lineChildren[i]?.name.orEmpty()} ${it.indexText("memo")} ${it.indexText("payee")}" }) +
                        // The words its money-back label says, on every side, as the shared matcher reads them.
                        listOfNotNull(reimbursedWords.takeIf { back != null }, reimbursementWords.takeIf { reimbursement }),
                    side(memo, transaction.indexText("flag"), amount), receiving,
                    needs, back, reimbursement, pairs))
            }
            context.ensureActive()
            return RegisterIndex(entries)
        }
    }
}

private fun JSONObject.indexText(key: String, fallback: String = ""): String = if (isNull(key)) fallback else optString(key, fallback)
