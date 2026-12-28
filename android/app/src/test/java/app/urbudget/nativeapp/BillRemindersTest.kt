package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import java.time.ZoneId
import java.time.ZonedDateTime

/** When the bills' reminder comes and what it says (BillReminders.kt). */
class BillRemindersTest {
    @Before fun english() {
        EnglishWords.install()
        Money.configure(JSONObject().put("currency", "USD"))
    }

    private val riyadh = ZoneId.of("Asia/Riyadh")
    private fun at(day: Int, hour: Int, minute: Int = 0) = ZonedDateTime.of(2026, 12, day, hour, minute, 0, 0, riyadh)
    private val nine = BillReminder(BillLead.BEFORE)

    @Test fun remindersAreOffAndAtNineUntilChosen() {
        assertEquals(BillReminder(BillLead.OFF, 9, 0), BillReminder.of(null, null, null))
        assertFalse(BillReminder().on)
        assertEquals(BillReminder(BillLead.THREE, 7, 30), BillReminder.of("3", 7, 30))
        // What a later version kept, or nonsense: off, and the usual time.
        assertEquals(BillReminder(), BillReminder.of("14", 25, 60))
    }

    @Test fun theBudgetIsAskedOnceADayAtTheTimeChosen() {
        assertEquals(at(10, 9), nextBillCheck(at(10, 6), nine, seen = "2026-12-09"))
        assertEquals(at(11, 9), nextBillCheck(at(10, 9, 1), nine, seen = "2026-12-10"))
        // The phone was off at nine: today's is still to come, late rather than never.
        val late = nextBillCheck(at(10, 13), nine, seen = "2026-12-09")
        assertEquals(at(10, 9), late)
        assertFalse(late.isAfter(at(10, 13)))
    }

    @Test fun choosingATimeAlreadyPastWaitsForTomorrow() {
        assertEquals("2026-12-10", billsSeenOnChoosing(at(10, 13), nine, seen = ""))
        assertEquals(at(11, 9), nextBillCheck(at(10, 13), nine, billsSeenOnChoosing(at(10, 13), nine, "")))
        // Later today: it comes today.
        assertEquals("", billsSeenOnChoosing(at(10, 6), nine, seen = ""))
    }

    @Test fun aTimeTheClocksSkipIsStillThatDays() {
        val london = ZoneId.of("Europe/London")
        val skipped = nextBillCheck(ZonedDateTime.of(2027, 3, 28, 0, 30, 0, 0, london), BillReminder(BillLead.DAY, 1, 30), seen = "2027-03-27")
        assertEquals("2027-03-28", skipped.toLocalDate().toString())
    }

    private fun bill(payee: String, amount: Long, short: Long? = 0) = JSONObject().put("scheduleId", payee).put("payee", payee).put("amount", amount).put("short", short ?: JSONObject.NULL)
    private fun read(day: String, due: String, vararg bills: JSONObject) = JSONObject().put("days", JSONArray().put(JSONObject().put("day", day).put("due", due)
        .put("bills", JSONArray(bills.toList())).put("total", bills.sumOf { it.getLong("amount") })))
    private fun notice(read: JSONObject, hidden: Boolean = false) = billNotice(read, "2026-12-10", hidden) { "$" + "%.2f".format(java.util.Locale.ROOT, it / 100.0) }
    /** Without the marks that keep names and figures in their own direction. */
    private fun BillNotice?.plain() = this?.let { n -> listOf(n.title, n.text).map { it.filterNot { c -> c in '\u2066'..'\u2069' } } }

    @Test fun oneBillIsNamedWithItsAmountAndWhatItLacks() {
        assertEquals(listOf("Rent is due tomorrow", "$1200.00"), notice(read("2026-12-10", "2026-12-11", bill("Rent", 120_000))).plain())
        assertEquals(listOf("Rent is due today", "$1200.00. It still needs $200.00."), notice(read("2026-12-10", "2026-12-10", bill("Rent", 120_000, 20_000))).plain())
        assertEquals("Rent is due in 3 days", notice(read("2026-12-10", "2026-12-13", bill("Rent", 120_000))).plain()!![0])
        // What's there for it isn't known: only the amount.
        assertEquals("$1200.00", notice(read("2026-12-10", "2026-12-11", bill("Rent", 120_000, null))).plain()!![1])
    }

    @Test fun severalBillsAreOneNotification() {
        assertEquals(listOf("2 bills due tomorrow", "Rent, Gym. $1230.00 in all."),
            notice(read("2026-12-10", "2026-12-11", bill("Rent", 120_000), bill("Gym", 3_000, 3_000))).plain())
    }

    @Test fun withAmountsHiddenThereAreNoFigures() {
        val short = notice(read("2026-12-10", "2026-12-11", bill("Rent", 120_000, 20_000)), hidden = true).plain()!!
        assertEquals(listOf("Rent is due tomorrow", "It still needs money."), short)
        assertEquals("", notice(read("2026-12-10", "2026-12-11", bill("Rent", 120_000)), hidden = true).plain()!![1])
        val several = notice(read("2026-12-10", "2026-12-11", bill("Rent", 120_000), bill("Gym", 3_000)), hidden = true).plain()!!
        assertFalse(several[1].any(Char::isDigit))
    }

    @Test fun aDayWithNothingComingHasNone() {
        assertNull(notice(read("2026-12-11", "2026-12-12", bill("Rent", 120_000))))
        assertNull(notice(read("2026-12-10", "2026-12-11")))
        assertNull(notice(JSONObject()))
    }
}
