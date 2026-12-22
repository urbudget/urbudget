package app.urbudget.nativeapp

import org.json.JSONObject
import java.time.LocalDate

/**
 * What a category needs this month, as YNAB shows it (desktop/src/CategoryRow.tsx categoryState):
 * the status picks the Available pill's colour, the progress fills the target bar.
 */
data class CategoryStatus(
    val needed: Long, val eventually: Long, val snoozed: Boolean, val credit: Boolean,
    /** Whole active target period, independent of this month's shortfall. */
    val progress: Int?,
    val indicator: String,
    /** credit, negative, underfunded, positive or zero. */
    val status: String,
)

/**
 * A row's target in the engine's words (domain.rs `TargetLine`): [kind] is needed, eventually,
 * moreThanNeeded, onTrack, funded or fullySpent; [text] keeps `{amount}` and `{date}` for the app to
 * write [amount] and [date] its own way.
 */
data class TargetLine(val kind: String, val text: String, val amount: Long?, val date: String?) {
    /** The sentence with [amountText] for its amount and its date as a deadline ("1 October"). */
    fun text(amountText: (Long) -> String, monthFirst: Boolean): String =
        fillPhrase(text, listOfNotNull(amount?.let(amountText)), emptyList(), listOfNotNull(date?.let { CategoryStatuses.deadline(it, monthFirst) }))
            .joinToString("") { it.text }
}

object CategoryStatuses {
    private fun JSONObject.long(key: String) = if (isNull(key)) 0L else optLong(key)

    /**
     * The row's state as the engine gives it (domain.rs `CategorySummary`): `status` for the pill,
     * `stillNeeded` (Needed with overspending, as the month's funding adds rows up), `eventually`
     * (an undated balance's rest), whether its target is snoozed, and the pill's reason and the target's progress.
     */
    fun of(summary: JSONObject?): CategoryStatus {
        val s = summary ?: JSONObject()
        val indicator = s.optString("availableIndicator").ifEmpty { "none" }
        val status = s.optString("status").ifEmpty { "zero" }
        val progress = if (s.isNull("targetProgress")) null else s.optInt("targetProgress").coerceIn(0, 100)
        return CategoryStatus(s.long("stillNeeded"), s.long("eventually"), s.optBoolean("snoozed"),
            status == "credit", progress, indicator, status)
    }

    /** The row's target in words, as the engine says it in its language, or null when it says nothing. */
    fun line(summary: JSONObject?): TargetLine? = summary?.optJSONObject("targetLine")?.let { l ->
        TargetLine(l.optString("kind"), l.optString("text"), if (l.isNull("amount")) null else l.optLong("amount"), if (l.isNull("date")) null else l.optString("date"))
    }

    /** A day of the month as an ordinal: "31st" in English; Arabic writes the number alone. */
    fun ordinal(n: Int): String {
        val form = if (n % 100 in 11..13) R.string.ordinal_other else when (n % 10) {
            1 -> R.string.ordinal_ends_1; 2 -> R.string.ordinal_ends_2; 3 -> R.string.ordinal_ends_3; else -> R.string.ordinal_other
        }
        return Words[form, n.toString()]
    }

    /** "2026-10-01" in a sentence: "October 1st" when dates go month first, else "1 October", in the interface's language. */
    fun deadline(iso: String, monthFirst: Boolean): String = runCatching {
        val date = LocalDate.parse(iso)
        val month = date.format(Money.pattern("MMMM"))
        if (monthFirst) Words[R.string.deadline_month_first, month, ordinal(date.dayOfMonth)] else Words[R.string.deadline_day_first, date.dayOfMonth.toString(), month]
    }.getOrDefault(iso)
}

/**
 * A linked loan goal's target as the engine works it out (crates/urbudget-core/src/funding.rs,
 * `effectiveTarget` on the month's row). It stores no amount (`target` is 0): its plan says what
 * the month costs, and it is edited in the planner. Whether a row has a target, whether it's
 * snoozed and what it holds beyond it are the row's own (`hasTarget`, `snoozed`, `removableSurplus`).
 */
object EffectiveTargets {
    private fun JSONObject.long(key: String) = if (isNull(key)) 0L else optLong(key)

    /** The engine's effective target for this month, if it has one (only linked loan goals do). */
    fun of(summary: JSONObject?): JSONObject? = summary?.optJSONObject("effectiveTarget")

    fun linked(category: JSONObject, summary: JSONObject? = null): Boolean =
        category.optJSONObject("goal")?.optString("goal_type") == "LOAN" || of(summary) != null

    /**
     * A6-F74: what this month's plan is made of, in order (paid, minimums, scheduled extra, extra):
     * with `amount` over them, they add up to it, less what an earlier month's transfer holds.
     */
    fun planParts(e: JSONObject): List<Pair<String, Long>> =
        listOf("paid", "required", "scheduledExtra", "unscheduledExtra").map { it to e.long(it) }.filter { it.second > 0 }

    /** Earlier months' unpaid installments (minimums and still-open scheduled transfers), asked for on top of the plan. */
    fun earlier(e: JSONObject): Long = e.long("arrears") + e.long("earlierScheduledExtra")

    /** The linked loans' account IDs. */
    fun loanIds(category: JSONObject): List<String> =
        category.optJSONObject("goal")?.optJSONArray("loanAccountIds")?.let { a -> (0 until a.length()).map(a::optString) } ?: emptyList()
}
