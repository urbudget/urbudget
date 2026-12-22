package app.urbudget.nativeapp

import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class PlanningMathTest {
    @org.junit.Before fun english() = EnglishWords.install()

    private fun schedule(id: String, next: String?, amount: Long, paused: Boolean = false) = JSONObject().put("id", id).put("paused", paused)
        .put("nextDate", next ?: JSONObject.NULL).put("transaction", JSONObject().put("amount", amount))

    @Test fun finishedSchedulesAreSkippedAndPausedOnesGoLast() {
        val list = listOf(schedule("late", "2026-12-01", -100), schedule("done", null, -100), schedule("blank", "", -1),
            schedule("paused", "2026-10-01", -100, paused = true), schedule("soon", "2026-10-22", 500))
        assertEquals(listOf("soon", "late", "paused"), upcomingSchedules(list).map { it.getString("id") })
    }

    @Test fun theSummaryIsTheEnginesNextThirtyDays() {
        val read = JSONObject("""{"today":"2026-10-21","through":"2026-11-20","active":5,"paused":1,"due":6,"goingOut":153000,"comingIn":400000,"accounts":[],"incomplete":false}""")
        assertEquals(ScheduleSummary(active = 5, paused = 1, dueSoon = 6, goingOut = 153_000, comingIn = 400_000), ScheduleSummary.of(read))
    }

    // The rate in effect is the engine's (loanSummary's and loanSchedule's `rate`, loans.rs `rate_at`).
    @Test fun spansRatesAndRateChanges() {
        assertEquals("0 months", span(0))
        assertEquals("1 month", span(1))
        assertEquals("2 years 3 months", span(27))
        assertEquals("1 year", span(12))
        assertEquals("4.125", rateText(4_125))
        assertEquals("6", rateText(6_000))
        assertEquals("5,25", rateText(5_250, ","))
        assertEquals(5_125, parseRateChange("5.125"))
        assertEquals(5_125, parseRateChange(" 5,125 % ", ","))
        assertEquals(0, parseRateChange("0"))
        assertEquals(1_000_000, parseRateChange("1000"))
        listOf("5.1234", "-1", "abc", "", "1000.001").forEach { text ->
            assertThrows(text, IllegalArgumentException::class.java) { parseRateChange(text) }
        }
    }
}
