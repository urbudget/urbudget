package app.urbudget.nativeapp

/**
 * The engine's coded refusals that a sheet answers itself (edit_review.rs, reimburse.rs; brief
 * 03b): nothing was written, and the sheet reads afresh what would be and asks again. The code
 * never shows: messages lose it before they reach the screen.
 */
internal object EngineCodes {
    /** What a preview showed no longer holds: the budget moved on since it was read. */
    const val STALE = "STALE_PREVIEW:"
    /** Money back fits the deposit only with less detail, which needs the person's consent. */
    const val REDUCED = "CONFIRM_REDUCED_DETAIL:"

    private val coded = Regex("^(STALE_PREVIEW|CONFIRM_REDUCED_DETAIL): ")

    /** The code a message starts with, or null. */
    fun of(message: String?): String? = message?.let { m -> listOf(STALE, REDUCED).firstOrNull { m.startsWith(it) } }

    /** The message as the person reads it. */
    fun readable(message: String): String = message.replaceFirst(coded, "")
}
