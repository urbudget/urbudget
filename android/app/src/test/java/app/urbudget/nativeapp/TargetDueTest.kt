package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.targetDueByDate
import app.urbudget.nativeapp.ui.targetEvery
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The target editor's due field: the form shows a date or a day of the month, and Save stores it, by one rule. */
class TargetDueTest {
    @Test fun anIntervalLeftBlankIsEveryOne() {
        assertEquals(1, targetEvery(""))
        assertEquals(1, targetEvery("x"))
        assertEquals(1, targetEvery("01"))
        assertEquals(3, targetEvery("3"))
    }

    @Test fun aPlainMonthlyTargetIsDueOnADayOfTheMonth() {
        assertFalse(targetDueByDate("1", "1"))
        // The field cleared, or typed as "01", is still every month: the day shows, and the day is what's saved.
        assertFalse(targetDueByDate("1", ""))
        assertFalse(targetDueByDate("1", "01"))
        assertFalse(targetDueByDate("1", "0"))
    }

    @Test fun everyFewMonthsAndTheOtherCadencesAreDueByADate() {
        assertTrue(targetDueByDate("1", "2"))
        assertTrue(targetDueByDate("1", "12"))
        // Once, yearly, every six months, every two years: whatever the interval field holds.
        assertTrue(targetDueByDate("0", "1"))
        assertTrue(targetDueByDate("13", ""))
        assertTrue(targetDueByDate("7", "1"))
        assertTrue(targetDueByDate("14", "1"))
    }
}
