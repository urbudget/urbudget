package app.urbudget.nativeapp

/**
 * The engine's coded refusals (edit_review.rs's table): a code, then the sentence a person reads.
 * [of] reads the ones a sheet answers itself (edit_review.rs, reimburse.rs; brief 03b): nothing was
 * written, and the sheet reads afresh what would be and asks again. The repository reads the others
 * from the raw message (BudgetRepository's isConflict and needsReview, SqliteBudgetStorage's
 * StaleBudget). No code ever shows: [readable] takes it off where a message becomes something on
 * screen (BudgetViewModel's error, AssistantController's, a page's failure, FormError, and sync's
 * own failure sentences in SyncApproval.kt).
 */
internal object EngineCodes {
    /** What a preview showed no longer holds: the budget moved on since it was read. */
    const val STALE = "STALE_PREVIEW:"
    /** Money back fits the deposit only with less detail, which needs the person's consent. */
    const val REDUCED = "CONFIRM_REDUCED_DETAIL:"

    /**
     * Any code, known here or not (UPDATE_REQUIRED:, CONFLICT:, CONFIRM_RECONCILED:…), by the iPhone's
     * rule (BudgetStore.readable): capitals and underscores, then ": ". "Note: rent" isn't one.
     */
    private val coded = Regex("^[A-Z_]{3,}: ")

    /** The code a message starts with, or null. */
    fun of(message: String?): String? = message?.let { m -> listOf(STALE, REDUCED).firstOrNull { m.startsWith(it) } }

    /** The message as the person reads it: the sentence after its code. */
    fun readable(message: String): String = message.replaceFirst(coded, "")
}
