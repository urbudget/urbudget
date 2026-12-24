package app.urbudget.nativeapp

import androidx.compose.runtime.Immutable
import org.json.JSONObject
import java.time.YearMonth
import kotlin.math.abs

/*
 * What the months ahead come to, as a phone says it on one screen: how they stand, what each leaves, and
 * only what's different from month to month. The engine works it out (crates/urbudget-core/src/plan/outlook.rs);
 * this reads it and puts it into words, the iPhone's too (PlanAheadParts.swift).
 */

@Immutable
data class PlanOutlook(val verdict: Verdict, /** The month the money runs out, or the first category runs short. */ val month: String?,
                       val gaps: List<Gap>, val usual: Usual, val months: List<Month>) {
    enum class Verdict { Nothing, Short, RunsOut, Over, NoIncome, Covered }

    /** One thing that's different in a month; [categoryId] null for the income. */
    @Immutable
    data class Note(val kind: Kind, val categoryId: String?, val amount: Long, val was: Long?, /** The last of the months it runs over, where that's more than this one. */ val through: String?,
                    /** It started in an earlier month, which has told it. */ val told: Boolean, val date: String?, val payee: String) {
        enum class Kind { Short, Snoozed, Onward, Due, Once, Done }
    }

    /** [planned]: what its categories are given; [left]: the income less that. */
    @Immutable data class Month(val month: String, val verdict: Verdict, val planned: Long, val income: Long?, val left: Long?, val notes: List<Note>)

    /** A category that runs short, and the bill that takes it there; [perMonth] more a month from [from] through [month] covers it, 0 where nothing even does. */
    @Immutable data class Gap(val categoryId: String, val month: String, val amount: Long, val from: String, val perMonth: Long, val bill: Bill?)
    @Immutable data class Bill(val date: String, val amount: Long)

    /** A month like most of the others. */
    @Immutable data class Usual(val planned: Long, val income: Long?, val left: Long?)

    fun month(month: String): Month? = months.firstOrNull { it.month == month }

    companion object {
        val None = PlanOutlook(Verdict.Nothing, null, emptyList(), Usual(0, null, null), emptyList())

        /** The engine writes its words with a small first letter ("runsOut"). */
        private inline fun <reified E : Enum<E>> named(word: String): E? = enumValues<E>().firstOrNull { it.name.replaceFirstChar(Char::lowercase) == word }
        private fun JSONObject.items(key: String): List<JSONObject> = optJSONArray(key)?.let { a -> List(a.length()) { a.optJSONObject(it) }.filterNotNull() }.orEmpty()
        private fun JSONObject.amount(key: String): Long? = if (isNull(key)) null else optLong(key)
        private fun JSONObject.word(key: String): String? = if (isNull(key)) null else optString(key)

        fun parse(json: JSONObject?): PlanOutlook {
            if (json == null) return None
            val usual = json.optJSONObject("usual") ?: JSONObject()
            return PlanOutlook(named<Verdict>(json.optString("verdict")) ?: Verdict.Nothing, json.word("month"),
                json.items("shorts").map { s ->
                    Gap(s.optString("categoryId"), s.optString("month"), s.optLong("amount"), s.optString("from"), s.optLong("perMonth"), s.optJSONObject("bill")?.let { Bill(it.optString("date"), it.optLong("amount")) })
                },
                Usual(usual.optLong("planned"), usual.amount("income"), usual.amount("left")),
                json.items("months").map { m ->
                    Month(m.optString("month"), named<Verdict>(m.optString("verdict")) ?: Verdict.Nothing, m.optLong("planned"), m.amount("income"), m.amount("left"), m.items("notes").mapNotNull { n ->
                        named<Note.Kind>(n.optString("kind"))?.let { Note(it, n.word("categoryId"), n.optLong("amount"), n.amount("was"), n.word("through"), n.optBoolean("told"), n.word("date"), n.word("payee").orEmpty()) }
                    })
                })
        }
    }
}

// ---------- In words ----------

private fun name(month: String) = Money.monthName(YearMonth.parse(month))
private fun short(month: String) = Money.monthYear(YearMonth.parse(month), short = true)
private fun full(month: String) = Money.monthYear(YearMonth.parse(month))
private fun span(from: String, through: String): String = if (through == from) Words[R.string.only_month, short(from)] else Words[R.string.from_to_through, short(from), short(through)]

/** What a month, or all of them, comes to: a sentence, what's behind it, and what to do about it. */
@Immutable
data class PlanSay(/** Another when it says another thing, rather than the same of another amount. */ val key: String, val title: String, val detail: String, val act: Act? = null) {
    sealed interface Act {
        data class Cover(val gap: PlanOutlook.Gap) : Act
        data object Income : Act
    }

    companion object {
        /** [month] null: every month ahead. */
        fun of(plan: BudgetPlan, month: String?, currency: String, categoryName: (String) -> String): PlanSay {
            val look = plan.outlook
            val at = month?.let(look::month)
            val verdict = if (month == null) look.verdict else at?.verdict ?: PlanOutlook.Verdict.Nothing
            val on = name(month ?: look.month ?: look.months.lastOrNull()?.month ?: plan.currentMonth)
            val gaps = look.gaps.filter { month == null || it.month == month }
            fun say(cents: Long) = Money.trimmed(cents, currency)
            fun words(title: String, detail: String, act: Act? = null) = PlanSay("${month ?: "year"} $verdict ${gaps.firstOrNull()?.categoryId.orEmpty()}", title, detail, act)
            val nothing = words(Words[R.string.nothing_is_planned_yet], Words[R.string.give_your_categories_targets_to_see_the_months])
            return when (verdict) {
                PlanOutlook.Verdict.Nothing -> nothing
                PlanOutlook.Verdict.Short -> {
                    val gap = gaps.firstOrNull() ?: return nothing
                    val name = Money.own(categoryName(gap.categoryId))
                    val why = gap.bill?.let { Words[R.string.its_amount_bill_is_due_date, say(it.amount), Money.dayMonth(it.date)] }
                        ?: Words[R.string.in_month_available_would_be_amount_short, full(gap.month), say(gap.amount)]
                    val fix = if (gap.perMonth > 0) Words[R.string.amount_more_a_month_covers_it, say(gap.perMonth)] else Words[R.string.raise_its_target_before_then_to_cover_it]
                    val more = gaps.size - 1
                    words(if (month == null) Words[R.string.name_runs_short_in_month, name, on] else Words[R.string.name_is_amount_short, name, say(gap.amount)],
                        listOfNotNull(why, fix, if (more > 0) Words.count(R.plurals.count_more_run_short_too, more.toLong()) else null).joinToString(" "), if (gap.perMonth > 0) Act.Cover(gap) else null)
                }
                PlanOutlook.Verdict.NoIncome -> if (month == null) words(Words[R.string.what_do_you_expect_to_earn], Words[R.string.add_your_income_to_see_what_each_month_leaves], Act.Income)
                    else words(Words[R.string.month_asks_for_amount, on, say(at?.planned ?: 0)], differs(at, currency, categoryName))
                else -> if (month == null) {
                    if (verdict == PlanOutlook.Verdict.RunsOut) words(Words[R.string.money_runs_out_in_month, on], Words[R.string.by_then_more_is_planned_than_you_have])
                    else words(Words[R.string.youre_covered_through_month, on], Words[R.string.your_targets_cover_every_bill_ahead])
                } else {
                    val left = at?.left ?: 0
                    words(if (left < 0) Words[R.string.month_goes_over_by_amount, on, say(-left)] else Words[R.string.month_leaves_amount, on, say(left)], when (verdict) {
                        PlanOutlook.Verdict.RunsOut -> Words[R.string.there_isnt_enough_left_from_earlier_months]
                        PlanOutlook.Verdict.Over -> Words[R.string.money_left_from_earlier_months_covers_it]
                        else -> differs(at, currency, categoryName)
                    })
                }
            }
        }

        /** The first two things that differ in a month, those that begin in it before those that go on: "Rent $3,300, Income +$1,000". */
        private fun differs(month: PlanOutlook.Month?, currency: String, categoryName: (String) -> String): String {
            val notes = month?.notes.orEmpty().sortedBy { it.told }.take(2)
            return if (notes.isEmpty()) Words[R.string.nothing_out_of_the_ordinary]
                else Words.list(notes.map { "${Money.own(it.named(categoryName))} ${it.value(currency, trimmed = true)}" })
        }
    }
}

fun PlanOutlook.Note.named(categoryName: (String) -> String): String = categoryId?.let(categoryName) ?: Words[R.string.report_income]

/** What it comes to that month: "$430.00 short", "+$300.00", "Snoozed". */
fun PlanOutlook.Note.value(currency: String, trimmed: Boolean = false): String {
    val plain = if (trimmed) Money.trimmed(amount, currency) else Money.format(amount, currency)
    return when (kind) {
        PlanOutlook.Note.Kind.Short -> Words[R.string.widget_short, plain]
        PlanOutlook.Note.Kind.Snoozed -> Words[R.string.category_snoozed]
        PlanOutlook.Note.Kind.Onward, PlanOutlook.Note.Kind.Due -> plain
        PlanOutlook.Note.Kind.Once, PlanOutlook.Note.Kind.Done -> Money.signed(amount, currency, trimmed)
    }
}

/** The rest of it, under its name. [row]: in a month's own list, which shows the month's figure at the end, so what differs goes here with it. */
fun PlanOutlook.Note.detail(month: String, currency: String, row: Boolean): String? {
    val over = through?.let { span(month, it) }
    return when (kind) {
        PlanOutlook.Note.Kind.Short -> listOf(if (row) value(currency) else null)
        PlanOutlook.Note.Kind.Snoozed, PlanOutlook.Note.Kind.Once -> listOf(if (row) value(currency) else null, over)
        PlanOutlook.Note.Kind.Onward -> listOf(if (row) was?.let { Money.signed(amount - it, currency) } else null, Words[R.string.from_month_on, short(month)])
        PlanOutlook.Note.Kind.Due -> listOf(if (row) value(currency) else null, date?.let { Words[R.string.schedule_due_on, Money.dayMonth(it)] }, payee.ifEmpty { null }?.let(Money::own))
        PlanOutlook.Note.Kind.Done -> listOf(Words[R.string.nothing_more_to_set_aside])
    }.filterNotNull().joinToString(" · ").ifEmpty { null }
}

/** Income that goes up: the one thing that differs for the better by itself. */
val PlanOutlook.Note.better: Boolean get() = categoryId == null && (if (kind == PlanOutlook.Note.Kind.Once) amount else amount - (was ?: 0)) > 0

/** What an edit does, once saved: "Rent · From Jul 2027 on · $3,300.00". */
fun PlanEdit.words(currency: String, categoryName: (String) -> String, treatmentName: (String) -> String): String {
    val who = categoryId?.let(categoryName)
    fun over(from: String, through: String?) = if (through == null) Words[R.string.from_month_on, short(from)] else span(from, through)
    return Money.joined(when (this) {
        is PlanEdit.Target -> listOf(who, over(from, through), Money.format(amount, currency))
        is PlanEdit.Raise -> listOf(who, over(from, through), Money.signed(extra, currency))
        is PlanEdit.Remove -> listOf(who, short(from), Words[R.string.assistant_removed])
        is PlanEdit.Snooze -> listOf(who, over(from, through), Words[if (on) R.string.category_snoozed else R.string.not_snoozed_any_more])
        is PlanEdit.Treatment -> listOf(who, if (treatment == "automatic") Words[R.string.widget_automatic] else treatmentName(treatment))
        is PlanEdit.Income -> listOf(Words[R.string.plan_income_saved])
    }.filterNotNull())
}

/** What stands over a month's bar: whole units while they're short enough for a narrow one ("4,050"), else "22K". */
fun barLabel(cents: Long): String = if (abs(cents) < 9_999_50) Money.units(cents) else compactMoney(cents.toDouble())
