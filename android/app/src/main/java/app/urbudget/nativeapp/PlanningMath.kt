package app.urbudget.nativeapp

import org.json.JSONObject
import java.math.BigDecimal

private fun JSONObject.str(key: String) = if (isNull(key)) "" else optString(key)

/**
 * The Scheduled page's figures, the engine's `schedulesSummary` (schedules.rs) for the next 30 days:
 * schedules still to come and paused, and every occurrence due in the window or missed and not
 * entered yet, with what of them goes out and comes in.
 */
internal data class ScheduleSummary(val active: Int, val paused: Int, val dueSoon: Int, val goingOut: Long, val comingIn: Long) {
    companion object {
        fun of(read: JSONObject) = ScheduleSummary(read.optInt("active"), read.optInt("paused"), read.optInt("due"), read.optLong("goingOut"), read.optLong("comingIn"))
    }
}

/**
 * Schedules still to come, soonest first with paused ones after. A finished schedule has no next
 * date and nothing to list (desktop Register.tsx's upcoming).
 */
internal fun upcomingSchedules(schedules: List<JSONObject>): List<JSONObject> =
    schedules.filter { it.str("nextDate").isNotBlank() }
        .sortedWith(compareBy<JSONObject>({ it.optBoolean("paused") }, { it.str("nextDate") }))

// Brief 06: when a loan's next payment falls, and which payments count toward it, are the engine's
// (loan_reads.rs's quote), so the old client guesses (paysInto, nextLoanPayment) are gone; so is the
// account a payment starts on (the quote's `defaultSource`).

/** "2 years 3 months", in the interface's language. */
internal fun span(months: Int): String {
    val years = months / 12
    val rest = months % 12
    return when {
        years != 0 && rest != 0 -> Words[R.string.span_years_months, Words.count(R.plurals.span_years, years.toLong()), Words.count(R.plurals.span_months, rest.toLong())]
        years != 0 -> Words.count(R.plurals.span_years, years.toLong())
        else -> Words.count(R.plurals.span_months, rest.toLong())
    }
}

/** Thousandths of a percent as someone writes the rate: 5125 as "5.125". */
internal fun rateText(milli: Long, decimal: String = "."): String =
    BigDecimal.valueOf(milli, 3).stripTrailingZeros().toPlainString().replace(".", decimal)

/**
 * A dated rate change as typed ("5.125", or "5,125" with a comma decimal mark) in thousandths of a
 * percent: up to three decimals, from 0 to 1,000% (Planning.tsx's parseRateChange).
 */
internal fun parseRateChange(text: String, decimal: String = "."): Long {
    val typed = text.trim().removeSuffix("%").trim().let { if (decimal == ",") it.replace(",", ".") else it }
    require(Regex("^\\d+(\\.\\d{1,3})?$").matches(typed)) { Words[R.string.rate_three_decimals] }
    val value = BigDecimal(typed).movePointRight(3)
    require(value <= BigDecimal(1_000_000)) { Words[R.string.rate_range] }
    return value.longValueExact()
}
