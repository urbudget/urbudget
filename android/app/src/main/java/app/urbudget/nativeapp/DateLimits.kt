package app.urbudget.nativeapp

import java.time.LocalDate

/**
 * The days a date field's picker lets you pick: from [earliest] through [latest], either open, as the
 * iPhone's DayField limits them. The picker draws the others but can't pick them, so it never offers a
 * day the form would then refuse or quietly change (a payoff date before the first payment, a bank's
 * first import more than a year back, a day ahead of today).
 */
data class DateLimits(val earliest: LocalDate? = null, val latest: LocalDate? = null) {
    fun allows(day: LocalDate): Boolean = (earliest == null || day >= earliest) && (latest == null || day <= latest)

    /** Whether [year] has a day to pick. */
    fun allowsYear(year: Int): Boolean = (earliest == null || year >= earliest.year) && (latest == null || year <= latest.year)

    /** The day the picker starts with chosen: [value] when it can be picked, else none, so Done never returns one it can't. */
    fun selected(value: LocalDate?): LocalDate? = value?.takeIf(::allows)

    /** The day whose month the picker opens on: [value], brought within the limits. */
    fun opening(value: LocalDate): LocalDate = when {
        earliest != null && latest != null && earliest > latest -> value
        earliest != null && value < earliest -> earliest
        latest != null && value > latest -> latest
        else -> value
    }

    /**
     * The years the picker offers: Material's own 1900–2100, cut to the limits where there are some,
     * and always taking in [shown], the day it opens on. Material refuses to open on a year outside them
     * (a synced transaction dated 2206 would close the app), so the range widens to whatever it's given.
     */
    fun years(shown: LocalDate): IntRange {
        val first = minOf(shown.year, earliest?.year ?: minOf(FIRST_YEAR, latest?.year ?: FIRST_YEAR))
        val last = maxOf(shown.year, latest?.year ?: maxOf(LAST_YEAR, earliest?.year ?: LAST_YEAR))
        return first..last
    }

    companion object {
        /** Material's date picker's own years (DatePickerDefaults.YearRange). */
        const val FIRST_YEAR = 1900
        const val LAST_YEAR = 2100

        /** Limits from two days as they're stored ("2026-12-20"); one that isn't a day leaves that side open. */
        fun of(earliest: String?, latest: String?): DateLimits = DateLimits(day(earliest), day(latest))

        /** [text] as a day, or null when it isn't one. */
        fun day(text: String?): LocalDate? = text?.let { runCatching { LocalDate.parse(it) }.getOrNull() }

        /**
         * A bank link's first import (SimpleFIN): from a year back through today, as the iPhone offers it.
         * The engine starts a first sync no more than 365 days back (simplefin.rs HISTORY_DAYS), and a day
         * ahead of today is refused at Save.
         */
        fun bankFirstImport(today: LocalDate): DateLimits = DateLimits(today.minusDays(365), today)

        /** Collecting bank texts from a day: today at the latest, as SmsStart.valid has it. */
        fun smsFirstDay(today: LocalDate): DateLimits = DateLimits(latest = today)
    }
}
