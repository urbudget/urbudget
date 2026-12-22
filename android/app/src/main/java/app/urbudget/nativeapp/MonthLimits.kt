package app.urbudget.nativeapp

import java.time.YearMonth

/**
 * The months a month field's sheet lets you pick (Request 65): from [earliest] through [latest], less
 * the months in [taken] ("2027-01"), and never outside the years a month can be saved in (the engine's
 * `valid_month`: a four-digit year). The sheet draws the others but can't pick them, so it never
 * offers a month the save would then refuse.
 */
data class MonthLimits(val earliest: YearMonth? = null, val latest: YearMonth? = null, val taken: Set<String> = emptySet()) {
    private val first = maxOf(earliest ?: FIRST, FIRST)
    private val last = minOf(latest ?: LAST, LAST)

    fun allows(month: YearMonth): Boolean = month >= first && month <= last && month.toString() !in taken

    /** Whether [year] has a month to pick: the sheet's arrows don't go to a year without one. */
    fun allowsYear(year: Int): Boolean = year in first.year..last.year && (1..12).any { allows(YearMonth.of(year, it)) }

    /**
     * The year the sheet opens on: [month]'s, or this month's ([now]) when [month] isn't one, brought
     * within the years it offers.
     */
    fun openingYear(month: String, now: YearMonth = YearMonth.now()): Int {
        val year = (parse(month) ?: now).year
        return if (first > last) year else year.coerceIn(first.year, last.year)
    }

    companion object {
        val FIRST: YearMonth = YearMonth.of(1000, 1)
        val LAST: YearMonth = YearMonth.of(9999, 12)

        /** [month] when it's written as a month is stored ("2027-01"), else null. */
        fun parse(month: String): YearMonth? = runCatching { YearMonth.parse(month) }.getOrNull()?.takeIf { it.toString() == month }
    }
}
