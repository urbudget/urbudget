package app.urbudget.nativeapp

import org.json.JSONObject

/**
 * The engine's `date_presets` replies for the days these tests open views on, as
 * `search::query::presets` gives them (its rule is tested there: `presets_work_out_against_the_day`,
 * `every_preset_is_listed_with_its_days_and_months`). A day not here has no presets.
 */
internal object EnginePresets {
    private fun month(first: String, last: String) = """{"preset":"thisMonth","from":"$first","to":"$last","fromMonth":"${first.take(7)}","toMonth":"${last.take(7)}"}"""
    private val replies = mapOf(
        "2026-12-15" to month("2026-12-01", "2026-12-31"),
        "2026-12-17" to month("2026-12-01", "2026-12-31"),
        "2027-01-01" to month("2027-01-01", "2027-01-31"),
        "2027-01-15" to month("2027-01-01", "2027-01-31"),
    )

    /** Has [DatePresets] ask here. */
    fun install() {
        DatePresets.forget()
        DatePresets.ask = { day ->
            val all = """{"preset":"all","from":null,"to":null,"fromMonth":null,"toMonth":null}"""
            JSONObject("""{"presets":[${listOfNotNull(replies[day], all).joinToString(",")}]}""")
        }
    }
}
