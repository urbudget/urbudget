package app.urbudget.nativeapp

import org.junit.Assert.*
import org.junit.Test
import org.junit.Before
import org.junit.After
import org.json.JSONObject

class MoneyTest {
    @Before fun english() = EnglishWords.install()
    @Before @After fun resetFormat() { Money.configure(JSONObject().put("currency", "SAR")) }
    @Test fun missingGroupingDiffersFromExplicitlyDisablingIt() {
        val style = JSONObject().put("symbol","none")
        val budget = JSONObject().put("currency","USD").put("numberFormat",style)
        Money.configure(budget)
        assertEquals("1,234.56", Money.format(123456, "USD"))
        style.put("group","")
        Money.configure(budget)
        assertEquals("1234.56", Money.format(123456, "USD"))
    }

    @Test fun wholeCurrenciesHideOnlyEmptyFractions() {
        val budget = JSONObject().put("currency", "VND").put("numberFormat",
            JSONObject().put("decimal", ",").put("group", ".").put("symbol", "none"))
        Money.configure(budget)
        assertEquals("25.000", Money.format(2_500_000, "VND"))
        assertEquals("0", Money.format(0, "VND"))
        assertEquals("+25.000", Money.signed(2_500_000, "JPY"))
        assertEquals("-25.000", Money.format(-2_500_000, "KRW"))
        assertEquals("25.000,50", Money.format(2_500_050, "VND"))
        assertEquals("25.000,00", Money.format(2_500_000, "USD"))
        assertEquals("-92.233.720.368.547.758,08", Money.format(Long.MIN_VALUE, "VND"))
        assertEquals("-25000", Money.editable(-2_500_000))
        assertEquals("5,00", Money.editable(500, isRate = true))
        assertEquals("25000 + 1,50", Money.expression("25000.00 + 1.50"))
        assertEquals("VND · 1.234 · 2026-10-15", app.urbudget.nativeapp.ui.formatSummary(budget))
        for (value in listOf(0L, 1L, -5L, -2_500_000L, 2_500_050L, 1_000_000_000_000L))
            assertEquals(value, Money.parse(Money.editable(value)))
        Money.configure(JSONObject().put("currency", "USD"))
        assertEquals("25000.00", Money.editable(2_500_000))
        assertEquals("25000.00 + 1.50", Money.expression("25000.00 + 1.50"))
    }

    @Test fun wholeUnitEntryMatchesTextFieldsAndBackspace() {
        for (code in "BIF CLP DJF GNF ISK JPY KMF KRW PYG RWF UGX VND VUV XAF XOF XPF".split(" ")) {
            Money.configure(JSONObject().put("currency", code))
            val pad = app.urbudget.nativeapp.ui.PadState(1250L)
            assertEquals(1250L, pad.cents)
            var prefix = ""
            for (digit in "12005600") {
                prefix += digit
                pad.press(digit.toString())
                assertEquals(code, Money.parse(prefix), pad.cents)
                assertEquals(prefix, pad.display())
            }
            repeat(2) { pad.press("⌫") }
            assertEquals(12_005_600L, pad.cents)
            pad.press("00")
            assertEquals(1_200_560_000L, pad.cents)
            pad.set(1250)
            listOf("+", "2", "×", "3", "=").forEach(pad::press)
            assertEquals(1850L, pad.cents)
            listOf("+", "1", "÷", "4", "=").forEach(pad::press)
            assertEquals(1875L, pad.cents)
        }
        assertEquals("123456789.00", AmountPad.press("123456789.00", "00", "VND"))
        assertEquals("1234567890.00", AmountPad.press("1234567890.00", "5", "VND"))
    }

    @Test fun desktopNumberPreferencesRoundTripWithoutAmbiguousSeparators() {
        Money.configure(JSONObject().put("currency", "EUR").put("dateFormat", "dmy").put("numberFormat", JSONObject().put("decimal", ",").put("group", ".").put("symbol", "after")))
        assertEquals(-123456L, Money.parse("-1.234,56"))
        assertEquals("-1.234,56\u00A0€", Money.format(-123456, "EUR"))
        assertEquals("-1234,56", Money.editable(-123456))
        assertEquals("15/10/2026", Money.date("2026-10-15"))
        assertThrows(IllegalArgumentException::class.java) { Money.parse("1,234.56") }
    }
    @Test fun inArabicNamesAndFiguresKeepTheirOwnDirection() {
        try {
            Money.useInterface(java.util.Locale.forLanguageTag("ar"), true)
            assertEquals("\u2068Car (2024)\u2069", Money.own("Car (2024)"))
            assertEquals("البقالة", Money.own("البقالة"))
            assertEquals("\u20682026-10-01\u2069", Money.own("2026-10-01"))
            assertEquals("\u2066-12.00\u2069", Money.own("\u2066-12.00\u2069"))
            assertEquals("", Money.own(""))
            assertEquals("\u2068Checking\u2069 · البقالة · \u20681,234.56\u2069", Money.joined(listOf("Checking", "البقالة", "1,234.56")))
            assertEquals("\u2066-12.00\u00A0SAR\u2069", Money.format(-1200, "SAR"))
            assertEquals("\u2066+12.00\u00A0SAR\u2069", Money.signed(1200, "SAR"))
            assertEquals(-1200L, Money.parse(Money.format(-1200, "SAR").removeSuffix("\u00A0SAR\u2069") + "\u2069"))
            assertEquals("15 أكتوبر 2026", java.time.LocalDate.of(2026, 10, 15).format(Money.pattern("d MMMM yyyy")))
        } finally {
            Money.useInterface(java.util.Locale.ENGLISH, false)
        }
        assertEquals("Car (2024)", Money.own("Car (2024)"))
        assertEquals("-12.00\u00A0SAR", Money.format(-1200, "SAR"))
    }
    @Test fun beforeThereIsABudgetAmountsAreWrittenAsTheNewOneWillWriteThem() {
        // The first screen's lesson: no budget is open, so the default would say "800.00 $".
        assertEquals("$800.00", Money.format(80000, "USD", Money.starting("USD", java.util.Locale.US)))
        assertEquals("€1.000,00", Money.format(100000, "EUR", Money.starting("EUR", java.util.Locale.GERMANY)))
        assertEquals("800.00\u00A0SAR", Money.format(80000, "SAR", Money.starting("SAR", java.util.Locale.US)))
        Money.configure(JSONObject().put("currency", "USD").put("numberFormat", JSONObject().put("decimal", ".").put("group", ",")))
        assertEquals(Money.format(80000, "USD"), Money.format(80000, "USD", Money.starting("USD", java.util.Locale.US)))
    }
    @Test fun countsAreGroupedLikeTheBudgetsAmounts() {
        assertEquals("2,730", Money.count(2_730)); assertEquals("999", Money.count(999)); assertEquals("-1,234,567", Money.count(-1_234_567))
        Money.configure(JSONObject().put("currency", "EUR").put("numberFormat", JSONObject().put("decimal", ",").put("group", ".")))
        assertEquals("2.730", Money.count(2_730))
        Money.configure(JSONObject().put("currency", "EUR").put("numberFormat", JSONObject().put("group", "")))
        assertEquals("2730", Money.count(2_730))
        // A counted phrase carries the grouped count.
        Money.configure(JSONObject().put("currency", "SAR"))
        assertEquals("Read 2,730 messages", Words.count(R.plurals.sms_read_count, 2_730))
    }
    @Test fun parsesExactCentsWithoutFloatingPointRounding() {
        assertEquals(101L, Money.parse("1.01"))
        assertEquals(-123456L, Money.parse("-1,234.56"))
        assertEquals(123456L, Money.parse("١٬٢٣٤٫٥٦"))
        assertEquals(1_000_000_000_000L, Money.parse("10000000000.00"))
    }

    @Test fun rejectsAmbiguousOverPrecisionAndOversizedAmounts() {
        listOf("1.001", "12,34", "1e8", "NaN", "10000000000.01", "", "1,23.45").forEach { text ->
            try { Money.parse(text); fail("Expected rejection for $text") } catch (_: IllegalArgumentException) {}
        }
    }

    @Test fun editableFormattingRoundTripsAllSupportedValues() {
        listOf(0L, 1L, -1L, 123456L, -999999999999L).forEach { value ->
            assertEquals(value, Money.parse(Money.editable(value)))
        }
    }

    @Test fun cachedFormatsRetainExactExtremesAndPreferenceChanges() {
        Money.configure(JSONObject().put("currency", "USD").put("numberFormat", JSONObject().put("symbol", "none").put("group", ",")))
        assertEquals("0.01", Money.format(1, "USD"))
        assertEquals("-0.01", Money.format(-1, "USD"))
        assertEquals("-92,233,720,368,547,758.08", Money.format(Long.MIN_VALUE, "USD"))
        Money.configure(JSONObject().put("currency", "EUR").put("dateFormat", "dmmmy").put("numberFormat", JSONObject().put("decimal", ",").put("group", " ").put("symbol", "after")))
        assertEquals("1 234,56\u00A0€", Money.format(123456, "EUR"))
        assertEquals(123456L, Money.parse("1 234,56"))
        assertEquals("15 Oct 2026", Money.date("2026-10-15"))
        assertEquals("not-a-date", Money.date("not-a-date"))
    }

    /** Review 6 (A6-F15): an amount and its code or symbol never part at a line's end. */
    @Test fun anAmountKeepsItsCodeOnItsLine() {
        assertEquals("12.00\u00A0SAR", Money.format(1200, "SAR"))
        assertEquals("+12.00\u00A0SAR", Money.signed(1200, "SAR"))
        Money.configure(JSONObject().put("currency", "SAR").put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "before")))
        assertEquals("SAR\u00A012.00", Money.format(1200, "SAR"))
        assertEquals("$12.00", Money.format(1200, "USD"))
    }

    /** Review 6 (A6-F21): a date with an Arabic month keeps its own order; a date of figures stays one left-to-right run. */
    @Test fun aDateWithAnArabicMonthReadsInItsOwnDirection() {
        try {
            Money.useInterface(java.util.Locale.forLanguageTag("ar"), true)
            assertEquals("\u20681 ديسمبر 2026\u2069", Money.dated("1 ديسمبر 2026"))
            assertEquals("\u206612/05/2026\u2069", Money.dated("12/05/2026"))
            // The budget's "1 Dec 2026" names its month in English in every language (as the iPhone and
            // desktop write it), so in Arabic it's one left-to-right run.
            Money.configure(JSONObject().put("currency", "SAR").put("dateFormat", "dmmmy"))
            assertEquals("\u20661 Dec 2026\u2069", Money.date("2026-12-01"))
        } finally {
            Money.useInterface(java.util.Locale.ENGLISH, false)
        }
        assertEquals("1 Dec 2026", Money.dated("1 Dec 2026"))
    }
}
