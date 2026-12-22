package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

/** Which rows posting due schedules first moves to Scheduled: the desktop's `scheduledAhead` (types.ts). */
class ScheduledAheadTest {
    private val today = "2026-12-21"
    private fun row(id: String, date: String = "2026-12-24") = JSONObject().put("id", id).put("date", date).put("status", "uncleared")
        .put("splits", JSONArray().put(JSONObject().put("amount", -500)))

    @Test fun onlyARowTypedInForADayAheadAndNothingOfItClearedMovesToScheduled() {
        val rows = listOf(
            row("ahead"),
            row("today", date = today),
            row("past", date = "2026-12-01"),
            row("imported").put("hasImportSource", true),
            row("banked").put("bankImportIds", JSONArray().put("b1")),
            row("withSource").put("source", JSONObject()),
            row("scheduled:s1:2026-12-24"),
            row("loan-interest:l1:2026-12"),
            row("loan-charge:l1:2026-12"),
            row("charge").put("loanCharge", JSONObject()),
            row("interest").put("loanInterest", true),
            row("cleared").put("status", "cleared"),
            row("transferCleared").put("transferStatus", "cleared"),
            row("splitTransferCleared").put("splits", JSONArray().put(JSONObject().put("transferAccountId", "card").put("transferStatus", "reconciled"))),
            row("splitTransfer").put("splits", JSONArray().put(JSONObject().put("transferAccountId", "card"))),
        )
        assertEquals(listOf("ahead", "splitTransfer"), rows.filter { scheduledAhead(it, today) }.map { it.getString("id") })
    }
}
