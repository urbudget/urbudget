package app.urbudget.nativeapp

import kotlinx.coroutines.CompletableDeferred
import org.json.JSONArray
import org.json.JSONObject

// Brief 01 (Requests 35, 36, 50): the review of an edit that needs the person's approval before
// it's saved (edit_review.rs), as the desktop and iPhone show it: the first use of the newer budget
// format, and changes to reconciled entries of an account that asks first (F05). The engine refuses
// such an edit with CONFIRM_UPGRADE: or CONFIRM_RECONCILED:; the repository asks for its review
// (`edit_preview`, or `history_peek` for Undo and Redo) and makes it again with the review's key
// once approved. STALE_PREVIEW: means it changed since: it's reviewed and asked again.

/** What the person chose: save with the review's key, keep things as they are, or (a budget the old sync keeps) go to the account's move to the new sync. */
enum class ReviewAnswer { APPROVE, LATER, MOVE }

/** A change waiting on its review, shown over everything (ui/EditReviewDialog.kt) until [answer] is given. */
class PendingReview(val review: JSONObject, val budgetName: String, val currency: String, val monthFirst: Boolean, val oldSync: Boolean,
                    internal val answer: CompletableDeferred<ReviewAnswer>)

/** The person chose not to save a change that needed approval: nothing was saved, and nothing moved. */
class ReviewDeclined(val answer: ReviewAnswer) : RuntimeException(Words[R.string.review_not_saved])

/**
 * Brief 01 wave 3: the change Later (or Cancel, or the move to the new sync) at its review left
 * unsaved, kept for its message's Try again, as the desktop keeps one in Redo and the iPhone's
 * sheet stays open with it. Each declined change gets a number; Try again sends the newest once
 * and is reviewed again. Another budget, or this one's content replaced, forgets it.
 */
internal class DeclinedChanges {
    private var kept: (suspend () -> Unit)? = null
    /** What had been saved, and on which budget, when the kept change was declined. */
    private var keptMark: Any? = null
    /** The newest declined change's number. */
    var newest = 0L
        private set

    /** Keeps [change], in place of any older one: the number its message's Try again gives back. [mark] is what's saved now. */
    fun decline(change: suspend () -> Unit, mark: Any? = null): Long { kept = change; keptMark = mark; return ++newest }

    /**
     * The change to send again for the message numbered [number], once: none for an older message,
     * once tried or forgotten, or once something else was saved since ([mark] differs), as on the
     * desktop and the iPhone: an Undo made again then would take back another change.
     */
    fun take(number: Long, mark: Any? = null): (suspend () -> Unit)? =
        if (number == newest && mark == keptMark) kept.also { kept = null } else null

    fun forget() { kept = null }
}

object EditReview {
    /** Bank connection and brokerage imports: they answer with `{review}`, nothing saved, when they need approval. */
    val reviewedImports = setOf("simplefin_import", "ibkr_apply", "ibkr_import")

    /**
     * An import's reply until it's saved: a reply that is a review is shown ([ask]); approved, the
     * import is sent again ([send]) with the review's key as `approval`, and asked again if that
     * review went stale; declined, nothing is saved and [ReviewDeclined] is thrown.
     */
    suspend fun untilApproved(first: Any?, request: JSONObject, ask: suspend (JSONObject) -> ReviewAnswer, send: (JSONObject) -> Any?): Any? {
        var reply = first
        while (true) {
            val review = (reply as? JSONObject)?.optJSONObject("review") ?: return reply
            val answer = ask(review)
            if (answer != ReviewAnswer.APPROVE) throw ReviewDeclined(answer)
            request.put("approval", JSONObject().put("previewKey", review.optString("previewKey")))
            reply = send(request)
        }
    }

    /**
     * The open budget is synced by the old sync (protocol 1), so the newer format waits for the
     * account's move to the new sync: signed in, not on the new sync, and this budget in the last
     * sync's report as one that syncs.
     */
    fun oldSync(status: JSONObject, budget: String): Boolean {
        if (status.optString("email").isBlank()) return false
        val sync = status.optJSONObject("sync") ?: return false
        if (sync.optInt("protocol") == 2) return false
        val budgets = sync.optJSONObject("last")?.optJSONArray("budgets") ?: return false
        return (0 until budgets.length()).map { budgets.getJSONObject(it) }
            .any { it.optString("id") == budget && it.optString("state") !in setOf("local_only", "cloud_only") }
    }

    fun reason(key: String): String = when (key) {
        "subcategories" -> Words[R.string.review_reason_subcategories]
        "loanPlans" -> Words[R.string.review_reason_loan_plans]
        "loanPayments" -> Words[R.string.review_reason_loan_payments]
        "loanHistory" -> Words[R.string.review_reason_loan_history]
        "loanPauses" -> Words[R.string.review_reason_loan_pauses]
        "reconciledProtection" -> Words[R.string.review_reason_reconciled]
        else -> genericLine(key, true) ?: key
    }

    /** A short line for what this build doesn't know yet (an impact field brief 05 adds, a review section of another owner): its name in words, and a count or nothing. */
    fun genericLine(key: String, value: Any?): String? {
        val words = buildString {
            for (character in key) {
                if (character.isUpperCase() && isNotEmpty()) append(' ')
                append(character.lowercaseChar())
            }
        }
        val name = words.replaceFirstChar { it.uppercaseChar() }
        return when (value) {
            true -> name
            is JSONArray -> if (value.length() == 0) null else "$name: ${Money.count(value.length().toLong())}"
            is Int, is Long -> "$name: ${Money.count((value as Number).toLong())}"
            is String -> value.ifBlank { null }?.let { "$name: $it" }
            is JSONObject -> if (value.length() == 0) null else name
            else -> null
        }
    }

    /**
     * What an account's close, reopen or type change touches beyond the account
     * (`accountUpdatePreview`), as lines to show before it's saved; fields this build doesn't know
     * are shown plainly. Empty when it touches nothing else.
     */
    fun impactLines(impact: JSONObject, budget: JSONObject): List<String> {
        val lines = mutableListOf<String>()
        val schedules = impact.optJSONArray("schedules")?.let { ids -> (0 until ids.length()).map { ids.optString(it) } }.orEmpty()
        if (schedules.isNotEmpty()) {
            val names = schedules.mapNotNull { id -> budget.records("schedules").firstOrNull { it.optString("id") == id }?.optJSONObject("transaction")?.optString("payee") }
                .filter { it.isNotBlank() }
            // The names in the language's own list ("Rent، Salary و…" in Arabic), each keeping its direction.
            lines += if (names.isEmpty()) Words[R.string.review_impact_schedules] else Words[R.string.review_impact_schedules_named, Words.list(names.map(Money::own))]
        }
        // The payoff plans the account is the loan or the payment source of, as a sentence to translate.
        impact.optJSONArray("loans")?.length()?.takeIf { it > 0 }?.let { lines += Words.count(R.plurals.review_impact_loans, it.toLong()) }
        if (impact.optBoolean("loanTerms")) lines += Words[R.string.review_impact_loan_terms]
        val before = impact.optBoolean("loanCapableBefore")
        val after = impact.optBoolean("loanCapableAfter")
        if (before && !after) lines += Words[R.string.review_impact_loan_off]
        if (!before && after) lines += Words[R.string.review_impact_loan_on]
        impact.optJSONArray("paymentCategory")?.takeIf { it.length() == 2 }?.let { lines += Words[R.string.review_impact_payment_renamed, it.optString(1)] }
        if (impact.optBoolean("paymentCategoryAdded")) lines += Words[R.string.review_impact_payment_added]
        val known = setOf("paymentCategory", "paymentCategoryAdded", "loanCapableBefore", "loanCapableAfter", "loanTerms", "schedules", "loans")
        for (key in impact.keys().asSequence().filter { it !in known }.sorted()) genericLine(key, impact.opt(key))?.let { lines += it }
        return lines
    }
}
