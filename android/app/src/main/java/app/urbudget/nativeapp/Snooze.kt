package app.urbudget.nativeapp

import org.json.JSONObject

/** Snoozing a target for a month, as the engine has it (crates/urbudget-core/src/snooze.rs): the action, and what a month's row says of it. */
object Snooze {
    /** Snoozes a category's target for a month (this one or a later one), or ends that. */
    fun action(categoryId: String, month: String, on: Boolean): JSONObject =
        JSONObject().put("type", "snoozeTarget").put("categoryId", categoryId).put("month", month).put("snoozed", on)

    /** What a month's row offers: false to snooze it, true to end its snooze, null for neither (no target, one that hasn't started, a card's, or a month gone by). */
    fun isOn(row: JSONObject?): Boolean? = when (row?.optString("snooze")) { "on" -> true; "can" -> false; else -> null }

    /** Whether the row's target is a linked loan's plan, of which only the extra payment is snoozed. */
    fun isLoan(row: JSONObject?): Boolean = row?.optJSONObject("effectiveTarget") != null

    /** While it's snoozed, the month it asks again. */
    fun until(row: JSONObject?): String? = row?.takeIf { it.has("snoozedUntil") && !it.isNull("snoozedUntil") }?.optString("snoozedUntil")?.ifEmpty { null }

    /** The button's words for a month's row. [short] beside another button, where the month is plain. */
    fun label(on: Boolean, loan: Boolean, short: Boolean = false): Int = when {
        on -> R.string.end_snooze
        loan -> R.string.snooze_extra_payment
        short -> R.string.snooze
        else -> R.string.target_snooze
    }
}
