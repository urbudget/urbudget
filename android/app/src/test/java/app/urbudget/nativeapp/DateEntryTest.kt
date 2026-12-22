package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.dateFormatChoices
import app.urbudget.nativeapp.ui.monthLabel
import app.urbudget.nativeapp.ui.shortMonthLabel
import app.urbudget.nativeapp.ui.shortMonthName
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import java.text.NumberFormat
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.YearMonth
import java.time.chrono.Chronology
import java.time.chrono.IsoChronology
import java.time.format.DateTimeFormatterBuilder
import java.time.temporal.WeekFields
import java.util.Locale

/**
 * The phone's date and month fields: the days their pickers offer and open on, the locale the picker
 * draws in, and how months and the budget's own dates are written in each language.
 */
class DateEntryTest {
    private val phone = Money.skeletons

    @Before fun english() = EnglishWords.install()

    @After fun reset() {
        Money.skeletons = phone
        Money.useInterface(Locale.ENGLISH, rightToLeft = false)
        Money.configure(JSONObject().put("currency", "SAR"))
    }

    private fun day(text: String) = LocalDate.parse(text)

    // ---------- What a date picker offers ----------

    /** Material won't open on a year outside its range: a synced transaction dated 2206 closed the app when its Date was tapped. */
    @Test fun aDatePickerOpensOnAnyYearItIsGiven() {
        val none = DateLimits()
        assertEquals(1900..2100, none.years(day("2026-12-20")))
        assertEquals(1900..2206, none.years(day("2206-03-01")))
        assertEquals(1850..2100, none.years(day("1850-03-01")))
        assertEquals(day("2206-03-01"), none.selected(day("2206-03-01")))
        // Limits cut the years to theirs, and still take in the day it opens on.
        val today = day("2026-12-20")
        val past = DateLimits(latest = today)
        assertEquals(1900..2026, past.years(past.opening(today)))
        val later = DateLimits(earliest = day("2206-01-01"))
        assertEquals(2206..2206, later.years(later.opening(today)))
        // Whatever the value and limits, the day it opens on and the one it has chosen are in its years.
        val values = listOf("0999-01-01", "1850-06-15", "2026-12-20", "2206-03-01", "9999-12-31").map(::day)
        val limits = listOf(DateLimits(), DateLimits(latest = today), DateLimits(earliest = today), DateLimits.bankFirstImport(today),
            DateLimits(day("2206-01-01"), day("2207-01-01")), DateLimits(day("1700-01-01"), day("1800-01-01")), DateLimits(day("2030-01-01"), day("2020-01-01")))
        for (value in values) for (limit in limits) {
            val shown = limit.opening(value)
            val years = limit.years(shown)
            assertTrue("$value $limit", shown.year in years)
            limit.selected(value)?.let { assertTrue("$value $limit", it.year in years) }
        }
    }

    @Test fun aDatePickerOffersOnlyTheDaysInItsLimits() {
        val limits = DateLimits.of("2027-03-01", "2027-06-30")
        assertFalse(limits.allows(day("2027-02-28")))
        assertTrue(limits.allows(day("2027-03-01")))
        assertTrue(limits.allows(day("2027-06-30")))
        assertFalse(limits.allows(day("2027-07-01")))
        assertFalse(limits.allowsYear(2026))
        assertTrue(limits.allowsYear(2027))
        assertFalse(limits.allowsYear(2028))
        // A value outside them opens on the nearest month it offers, with nothing chosen, so Done can't return it.
        assertNull(limits.selected(day("2026-12-28")))
        assertEquals(day("2027-03-01"), limits.opening(day("2026-12-28")))
        assertEquals(day("2027-06-30"), limits.opening(day("2030-01-01")))
        assertEquals(day("2027-04-10"), limits.selected(day("2027-04-10")))
        // What isn't a day leaves its side open.
        assertEquals(DateLimits(), DateLimits.of("", "soon"))
        assertEquals(DateLimits(latest = day("2026-12-20")), DateLimits.of(null, "2026-12-20"))
    }

    /** A bank link's first import: the last year through today, as the engine imports it (Up to one year). */
    @Test fun aBanksFirstImportIsFromTheLastYear() {
        val window = DateLimits.bankFirstImport(day("2026-12-20"))
        assertEquals(day("2025-12-20"), window.earliest)
        assertEquals(day("2026-12-20"), window.latest)
        assertFalse(window.allows(day("2025-12-19")))
        assertTrue(window.allows(day("2025-12-20")))
        assertFalse(window.allows(day("2026-12-21")))
    }

    /** Bank texts collected from a day: the picker offers the days collecting can start from, never one ahead. */
    @Test fun textsAreCollectedFromADayNoLaterThanToday() {
        val today = LocalDate.now()
        val limits = DateLimits.smsFirstDay(today)
        assertEquals(today, limits.latest)
        assertNull(limits.earliest)
        assertTrue(SmsStart("date", limits.latest.toString()).valid)
        assertFalse(limits.allows(today.plusDays(1)))
        assertFalse(SmsStart("date", today.plusDays(1).toString()).valid)
    }

    // ---------- The date picker's locale ----------

    @Test fun theDatePickerDrawsInTheAppsLanguageWithThePhonesRegion() {
        // English on a UK phone starts its weeks on Monday, as the UK does, not on the bare language's Sunday.
        val uk = AppLanguage.calendarLocale(AppLanguage.localeFor("en"), Locale.UK)
        assertEquals("en-GB-u-ca-gregory-nu-latn", uk.toLanguageTag())
        assertEquals(DayOfWeek.MONDAY, WeekFields.of(uk).firstDayOfWeek)
        assertEquals(DayOfWeek.SUNDAY, WeekFields.of(AppLanguage.calendarLocale(Locale.ENGLISH, Locale.US)).firstDayOfWeek)
        // Arabic on a Saudi phone: Sunday first, in Western digits.
        val saudi = AppLanguage.calendarLocale(AppLanguage.localeFor("ar"), Locale.forLanguageTag("ar-SA"))
        assertEquals("ar-SA-u-ca-gregory-nu-latn", saudi.toLanguageTag())
        assertEquals(DayOfWeek.SUNDAY, WeekFields.of(saudi).firstDayOfWeek)
        assertEquals("2026", NumberFormat.getIntegerInstance(saudi).apply { isGroupingUsed = false }.format(2026))
        // Western digits even where the phone itself counts in Arabic-Indic ones; the region's calendar is never another.
        val egypt = AppLanguage.calendarLocale(AppLanguage.localeFor("ar"), Locale.forLanguageTag("ar-EG-u-nu-arab-ca-islamic"))
        assertEquals("latn", egypt.getUnicodeLocaleType("nu"))
        assertEquals("gregory", egypt.getUnicodeLocaleType("ca"))
        // The first day of the week the person chose (Android 14's regional preferences) is kept.
        val chosen = AppLanguage.calendarLocale(AppLanguage.localeFor("de"), Locale.forLanguageTag("en-US-u-fw-mon"))
        assertEquals("de-US-u-ca-gregory-fw-mon-nu-latn", chosen.toLanguageTag())
        assertEquals(DayOfWeek.MONDAY, WeekFields.of(chosen).firstDayOfWeek)
        // Chinese keeps its script; a phone without a region keeps the language's own.
        assertEquals("zh-Hant-TW-u-ca-gregory-nu-latn", AppLanguage.calendarLocale(AppLanguage.localeFor("zh-Hant"), Locale.forLanguageTag("zh-TW")).toLanguageTag())
        assertEquals("pt-BR-u-ca-gregory-nu-latn", AppLanguage.calendarLocale(AppLanguage.localeFor("pt-BR"), Locale.forLanguageTag("pt")).toLanguageTag())
    }

    // ---------- Months in headings ----------

    /**
     * The PC's stand-in for the phone's best patterns (android.text.format.DateFormat, ICU): Java's own
     * CLDR skeletons, Java 19 and later, which want the year first ("yMMMM").
     */
    private val pcSkeletons: (Locale, String) -> String? = { locale, skeleton ->
        DateTimeFormatterBuilder::class.java.getMethod("getLocalizedDateTimePattern", String::class.java, Chronology::class.java, Locale::class.java)
            .invoke(null, "y" + skeleton.filter { it != 'y' }, IsoChronology.INSTANCE, locale) as String
    }

    private fun hasPcSkeletons() = runCatching { pcSkeletons(Locale.ENGLISH, "MMMMy") }.isSuccess

    private fun language(tag: String) = Money.useInterface(AppLanguage.localeFor(tag), rightToLeft = tag == "ar")

    /** A month alone is in its standalone form: "май", not the "мая" of "1 мая". */
    @Test fun aMonthOnItsOwnIsInTheFormItTakesAlone() {
        val may = YearMonth.of(2026, 5)
        language("ru")
        assertEquals("май", Money.monthName(may))
        assertEquals("май", shortMonthName(may))
        assertEquals("май", monthAbbrev("2026-05-14"))
        language("pl")
        assertEquals("maj", Money.monthName(may))
        assertEquals("maj", shortMonthName(may))
        language("en")
        assertEquals("May", shortMonthName(may))
        assertEquals("Sep", monthAbbrev("2026-09-01"))
        assertEquals("September", Money.monthName(YearMonth.of(2026, 9)))
    }

    /** A month and its year in the language's own order and form, from the phone's patterns. */
    @Test fun aMonthAndItsYearFollowTheLanguage() {
        assumeTrue(hasPcSkeletons())
        Money.skeletons = pcSkeletons
        language("en")
        assertEquals("May 2026", monthLabel("2026-05"))
        assertEquals("Oct 2026", shortMonthLabel("2026-10"))
        assertEquals("October 2026", reportMonthName("2026-10"))
        assertEquals("Oct 2026", reportMonthName("2026-10", short = true))
        language("ru")
        // CLDR keeps the year and its "г." together with a narrow no-break space.
        assertEquals("май 2026\u202Fг.", monthLabel("2026-05"))
        language("pl")
        assertEquals("maj 2026", monthLabel("2026-05"))
        language("ja")
        assertEquals("2026年5月", monthLabel("2026-05"))
        assertEquals("2026年5月", shortMonthLabel("2026-05"))
        assertEquals(XTick("5月", "2026年5月", 2026), monthXTick("2026-05"))
        language("ko")
        assertEquals("2026년 5월", monthLabel("2026-05"))
        language("zh-Hans")
        assertEquals("2026年5月", monthLabel("2026-05"))
        // Arabic month names, Western digits.
        language("ar")
        assertEquals("مايو 2026", monthLabel("2026-05"))
        // What isn't a month is left as it is.
        assertEquals("2026-5", monthLabel("2026-5"))
    }

    /** Without the phone's pattern, or with one Java can't read, a month and its year still take the standalone form. */
    @Test fun aMonthAndItsYearWithoutThePhonesPattern() {
        Money.skeletons = { _, _ -> null }
        language("ru")
        assertEquals("май 2026", monthLabel("2026-05"))
        Money.skeletons = { _, _ -> "LLLL y {" }
        assertEquals("май 2026", monthLabel("2026-05"))
        // A region's era after the year isn't kept, as the iPhone leaves it out.
        Money.skeletons = { _, _ -> "MMMM y G" }
        language("ar")
        assertEquals("مايو 2026", monthLabel("2026-05"))
        // English keeps its own whatever the phone says.
        Money.skeletons = { _, _ -> "y MMMM" }
        language("en")
        assertEquals("May 2026", monthLabel("2026-05"))
    }

    // ---------- The budget's own date format ----------

    /** "21 Dec 2026" is the budget's setting, not the interface's: English in every language, as on the iPhone and desktop. */
    @Test fun theBudgetsNamedMonthIsEnglishInEveryLanguage() {
        Money.configure(JSONObject().put("currency", "EUR").put("dateFormat", "dmmmy"))
        for (tag in listOf("de", "ru", "pl", "ja", "fr", "es")) {
            language(tag)
            assertEquals(tag, "21 Dec 2026", Money.date("2026-12-21"))
            assertEquals(tag, "Sep 2026", Money.month("2026-09"))
        }
        language("ar")
        assertEquals("\u206621 Dec 2026\u2069", Money.date("2026-12-21"))
        assertEquals("\u2066Sep 2026\u2069", Money.month("2026-09"))
        // The setting's example says the same in every language.
        language("de")
        assertEquals("15 Oct 2026", dateFormatChoices().toMap()["dmmmy"])
        // The other formats are figures, as before.
        Money.configure(JSONObject().put("currency", "EUR").put("dateFormat", "dmy"))
        assertEquals("21/12/2026", Money.date("2026-12-21"))
    }
}
