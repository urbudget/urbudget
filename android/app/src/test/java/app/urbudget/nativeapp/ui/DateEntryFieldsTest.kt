package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.EnglishWords
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** The target's due date and a loan's payoff date: what their date fields start with and offer, as the iPhone's do. */
class DateEntryFieldsTest {
    @Before fun english() = EnglishWords.install()

    /** Request 65: a target due once can't be due before the month it starts, so its date picker begins there. */
    @Test fun aTargetDueOnceIsNeverOfferedADayBeforeItStarts() {
        assertTrue(targetDueOnce("TBD", "1"))
        assertTrue(targetDueOnce("set", "0"))
        assertTrue(targetDueOnce("refill", "0"))
        assertFalse(targetDueOnce("set", "13"))
        assertFalse(targetDueOnce("TB", "0"))
        assertFalse(targetDueOnce("MF", "0"))
        assertEquals("2027-03-01", earliestTargetDue("2027-03", once = true))
        assertNull(earliestTargetDue("2027-03", once = false))
        assertNull(earliestTargetDue("", once = true))
    }

    /** Starts moved past the date of a target due once takes the date along, on the same day where the month has it. */
    @Test fun movingTheStartTakesADateDueOnceAlong() {
        assertEquals("2027-03-15", targetDueFrom("2026-12-15", "2027-03", once = true))
        assertEquals("2027-02-28", targetDueFrom("2026-12-31", "2027-02", once = true))
        // A date in or after the month it starts stays as picked; so does one that isn't due once, or isn't a day.
        assertEquals("2027-05-10", targetDueFrom("2027-05-10", "2027-03", once = true))
        assertEquals("2027-03-01", targetDueFrom("2027-03-01", "2027-03", once = true))
        assertEquals("2026-12-15", targetDueFrom("2026-12-15", "2027-03", once = false))
        assertEquals("2026-12", targetDueFrom("2026-12", "2027-03", once = true))
        assertEquals("2026-12-15", targetDueFrom("2026-12-15", "", once = true))
    }

    /** A new change's From moved: the date it opened with follows it either way; a date picked stays, unless it would fall before the month. */
    @Test fun movingANewChangesFromKeepsADatePicked() {
        assertEquals("2027-05-28", changeDueFrom("2027-03-28", "2027-03", "2027-05", once = true))
        assertEquals("2027-02-28", changeDueFrom("2027-03-28", "2027-03", "2027-02", once = false))
        assertEquals("2027-06-15", changeDueFrom("2027-06-15", "2027-03", "2027-05", once = true))
        assertEquals("2027-05-15", changeDueFrom("2027-04-15", "2027-03", "2027-05", once = true))
        assertEquals("2027-04-15", changeDueFrom("2027-04-15", "2027-03", "2027-05", once = false))
    }

    /** "Enough to pay it off by a date" starts with one five years ahead, and offers no day before today or the first payment. */
    @Test fun payingOffByADateStartsWithOneAndNeverBeforeTheFirstPayment() {
        assertEquals("2031-12-19", LoanQuote.suggestedPayoffBy("2026-12-20"))
        assertEquals("", LoanQuote.suggestedPayoffBy(""))
        assertEquals("2026-12-20", LoanQuote.payoffByEarliest("2026-12-20", ""))
        assertEquals("2027-01-15", LoanQuote.payoffByEarliest("2026-12-20", "2027-01-15"))
        assertEquals("2026-12-20", LoanQuote.payoffByEarliest("2026-12-20", "2026-11-01"))
    }
}
