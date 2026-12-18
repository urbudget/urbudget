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

/** A target in words: an amount that leads the sentence (if any) and the rest. */
data class TargetWords(val amount: Long?, val words: String) {
    /** The whole line, with the amount written as [amountText] where the language puts it. */
    fun text(amountText: String): String = if (amount == null) words else Words[R.string.target_amount_words, amountText, words]
}

object CategoryStatuses {
    private fun JSONObject.long(key: String) = if (isNull(key)) 0L else optLong(key)

    fun of(category: JSONObject, summary: JSONObject?, month: String): CategoryStatus {
        val s = summary ?: JSONObject()
        // The month's version of the target (Request 59): a change's, when one is in effect.
        val goal = TargetChanges.inMonth(category, s).optJSONObject("goal")
        val snoozed = EffectiveTargets.snoozed(category, s, month)
        val balanceTarget = goal?.optString("goal_type") == "TB"
        val available = s.long("available")
        val target = EffectiveTargets.amount(category, s)
        val hasTarget = EffectiveTargets.has(category, s)
        val commitments = maxOf(0L, -available, s.long("upcoming") - available)
        // Snoozing suppresses the target, not scheduled payments or money already overspent. An
        // undated balance asks for nothing this month: what it lacks is `eventually`.
        val needed = if (snoozed || balanceTarget) commitments else maxOf(commitments, if (s.has("needed")) s.long("needed") else if (hasTarget) target - s.long("assigned") else 0L)
        val creditOverspending = s.long("creditOverspending")
        val credit = available < 0 && creditOverspending >= -available
        val required = s.long("targetFundingRequired")
        val funded = s.long("targetFundingFunded")
        val progress = when {
            !hasTarget || snoozed -> null
            !s.isNull("targetProgress") -> s.optInt("targetProgress").coerceIn(0, 100)
            // Older summaries have only this month's amounts.
            !s.has("availableIndicator") && required > 0 -> (funded.toDouble() * 100 / required).coerceIn(0.0, 100.0).toInt()
            else -> null
        }
        val eventually = if (balanceTarget && progress != null) maxOf(0L, required - maxOf(0L, funded)) else 0L
        val indicator = s.optString("availableIndicator").ifEmpty {
            when {
                credit -> "credit"
                available < 0 -> "cash"
                commitments > 0 -> "scheduled"
                snoozed -> "snoozed"
                progress == null -> "none"
                progress == 100 -> "met"
                else -> "progress"
            }
        }
        val status = when {
            credit -> "credit"
            available < 0 -> "negative"
            needed > 0 -> "underfunded"
            available > 0 -> "positive"
            else -> "zero"
        }
        return CategoryStatus(needed, eventually, snoozed, credit, progress, indicator, status)
    }

    /**
     * "120.00 needed by the 31st", "20.00 more needed by 1 October", "45.00 more needed this month",
     * "2,000.00 more needed eventually", or "Funded" / "Fully spent" once the month's target is met.
     */
    fun targetWords(category: JSONObject, summary: JSONObject?, state: CategoryStatus, monthFirst: Boolean,
                    today: String = LocalDate.now().toString()): TargetWords? {
        val s = summary ?: JSONObject()
        val available = s.long("available")
        if (state.status == "underfunded") {
            val due = if (state.indicator == "scheduled") null else s.optJSONObject("targetDue")
            val more = available > 0 || (if (s.has("targetFundingFunded")) s.long("targetFundingFunded") else s.long("assigned")) > 0
            // A linked loan target is due at its earliest unpaid installment, a missed one too: once that
            // date has gone by it's past due, not a deadline ahead (A6-F12).
            val pastDue = due != null && EffectiveTargets.of(s)?.optBoolean("overdue") == true && due.optString("date") < today
            val words = when {
                due == null -> Words[if (more) R.string.target_more_needed_this_month else R.string.target_needed_this_month]
                pastDue -> Words[if (more) R.string.target_more_needed_past_due else R.string.target_needed_past_due, deadline(due.optString("date"), monthFirst)]
                due.optBoolean("monthly") -> Words[if (more) R.string.target_more_needed_by_day else R.string.target_needed_by_day,
                    ordinal(due.optString("date").drop(8).take(2).toIntOrNull() ?: 1)]
                else -> Words[if (more) R.string.target_more_needed_by_date else R.string.target_needed_by_date, deadline(due.optString("date"), monthFirst)]
            }
            return TargetWords(state.needed, words)
        }
        if (state.status == "negative" || state.status == "credit") return null
        if (state.eventually > 0) return TargetWords(state.eventually, Words[if (available > 0) R.string.target_more_needed_eventually else R.string.target_needed_eventually])
        if (!EffectiveTargets.has(category, s) || state.snoozed || state.progress == null) return null
        if (state.progress < 100) return TargetWords(null, Words[R.string.widget_status_on_track])
        if (available > 0) return TargetWords(null, Words[R.string.target_funded])
        return if (s.long("activity") < 0) TargetWords(null, Words[R.string.target_fully_spent]) else null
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
 * A category's target as the engine works it out (crates/urbudget-core/src/funding.rs,
 * desktop/src/effectiveTarget.ts). A linked loan goal stores no amount (`target` is 0): its plan
 * says what the month costs, and it is edited in the planner. Use these instead of the stored
 * amount to decide whether there's a target, whether it's snoozed and whether it's overfunded.
 * Each reads the month's version of the target ([TargetChanges.inMonth], Request 59) from the row.
 */
object EffectiveTargets {
    private fun JSONObject.long(key: String) = if (isNull(key)) 0L else optLong(key)

    /** The engine's effective target for this month, if it has one (only linked loan goals do). */
    fun of(summary: JSONObject?): JSONObject? = summary?.optJSONObject("effectiveTarget")

    fun linked(category: JSONObject, summary: JSONObject? = null): Boolean =
        category.optJSONObject("goal")?.optString("goal_type") == "LOAN" || of(summary) != null

    fun has(category: JSONObject, summary: JSONObject? = null): Boolean = monthly(category, summary) > 0 || linked(category, summary)

    /** What it asks for this month: the installments for a linked goal, else the month's amount. */
    fun amount(category: JSONObject, summary: JSONObject?): Long = of(summary)?.long("amount") ?: monthly(category, summary)

    /** A linked goal's snooze drops only its voluntary extra: an uncovered minimum stays visible. A change is snoozed on its own goal. */
    fun snoozed(category: JSONObject, summary: JSONObject?, month: String): Boolean {
        of(summary)?.let { return it.optBoolean("snoozed") && it.long("unmetRequired") == 0L }
        val shown = TargetChanges.inMonth(category, summary)
        return shown.long("target") > 0 && shown.optJSONObject("goal")?.optString("goal_snoozed_at")?.startsWith(month) == true
    }

    /** Reduce Overfunding has something to take: a linked goal's removable surplus, else Available beyond the month's target. */
    fun overfunded(category: JSONObject, summary: JSONObject): Boolean =
        of(summary)?.let { it.long("removableSurplus") > 0 } ?: monthly(category, summary).let { target -> target > 0 && summary.long("available") > target }

    /** The stored amount of the month's version of the target: a change's when its row says one is in effect, else the category's. */
    private fun monthly(category: JSONObject, summary: JSONObject?): Long =
        TargetChanges.inRow(summary)?.target ?: category.long("target")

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
