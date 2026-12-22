package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.LoanDraft
import app.urbudget.nativeapp.ui.RateRow
import app.urbudget.nativeapp.ui.loanTermsOf
import app.urbudget.nativeapp.ui.nextRateMonth
import app.urbudget.nativeapp.ui.rateMonthLimits
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.time.YearMonth

/**
 * Request 65: the app's month fields write a month as the budget's date format writes dates, and
 * their sheet never offers a month the form can't save.
 */
class MonthFieldsTest {
    @Before fun english() = EnglishWords.install()
    @After fun reset() { Money.configure(JSONObject().put("currency", "SAR")) }

    private fun format(date: String) = Money.configure(JSONObject().put("currency", "SAR").put("dateFormat", date))
    private fun month(text: String) = YearMonth.parse(text)

    @Test fun aMonthIsWrittenAsTheDateFormatWritesDates() {
        format("iso")
        assertEquals("2027-01", Money.month("2027-01"))
        format("dmy")
        assertEquals("01/2027", Money.month("2027-01"))
        format("mdy")
        assertEquals("12/2026", Money.month("2026-12"))
        format("dmmmy")
        assertEquals("Jan 2027", Money.month("2027-01"))
        // A budget without a format writes ISO, as its dates; what isn't a month is left as it is.
        Money.configure(JSONObject().put("currency", "SAR"))
        assertEquals("2027-01", Money.month("2027-01"))
        assertEquals("", Money.month(""))
        assertEquals("2026-1 ", Money.month("2026-1 "))
    }

    @Test fun rightToLeftAMonthOfFiguresStaysOneLeftToRightRun() {
        try {
            Money.useInterface(java.util.Locale.forLanguageTag("ar"), rightToLeft = true)
            format("dmy")
            assertEquals("\u206601/2027\u2069", Money.month("2027-01"))
            format("iso")
            assertEquals("\u20662027-01\u2069", Money.month("2027-01"))
        } finally {
            Money.useInterface(java.util.Locale.ENGLISH, rightToLeft = false)
        }
    }

    @Test fun theSheetOffersOnlyMonthsInItsLimitsAndYearsTheEngineSaves() {
        val none = MonthLimits()
        assertTrue(none.allows(month("2027-01")))
        // valid_month: a four-digit year. The arrows stop there rather than reach "+10000-01".
        assertTrue(none.allowsYear(9999))
        assertFalse(none.allowsYear(10000))
        assertFalse(none.allowsYear(999))
        val limits = MonthLimits(earliest = month("2027-02"), latest = month("2027-11"), taken = setOf("2027-05"))
        assertFalse(limits.allows(month("2027-01")))
        assertTrue(limits.allows(month("2027-02")))
        assertFalse(limits.allows(month("2027-05")))
        assertTrue(limits.allows(month("2027-11")))
        assertFalse(limits.allows(month("2027-12")))
        assertFalse(limits.allowsYear(2026))
        assertTrue(limits.allowsYear(2027))
        assertFalse(limits.allowsYear(2028))
    }

    @Test fun theSheetOpensOnTheFieldsMonth() {
        val now = month("2026-12")
        assertEquals(2029, MonthLimits().openingYear("2029-04", now))
        // Not a month: this month's year.
        assertEquals(2026, MonthLimits().openingYear("", now))
        assertEquals(2026, MonthLimits().openingYear("2026-1 ", now))
        // Brought to the years it offers.
        assertEquals(2027, MonthLimits(earliest = month("2027-03")).openingYear("2025-06", now))
        assertNull(MonthLimits.parse("2027-1"))
        assertEquals(month("2027-01"), MonthLimits.parse("2027-01"))
    }

    // A loan's rate changes: one rate per month.

    @Test fun aNewRateChangeTakesTheFirstMonthNoOtherHas() {
        val now = month("2026-12")
        assertEquals("2026-12", nextRateMonth(emptyList(), now))
        assertEquals("2027-01", nextRateMonth(listOf(RateRow("2026-12", "5")), now))
        // This month and the next taken: it used to add a second change for next month, which Save refused.
        val two = listOf(RateRow("2026-12", "5"), RateRow("2027-01", "6"))
        assertEquals("2027-02", nextRateMonth(two, now))
        val draft = LoanDraft(rate = "5", payment = "100", rates = two + RateRow(nextRateMonth(two, now), "7"))
        assertEquals(3, loanTermsOf(draft)!!.getJSONArray("rateHistory").length())
    }

    @Test fun aRateChangesMonthSheetLeavesOutTheOtherChangesMonths() {
        val rates = listOf(RateRow("2026-12", "5"), RateRow("2027-03", "6"))
        val limits = rateMonthLimits(rates, 0)
        assertTrue("its own month", limits.allows(month("2026-12")))
        assertFalse(limits.allows(month("2027-03")))
        assertTrue(limits.allows(month("2027-04")))
    }

    // A report's custom range.

    @Test fun aCustomRangesFromNeverComesAfterItsTo() {
        assertEquals("2026-06", customTo("2026-06", "2026-03"))
        assertEquals("2026-09", customTo("2026-06", "2026-09"))
        assertEquals("2026-06", customTo("2026-06", "2026-06"))
        val to = customToLimits("2026-06")
        assertFalse(to.allows(month("2026-05")))
        assertTrue(to.allows(month("2026-06")))
        assertTrue(customToLimits("").allows(month("2026-05")))
    }
}
