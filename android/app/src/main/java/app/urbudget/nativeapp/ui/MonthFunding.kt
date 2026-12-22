package app.urbudget.nativeapp.ui

import org.json.JSONObject

/**
 * What the month's targets add up to (Request 68): the engine's `monthFunding` (domain.rs
 * `MonthFunding`), over the budget's shown categories, from the same figures as each row's bar.
 * - [required] and [funded]: what the month's active targets ask and how much of that money has
 *   funded, each target's funding capped at what it asks, over [targets] targets, [met] of them in full.
 * - [needed]: what the month still needs, overspending included, as the rows say it.
 * - [overspent] over [overspentCount] categories, and [extra] held beyond what [extraCount]
 *   categories need, counted as the Overspent and Overfunded views count them.
 * - [monthTargets]: what the month's targets come to, beside the month's [expectedIncome] (null when
 *   none is set) and what that leaves after them, [leftAfterTargets] (below zero when they ask more).
 * - [percent]: how much of what the targets ask is funded, rounded down; 100 when they ask nothing.
 */
internal data class MonthFunding(
    val required: Long, val funded: Long, val targets: Int, val met: Int, val needed: Long,
    val overspent: Long, val overspentCount: Int, val extra: Long, val extraCount: Int, val monthTargets: Long,
    val percent: Int, val expectedIncome: Long?, val leftAfterTargets: Long?,
)

/** The month's [MonthFunding], as the engine works it out with the month's summary. */
internal fun monthFunding(summary: JSONObject): MonthFunding {
    val f = summary.optJSONObject("monthFunding") ?: JSONObject()
    return MonthFunding(f.optLong("required"), f.optLong("funded"), f.optInt("targets"), f.optInt("met"),
        f.optLong("needed"), f.optLong("overspent"), f.optInt("overspentCount"), f.optLong("extra"),
        f.optInt("extraCount"), f.optLong("monthTargets"), f.optInt("percent"),
        f.optLong("expectedIncome").takeUnless { f.isNull("expectedIncome") }, f.optLong("leftAfterTargets").takeUnless { f.isNull("leftAfterTargets") })
}
