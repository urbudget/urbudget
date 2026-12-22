package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import org.json.JSONArray
import org.json.JSONObject
import java.time.YearMonth

// Brief 07: how the Forecast counts a target (F11), and Underfunded kept to the money there is
// (F08), as the Android editors use them. The engine decides (forecast_treatment.rs,
// quick_assign.rs); these put its answers into words and into the changes saved.

/** "Everyday spending" or "Money set aside": a saved or automatic treatment's name. */
internal fun forecastTreatmentName(treatment: String): String =
    Words[if (treatment == "setAside") R.string.forecast_treatment_set_aside else R.string.forecast_treatment_everyday]

/**
 * What the saved choice becomes when the target is saved with [choice], from the engine's
 * `forecastTreatment` read of that target; null for no change (desktop forecastTreatment.ts).
 */
internal fun forecastTreatmentToSave(read: JSONObject?, choice: String): String? {
    if (read == null) return null
    // A choice the target can't keep goes with the old target.
    if (read.optBoolean("stale")) return "automatic"
    val saved = read.optString("saved")
    // A dormant choice can only be reset.
    if (!read.optBoolean("offer")) return if (saved.isNotEmpty() && choice == "automatic") "automatic" else null
    return if (choice == saved.ifEmpty { "automatic" }) null else choice
}

/** Why Automatic counts the target as it does, then what [choice] does now; or why a saved choice doesn't count now. */
internal fun forecastTreatmentHelp(read: JSONObject, choice: String, currency: String): String {
    val saved = read.optString("saved")
    val suppressed = read.optString("suppressed")
    if (saved.isNotEmpty() && suppressed.isNotEmpty()) {
        return Words[when (suppressed) {
            "schedule" -> R.string.forecast_treatment_dormant_schedule
            "loan" -> R.string.forecast_treatment_dormant_loan
            else -> R.string.forecast_treatment_dormant_hidden
        }, forecastTreatmentName(saved)]
    }
    val why = Words[when (read.optString("automaticReason")) {
        "savingsGroup" -> R.string.forecast_treatment_why_savings
        "spendingGroup" -> R.string.forecast_treatment_why_spending
        else -> R.string.forecast_treatment_why_need
    }]
    return when (read.optString("supersededBy")) {
        "history" -> "$why ${Words[R.string.forecast_treatment_history]}"
        "typed" -> "$why ${Words[R.string.forecast_treatment_typed, money(read.optLong("everyday"), currency)]}"
        else -> {
            val options = read.optJSONArray("options") ?: JSONArray()
            val option = (0 until options.length()).map { options.getJSONObject(it) }.firstOrNull { it.optString("treatment") == choice }
            if (option == null || option.optLong("delta") == 0L) why
            else "$why ${Words[R.string.forecast_treatment_suggested, money(option.optLong("suggested"), currency)]}"
        }
    }
}

/** The `forecastTreatment` read for a category, about the target the editor's [form] would save when given (targetForm). */
internal fun forecastTreatmentParams(categoryId: String, today: String, form: JSONObject?): JSONObject =
    JSONObject().put("categoryId", categoryId).put("today", today).put("form", form)

/** Selected Underfunded's figures (quick_assign.rs `underfundedPreview`), as of this month. */
internal fun underfundedPreviewParams(month: String, categories: List<String>, limit: Boolean): JSONObject =
    JSONObject().put("month", month).put("categories", JSONArray(categories)).put("limitToAvailable", limit)
        .put("asOfMonth", YearMonth.now().toString())

/**
 * What a confirmed Underfunded checks (`expectedFunding`), as its preview (`autoAssignPreview`) has
 * it: what could be assigned safely before, and later months' figures after, since a zero
 * Unassigned total can still have a deficit in a later month.
 */
internal fun fundingConfirmation(preview: JSONObject): JSONObject =
    JSONObject().put("capacity", preview.getLong("capacity")).put("futureReadyToAssign", preview.getLong("futureReadyToAssign"))
        .put("futureShortfalls", preview.getJSONArray("futureShortfalls"))
