package app.urbudget.nativeapp

import androidx.compose.runtime.Immutable
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.YearMonth
import java.time.temporal.ChronoUnit
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.log10
import kotlin.math.pow
import kotlin.math.roundToLong

/*
 * The months ahead and a category's plan (Requests 72 and 73) without their screens: the engine's
 * plan as it's read (`budget_plan`, crates/urbudget-core/src/plan.rs), the changes a person tries on it
 * before saving (plan/edits.rs `Edit`), and the lookups and sums the pages draw from. The engine works
 * out every plan, with the edits in it, and the steps that save them; nothing here plans anything.
 * The desktop's planner (desktop/src/plan/model.ts) keeps the same rules.
 */

private fun JSONObject.items(key: String): List<JSONObject> = optJSONArray(key)?.let { a -> List(a.length()) { a.optJSONObject(it) }.filterNotNull() }.orEmpty()
private fun JSONObject.longOrNull(key: String): Long? = if (!has(key) || isNull(key)) null else optLong(key)
private fun JSONObject.textOrNull(key: String): String? = if (!has(key) || isNull(key)) null else optString(key)
private fun JSONArray?.strings(): List<String> = this?.let { a -> List(a.length()) { a.optString(it) } }.orEmpty()

// ---------- The plan ----------

/** A category in a month of the plan: what the pages show of its Budget row (domain.rs `CategorySummary`). */
@Immutable
data class PlanRow(val id: String, val assigned: Long, val activity: Long, val available: Long, val carried: Long, val monthTarget: Long,
                   val hasTarget: Boolean, val snoozed: Boolean, val status: String, val surplus: Long,
                   /** What its Snooze button does: true to end its snooze, false to snooze it, null for neither. */
                   val snooze: Boolean? = null,
                   /** While it's snoozed, the month it asks again. */
                   val snoozedUntil: String? = null,
                   /** Its target is a linked loan's plan, of which only the extra payment can be snoozed. */
                   val loan: Boolean = false) {
    val spending: Long get() = -activity
}

/** Money expected to go out of a category (plan.rs `Expected`); [usual] for everyday spending counted as recent months went. */
@Immutable data class PlanExpected(val categoryId: String, val date: String, val amount: Long, val kind: String, val payee: String, val usual: Boolean)

/**
 * A month of the plan (plan.rs `PlanMonth`), without the rows of one before the budget began. [ending]:
 * the current month's Available at its end, by category. [income]: what came in, or a later month's
 * expected income; [unassigned]: today's in the current month, and at a later month's end once its
 * income is in and its targets are given what they ask.
 */
@Immutable
data class PlanMonth(val month: String, val planned: Boolean, val rows: Map<String, PlanRow>, val expected: List<PlanExpected>, val targets: Long,
                     val addsUp: Set<String>, val ending: Map<String, Long>, val income: Long?, val expectedIncome: Long?, val unassigned: Long?) {
    val empty: Boolean get() = rows.isEmpty()
}

/** The first later month a category's Available would be below zero, and what more a month covers it (0: no raise to offer). */
@Immutable data class PlanShortfall(val categoryId: String, val month: String, val amount: Long, val from: String, val perMonth: Long)

/** An everyday category's recent months against its target, and what it usually spends (plan.rs `Usual`). */
@Immutable data class PlanUsual(val categoryId: String, val months: List<PlanSpent>, val amount: Long, val overRunning: Int)
@Immutable data class PlanSpent(val month: String, val target: Long, val spent: Long)

/** A version of a category's target: its base ([from] null) or a change from a month, and whether it adds up month to month. */
@Immutable data class PlanVersion(val from: String?, val target: Long, val addsUp: Boolean)

/**
 * A change ahead as it was made (plan/edits.rs `Entry`): from [from] on, or [through] a month with the
 * change after it that puts the target back; [froms], the months both start. [pending] while it isn't
 * applied yet, [removed] when it's one the changes take away, [saved] when the budget itself has it.
 */
@Immutable
data class PlanEntry(val from: String, val through: String?, val froms: List<String>, val amount: Long, val words: JSONObject?,
                     val pending: Boolean, val removed: Boolean, val saved: Boolean)

/** Months of a category snoozed, a run of them that are alike (plan/edits.rs `Snoozed`): [pending] when the changes snoozed or woke them, [removed] when they woke them. */
@Immutable data class PlanSnooze(val from: String, val through: String, val pending: Boolean, val removed: Boolean)

/** The engine's plan with the edits it was asked with, the [steps] that save them, and every change ahead with them in. */
@Immutable
data class BudgetPlan(val currentMonth: String, val months: List<PlanMonth>, val expectedIncome: Long?, val shortfalls: List<PlanShortfall>, val usual: List<PlanUsual>,
                      val versions: Map<String, List<PlanVersion>>, val steps: List<JSONObject>, val changes: Map<String, List<PlanEntry>>, val incomeChanges: List<PlanEntry>,
                      val snoozes: Map<String, List<PlanSnooze>> = emptyMap(), val outlook: PlanOutlook = PlanOutlook.None) {
    fun month(month: String): PlanMonth? = months.firstOrNull { it.month == month }
    fun row(month: String, categoryId: String): PlanRow? = month(month)?.rows?.get(categoryId)
    fun shortfall(categoryId: String): PlanShortfall? = shortfalls.firstOrNull { it.categoryId == categoryId }
    fun usualFor(categoryId: String): PlanUsual? = usual.firstOrNull { it.categoryId == categoryId }

    /** The version of a category's target in force in [month]: the last that starts by then. */
    fun version(categoryId: String, month: String): PlanVersion =
        versions[categoryId].orEmpty().lastOrNull { it.from == null || it.from <= month } ?: PlanVersion(null, 0, false)
    fun target(categoryId: String, month: String): Long = version(categoryId, month).target
    /** Whether a change of its target starts in [month]. */
    fun startsIn(categoryId: String, month: String): Boolean = versions[categoryId].orEmpty().any { it.from == month }
    /** Whether the target in force in [month] asks for an amount each month that adds up, so a month alone, or a few, can ask for more or less. */
    fun addsUp(categoryId: String, month: String): Boolean = version(categoryId, month).addsUp

    /** The income expected in a month from this one on. */
    fun income(month: String): Long? = month(month)?.expectedIncome ?: expectedIncome
    /** The change ahead that [month] is part of: the entry one of whose changes starts then. */
    fun entry(categoryId: String, month: String): PlanEntry? = changes[categoryId].orEmpty().firstOrNull { !it.removed && month in it.froms }
}

fun parsePlan(json: JSONObject): BudgetPlan {
    fun entry(e: JSONObject) = PlanEntry(e.optString("from"), e.textOrNull("through"), e.optJSONArray("froms").strings(), e.optLong("amount"),
        e.optJSONObject("words"), e.optBoolean("pending"), e.optBoolean("removed"), e.optBoolean("saved"))
    return BudgetPlan(
        json.optString("currentMonth"),
        json.items("months").map { m ->
            PlanMonth(m.optString("month"), m.optBoolean("planned"),
                m.items("categories").associate { r ->
                    val id = r.optString("id")
                    id to PlanRow(id, r.optLong("assigned"), r.optLong("activity"), r.optLong("available"), r.optLong("carried"), r.optLong("monthTarget"),
                        r.optBoolean("hasTarget"), r.optBoolean("snoozed"), r.optString("status").ifEmpty { "zero" }, r.optLong("removableSurplus"),
                        Snooze.isOn(r), Snooze.until(r), Snooze.isLoan(r))
                },
                m.items("expected").map { e -> PlanExpected(e.optString("categoryId"), e.optString("date"), e.optLong("amount"), e.optString("kind"), e.textOrNull("payee").orEmpty(), e.optBoolean("usual")) },
                m.optLong("targets"), m.optJSONArray("addsUp").strings().toSet(),
                m.optJSONObject("ending")?.let { e -> e.keys().asSequence().associateWith { e.optLong(it) } }.orEmpty(),
                m.longOrNull("income"), m.longOrNull("expectedIncome"), m.longOrNull("unassigned"))
        },
        json.longOrNull("expectedIncome"),
        json.items("shortfalls").map { s -> PlanShortfall(s.optString("categoryId"), s.optString("month"), s.optLong("amount"), s.optString("from"), s.optLong("perMonth")) },
        json.items("usual").map { u ->
            PlanUsual(u.optString("categoryId"), u.items("months").map { m -> PlanSpent(m.optString("month"), m.optLong("target"), m.optLong("spent")) }, u.optLong("amount"), u.optInt("overRunning"))
        },
        json.optJSONObject("targetVersions")?.let { all ->
            all.keys().asSequence().associateWith { id -> all.items(id).map { v -> PlanVersion(v.textOrNull("from"), v.optLong("target"), v.optBoolean("addsUp")) } }
        }.orEmpty(),
        json.items("steps"),
        json.optJSONObject("changes")?.let { all -> all.keys().asSequence().associateWith { id -> all.items(id).map(::entry) } }.orEmpty(),
        json.items("incomeChanges").map(::entry),
        json.optJSONObject("snoozes")?.let { all ->
            all.keys().asSequence().associateWith { id -> all.items(id).map { PlanSnooze(it.optString("from"), it.optString("through"), it.optBoolean("pending"), it.optBoolean("removed")) } }
        }.orEmpty(),
        PlanOutlook.parse(json.optJSONObject("outlook")),
    )
}

// ---------- The changes tried ----------

/** One thing asked of the plan, as the engine takes it (plan/edits.rs `Edit`); a null through is from then on. */
@Immutable
sealed interface PlanEdit {
    fun json(): JSONObject
    /** The category it changes; none for income. */
    val categoryId: String?
    /** The month it starts in; none for how the Forecast counts a target. */
    val starts: String?

    /** The target is [amount] from [from] through [through], and back to what it was after. */
    data class Target(override val categoryId: String, val from: String, val through: String?, val amount: Long) : PlanEdit {
        override val starts get() = from
        override fun json(): JSONObject = JSONObject().put("type", "target").put("categoryId", categoryId).put("from", from).put("through", through ?: JSONObject.NULL).put("amount", amount)
    }
    /** The target asks for [extra] more a month; [savesFor], what the raise saves up for, spent in [through]. */
    data class Raise(override val categoryId: String, val from: String, val through: String?, val extra: Long, val savesFor: Long? = null) : PlanEdit {
        override val starts get() = from
        override fun json(): JSONObject = JSONObject().put("type", "raise").put("categoryId", categoryId).put("from", from).put("through", through ?: JSONObject.NULL).put("extra", extra)
            .apply { if (savesFor != null) put("savesFor", savesFor) }
    }
    /** Takes away the change that starts in [from], with the one that puts the target back. */
    data class Remove(override val categoryId: String, val from: String) : PlanEdit {
        override val starts: String? get() = null
        override fun json(): JSONObject = JSONObject().put("type", "remove").put("categoryId", categoryId).put("from", from)
    }
    /** Snoozes the months from [from] through [through], or ends their snoozes. */
    data class Snooze(override val categoryId: String, val from: String, val through: String, val on: Boolean) : PlanEdit {
        override val starts: String? get() = null
        override fun json(): JSONObject = JSONObject().put("type", "snooze").put("categoryId", categoryId).put("from", from).put("through", through).put("on", on)
    }
    /** How the Forecast counts the target ("automatic" for no choice). */
    data class Treatment(override val categoryId: String, val treatment: String) : PlanEdit {
        override val starts: String? get() = null
        override fun json(): JSONObject = JSONObject().put("type", "treatment").put("categoryId", categoryId).put("treatment", treatment)
    }
    /** The income expected in [month], [only] then or from then on; a null [amount] takes that month's change away. */
    data class Income(val month: String, val amount: Long?, val only: Boolean) : PlanEdit {
        override val categoryId: String? get() = null
        override val starts get() = month
        override fun json(): JSONObject = JSONObject().put("type", "income").put("month", month).put("amount", amount ?: JSONObject.NULL).put("only", only)
    }

    companion object {
        fun parse(json: JSONObject): PlanEdit? = when (json.optString("type")) {
            "target" -> Target(json.optString("categoryId"), json.optString("from"), json.textOrNull("through"), json.optLong("amount"))
            "raise" -> Raise(json.optString("categoryId"), json.optString("from"), json.textOrNull("through"), json.optLong("extra"), json.longOrNull("savesFor"))
            "remove" -> Remove(json.optString("categoryId"), json.optString("from"))
            "snooze" -> Snooze(json.optString("categoryId"), json.optString("from"), json.optString("through"), json.optBoolean("on"))
            "treatment" -> Treatment(json.optString("categoryId"), json.optString("treatment"))
            "income" -> Income(json.optString("month"), json.longOrNull("amount"), json.optBoolean("only"))
            else -> null
        }
    }
}

/** One change kept in the planner: what Take back the last one takes back. */
typealias PlanStep = List<PlanEdit>

object PlanSteps {
    fun json(edits: List<PlanEdit>): JSONArray = JSONArray().apply { edits.forEach { put(it.json()) } }
    /** The changes as text, to keep through a rotation or the app being closed behind another. */
    fun write(steps: List<PlanStep>): String = JSONArray().apply { steps.forEach { put(json(it)) } }.toString()
    fun read(text: String): List<PlanStep> = runCatching {
        val all = JSONArray(text)
        List(all.length()) { i -> all.getJSONArray(i).let { step -> List(step.length()) { PlanEdit.parse(step.getJSONObject(it)) }.filterNotNull() } }.filter { it.isNotEmpty() }
    }.getOrDefault(emptyList())

    /**
     * Takes away a change ahead: the steps made here for the category that start in one of its months
     * go, whole, as Take back does; what the [saved] budget itself has of it is removed by a step of its own.
     */
    fun without(steps: List<PlanStep>, categoryId: String, entry: PlanEntry, saved: BudgetPlan?): List<PlanStep> {
        val kept = steps.filterNot { step -> step.any { it.categoryId == categoryId && it.starts != null && it.starts in entry.froms } }
        if (!entry.saved) return kept
        val removes = saved?.changes?.get(categoryId).orEmpty().filter { was -> was.froms.any { it in entry.froms } }.map { PlanEdit.Remove(categoryId, it.from) }
            .ifEmpty { listOf(PlanEdit.Remove(categoryId, entry.from)) }
        return kept + listOf(removes)
    }

    /**
     * Snoozes months, or ends their snoozes, as a step of its own. Where taking away the step that did
     * the opposite is enough, that's all it does, rather than adding one that undoes it.
     */
    fun withSnooze(steps: List<PlanStep>, categoryId: String, from: String, through: String, on: Boolean, saved: BudgetPlan?): List<PlanStep> {
        val step = listOf(PlanEdit.Snooze(categoryId, from, through, on))
        val kept = steps.filterNot { it == listOf(PlanEdit.Snooze(categoryId, from, through, !on)) }
        if (kept.size < steps.size) {
            val asleep = saved?.snoozes?.get(categoryId).orEmpty().filterNot { it.removed }.flatMap { PlanPeriods.months(it.from, it.through) }.toMutableSet()
            kept.flatten().filterIsInstance<PlanEdit.Snooze>().filter { it.categoryId == categoryId }.forEach {
                val months = PlanPeriods.months(it.from, it.through).toSet()
                if (it.on) asleep += months else asleep -= months
            }
            if (PlanPeriods.months(from, through).all { (it in asleep) == on }) return kept
        }
        return steps + listOf(step)
    }

    /** How the Forecast is to count a target, replacing an earlier choice made here; the [saved] choice again is no change. */
    fun withTreatment(steps: List<PlanStep>, categoryId: String, treatment: String, saved: String): List<PlanStep> {
        val kept = steps.map { step -> step.filterNot { it is PlanEdit.Treatment && it.categoryId == categoryId } }.filter { it.isNotEmpty() }
        return if (treatment == saved) kept else kept + listOf(listOf(PlanEdit.Treatment(categoryId, treatment)))
    }

    fun treatment(steps: List<PlanStep>, categoryId: String): String? = steps.flatten().filterIsInstance<PlanEdit.Treatment>().lastOrNull { it.categoryId == categoryId }?.treatment

    /** The categories the changes are for, each once, in the order they were first changed. */
    fun categories(steps: List<PlanStep>): List<String> = steps.flatten().mapNotNull { it.categoryId }.distinct()
}

// ---------- Months and periods ----------

object PlanPeriods {
    /** The engine's longest period (plan.rs MAX_MONTHS). */
    const val MAX_MONTHS = 36
    const val CUSTOM = "custom"
    val presets = listOf("default", "next12", "thisYear", "nextYear", "last12")

    fun between(from: String, to: String): Int = ChronoUnit.MONTHS.between(YearMonth.parse(from), YearMonth.parse(to)).toInt()
    fun months(from: String, through: String): List<String> = List((between(from, through) + 1).coerceAtLeast(0)) { shiftMonth(from, it.toLong()) }

    fun of(preset: String, current: String): Pair<String, String> {
        val year = current.take(4).toInt()
        return when (preset) {
            "next12" -> shiftMonth(current, 1) to shiftMonth(current, 12)
            "thisYear" -> "$year-01" to "$year-12"
            "nextYear" -> "${year + 1}-01" to "${year + 1}-12"
            "last12" -> shiftMonth(current, -11) to current
            else -> shiftMonth(current, -3) to shiftMonth(current, 12)
        }
    }

    /** A period runs forwards and is up to three years: moving one end past the other brings it along. */
    fun from(month: String, period: Pair<String, String>): Pair<String, String> {
        val span = between(month, period.second)
        return month to if (span < 0 || span >= MAX_MONTHS) shiftMonth(month, span.coerceIn(0, MAX_MONTHS - 1).toLong()) else period.second
    }
    fun through(month: String, period: Pair<String, String>): Pair<String, String> {
        val span = between(period.first, month)
        return (if (span < 0 || span >= MAX_MONTHS) shiftMonth(month, -span.coerceIn(0, MAX_MONTHS - 1).toLong()) else period.first) to month
    }
}

// ---------- What a square says ----------

enum class PlanCell { Overspent, Underfunded, Overfunded, Funded, Snoozed, None, Empty }

object PlannerRules {
    fun isCard(category: JSONObject): Boolean = category.textOrNull("paymentAccountId").orEmpty().isNotBlank()
    fun isLoan(category: JSONObject): Boolean = category.optJSONObject("goal")?.optString("goal_type") == "LOAN"

    /** Whether a category has a plan worth opening: not a card's payment, a linked loan's or a hidden one. One with no target has: its months, and the way to give it one. */
    fun canPlan(category: JSONObject): Boolean = !isCard(category) && !isLoan(category) && !category.optBoolean("hidden")
    /** Whether its target can change from a later month (TargetChanges.ordinary). */
    fun plannable(category: JSONObject): Boolean = !isCard(category) && !isLoan(category) && TargetChanges.ordinary(category)

    /** Why a category's months can't be planned, or null when they can be. */
    fun notPlanned(category: JSONObject): String? = when {
        isCard(category) -> Words[R.string.a_card_s_payment_category_follows_the_card_so_it]
        isLoan(category) -> Words[R.string.target_loan_plan_detail]
        TargetChanges.ordinary(category) -> null
        else -> Words[R.string.this_category_has_no_target_give_it_one_to_plan]
    }

    /** A month's state for a category, by the Budget page's own rules for its views. */
    fun cell(row: PlanRow?): PlanCell = when {
        row == null -> PlanCell.Empty
        row.status == "negative" || row.status == "credit" -> PlanCell.Overspent
        row.surplus > 0 -> PlanCell.Overfunded
        row.status == "underfunded" -> PlanCell.Underfunded
        row.snoozed -> PlanCell.Snoozed
        row.hasTarget -> PlanCell.Funded
        else -> PlanCell.None
    }

    /** The state in the Budget page's words; a later month below zero "runs short": what's expected, not spending that happened. */
    fun words(cell: PlanCell, planned: Boolean): String = Words[when (cell) {
        PlanCell.Funded -> if (planned) R.string.planned_funded else R.string.target_funded
        PlanCell.Underfunded -> if (planned) R.string.planned_underfunded else R.string.view_underfunded
        PlanCell.Overspent -> if (planned) R.string.planned_runs_short else R.string.category_overspent
        PlanCell.Overfunded -> R.string.view_overfunded
        PlanCell.Snoozed -> R.string.category_snoozed
        PlanCell.None -> R.string.no_target
        PlanCell.Empty -> R.string.not_in_the_budget_yet
    }]

    /** What a group shows for its categories: the worst of them. */
    fun worst(cells: Iterable<PlanCell>): PlanCell = cells.minOrNull() ?: PlanCell.Empty

    /** What a square shows. A card's payment takes money in as the card is spent on: in Spending, its Activity. */
    fun figure(show: PlanShow, row: PlanRow, card: Boolean): Long = when (show) {
        PlanShow.Available -> row.available
        PlanShow.Assigned -> row.assigned
        PlanShow.Spending -> if (card) row.activity else row.spending
        PlanShow.Target, PlanShow.Status -> row.monthTarget
    }

    /** Whether the moon stands in a square: its month is snoozed, and there's no figure to show. */
    fun asleep(show: PlanShow, row: PlanRow?): Boolean = row?.snoozedUntil != null && (show == PlanShow.Status || show == PlanShow.Target && row.monthTarget == 0L)

    /** Whether the changes move what's behind a square: for Status, any of its figures. */
    fun moved(show: PlanShow, row: PlanRow?, was: PlanRow?, card: Boolean): Boolean = when {
        row == null || was == null -> false
        show == PlanShow.Status -> row.available != was.available || row.assigned != was.assigned || row.monthTarget != was.monthTarget || row.snoozedUntil != was.snoozedUntil
        else -> figure(show, row, card) != figure(show, was, card)
    }

    fun expectedWords(e: PlanExpected): String = e.payee.ifEmpty {
        Words[when (e.kind) {
            "everyday" -> if (e.usual) R.string.everyday_spending_as_recent_months_went else R.string.reports_everyday
            "entered" -> R.string.entered_for_a_later_date
            "bill" -> R.string.bill_from_its_target
            "loan" -> R.string.loan_payment_2
            "purchase" -> R.string.what_it_s_saving_up_for
            else -> R.string.page_scheduled
        }]
    }
}

enum class PlanShow { Target, Available, Assigned, Spending, Status }

// ---------- Amounts to change by ----------

object PlanAmounts {
    /** How far − and + move a target: about a twentieth of it, as 1, 2 or 5 of a power of ten, and at least 10.00. */
    fun stepFor(value: Long): Long {
        val rough = maxOf(1000.0, abs(value) / 20.0)
        val power = 10.0.pow(floor(log10(rough)))
        val m = rough / power
        return ((if (m < 1.5) 1 else if (m < 3.5) 2 else if (m < 7.5) 5 else 10) * power).roundToLong()
    }
    /** [value] moved one step up or down, onto the step's own multiples, never below zero. */
    fun stepped(value: Long, up: Boolean): Long {
        val step = stepFor(value)
        return if (up) Math.floorDiv(value, step) * step + step else maxOf(0L, -Math.floorDiv(-value, step) * step - step)
    }
    private fun whole(cents: Double): Long = ceil(cents / 100).toLong() * 100
    /** What saving up [amount] by [month] takes each month from [from]: whole units, rounded up. */
    fun perMonth(amount: Long, from: String, month: String): Long = whole(amount.toDouble() / maxOf(1, PlanPeriods.between(from, month) + 1))
    /** What a category usually spends, in whole units, rounded up: what a raise to it asks for. */
    fun usualTarget(amount: Long): Long = whole(amount.toDouble())
    /** Ten percent more and less than a target, to whole units; none of nothing. */
    fun tenPercent(base: Long): List<Pair<String, Long>> = if (base <= 0) emptyList() else
        listOf(Money.ltr("+10%") to Math.floorDiv(base * 11 + 500, 1000L) * 100, Money.ltr("−10%") to Math.floorDiv(base * 9 + 500, 1000L) * 100)
}

// ---------- The month editor ----------

/** What's being changed: one month of a category or several, a tool of its plan, or a month's expected income. */
enum class PlanEditing { Month, Change, OneOff, Save, Income }
/** Which months a month's new target is for. */
enum class PlanSpan { Only, On, Several }

/**
 * What a change being typed asks of the plan: null while it's what the target already is. [base]: the
 * plan with the changes already kept in it, which it starts from.
 */
object PlanTrial {
    fun month(base: BudgetPlan, categoryId: String, from: String, through: String, span: PlanSpan, amount: Long?): PlanEdit? {
        if (amount == null) return null
        return when (span) {
            PlanSpan.On -> if (amount == base.target(categoryId, from)) null else PlanEdit.Target(categoryId, from, null, amount)
            else -> {
                val end = if (span == PlanSpan.Only) from else maxOf(from, through)
                if (PlanPeriods.months(from, end).all { base.target(categoryId, it) == amount }) null else PlanEdit.Target(categoryId, from, end, amount)
            }
        }
    }

    /** The income expected in [month], [only] then or from then on. It's saved on its own, never kept among the changes. */
    fun income(saved: BudgetPlan, month: String, amount: Long?, only: Boolean): PlanEdit? =
        if (amount == null || amount == saved.income(month)) null else PlanEdit.Income(month, amount, only)

    /** A tool's change: a new target from [month] on, something extra that month, or saving up for it from next month. */
    fun tool(base: BudgetPlan, kind: PlanEditing, categoryId: String, month: String, amount: Long?): PlanEdit? {
        if (amount == null || amount <= 0 && kind != PlanEditing.Change || month <= base.currentMonth) return null
        val next = shiftMonth(base.currentMonth, 1)
        return when (kind) {
            PlanEditing.Change -> if (amount == base.target(categoryId, month)) null else PlanEdit.Target(categoryId, month, null, amount)
            PlanEditing.OneOff -> if (base.addsUp(categoryId, month)) PlanEdit.Raise(categoryId, month, month, amount) else null
            PlanEditing.Save -> if (base.addsUp(categoryId, next)) PlanEdit.Raise(categoryId, next, month, PlanAmounts.perMonth(amount, next, month), amount) else null
            else -> null
        }
    }
}

/** Whether a category's target can change in a span: later months, and several only for a target that asks for an amount each month. */
fun BudgetPlan.editable(category: JSONObject, from: String, through: String): Boolean =
    PlannerRules.plannable(category) && from > currentMonth && (from == through || addsUp(category.optString("id"), from))

// ---------- The calendar ----------

@Immutable data class PlanGroup(val name: String, val categories: List<PlanLine>)
/** A category's row: its square's state in each month, and whether it's a card's payment category. */
@Immutable data class PlanLine(val id: String, val name: String, val card: Boolean, val plannable: Boolean, val opens: Boolean, val cells: List<PlanCell>)

/** A row of the month's totals: its value in each month, and what it was before the changes. */
@Immutable data class PlanTotal(val kind: Kind, val values: List<Long?>, val was: List<Long?>) {
    enum class Kind { Targets, Assigned, Spending, Income, Unassigned }
}

/**
 * The calendar as it's drawn: the groups in the budget's order with the categories the [filter][shown]
 * shows, how many each filter has, and the totals, which are over every category whatever it shows.
 */
@Immutable
class PlanCalendar(val plan: BudgetPlan, val saved: BudgetPlan?, val months: List<PlanMonth>, val groups: List<PlanGroup>, val counts: Map<String, Int>, val totals: List<PlanTotal>,
                   /** The month the budget begins in, when the period starts before it. */
                   val began: String?, val anyEmpty: Boolean, val anySnoozed: Boolean) {
    val was: List<PlanMonth?> = months.map { m -> saved?.month(m.month) }
    val current: Int = months.indexOfFirst { it.month == plan.currentMonth }

    /** A group's total of what the squares show, now and before the changes. In Spending it leaves out cards' payment categories, as the month's does. */
    fun total(group: PlanGroup, show: PlanShow, i: Int): Pair<Long?, Long?> {
        val counted = group.categories.filter { show != PlanShow.Spending || !it.card }
        fun of(month: PlanMonth?): Long? = month?.let { m -> counted.mapNotNull { line -> m.rows[line.id]?.let { PlannerRules.figure(show, it, line.card) } }.takeIf { it.isNotEmpty() }?.sum() }
        return of(months[i]) to of(was[i])
    }

    companion object {
        val filters = listOf("all", "targets", "attention")

        /**
         * [groups]: the budget's groups in its own order, less hidden categories (orderedGroups). The category
         * being [editing] stays listed while it's tried, even when the change takes it out of the filter.
         * In the [trim]med default period, the months before the budget began are left out.
         */
        fun of(groups: List<Pair<String, List<JSONObject>>>, plan: BudgetPlan, saved: BudgetPlan?, filter: String, editing: String?, trim: Boolean): PlanCalendar {
            val first = plan.months.indexOfFirst { !it.empty }
            val months = if (trim && first > 0) plan.months.drop(first) else plan.months
            val listed = months.flatMapTo(HashSet()) { it.rows.keys }
            val all = groups.map { (name, categories) ->
                PlanGroup(name, categories.filter { it.optString("id") in listed }.map { c ->
                    val id = c.optString("id")
                    PlanLine(id, c.optString("name"), PlannerRules.isCard(c), PlannerRules.plannable(c), PlannerRules.canPlan(c), months.map { PlannerRules.cell(it.rows[id]) })
                })
            }
            fun inFilter(line: PlanLine, filter: String) = when (filter) {
                "targets" -> line.cells.any { it != PlanCell.None && it != PlanCell.Empty }
                "attention" -> line.cells.any { it == PlanCell.Underfunded || it == PlanCell.Overspent }
                else -> true
            }
            val lines = all.flatMap { it.categories }
            val shown = all.map { g -> g.copy(categories = g.categories.filter { inFilter(it, filter) || it.id == editing }) }.filter { it.categories.isNotEmpty() }
            val cards = lines.filter { it.card }.map { it.id }.toSet()
            fun total(kind: PlanTotal.Kind, of: (PlanMonth) -> Long?): PlanTotal =
                PlanTotal(kind, months.map { if (it.empty) null else of(it) }, months.map { m -> saved?.month(m.month)?.takeIf { !it.empty }?.let(of) })
            val totals = buildList {
                add(total(PlanTotal.Kind.Targets) { it.targets })
                add(total(PlanTotal.Kind.Assigned) { m -> m.rows.values.sumOf { it.assigned } })
                add(total(PlanTotal.Kind.Spending) { m -> m.rows.values.sumOf { if (it.id in cards) 0L else it.spending } })
                add(total(PlanTotal.Kind.Income) { it.income })
                val left = total(PlanTotal.Kind.Unassigned) { m -> m.unassigned.takeIf { m.month >= plan.currentMonth } }
                if (left.values.any { it != null }) add(left)
            }
            return PlanCalendar(plan, saved, months, shown, filters.associateWith { f -> lines.count { inFilter(it, f) } }, totals,
                if (!trim && first > 0) plan.months[first].month else null, shown.any { g -> g.categories.any { PlanCell.Empty in it.cells } },
                shown.any { g -> g.categories.any { line -> months.any { it.rows[line.id]?.snoozedUntil != null } } })
        }
    }
}

// ---------- A category's plan ----------

/** What a category's later months set aside and spend, where its Available is lowest, and where it ends. */
@Immutable
data class PlanFigures(val assigned: Long, val spending: Long, val lowest: Long, val lowestMonth: String?, val end: Long) {
    companion object {
        fun of(plan: BudgetPlan, categoryId: String): PlanFigures {
            val all = plan.months.mapNotNull { m -> m.rows[categoryId]?.let { m to it } }
            val later = all.filter { it.first.planned }
            val lowest = later.minByOrNull { it.second.available }
            return PlanFigures(later.sumOf { it.second.assigned }, later.sumOf { it.second.spending }, lowest?.second?.available ?: 0, lowest?.first?.month, all.lastOrNull()?.second?.available ?: 0)
        }
    }
}

/** Where a category's Available ends up in the later months, and the first month it ends short. */
@Immutable data class PlanOutcome(val endMonth: String?, val end: Long, val short: PlanShortfall?)
fun BudgetPlan.outcome(categoryId: String): PlanOutcome {
    val last = months.lastOrNull { it.month > currentMonth && categoryId in it.rows }
    return PlanOutcome(last?.month, last?.rows?.get(categoryId)?.available ?: 0, shortfall(categoryId))
}

/** What's expected to go out of a category from today, as its page lists it: this month's everyday spending, the later months' (once when each is the same), then each dated item. */
@Immutable data class PlanExpectedLine(val kind: Kind, val item: PlanExpected) { enum class Kind { Rest, EachMonth, Month, Dated } }
fun BudgetPlan.expectedLines(categoryId: String): List<PlanExpectedLine> {
    val mine = months.flatMap { it.expected }.filter { it.categoryId == categoryId }
    val (everyday, dated) = mine.partition { it.kind == "everyday" }
    val (rest, later) = everyday.partition { it.date.startsWith(currentMonth) }
    val steady = later.map { it.amount }.toSet().size == 1
    return rest.map { PlanExpectedLine(PlanExpectedLine.Kind.Rest, it) } +
        (if (steady) later.take(1).map { PlanExpectedLine(PlanExpectedLine.Kind.EachMonth, it) } else later.map { PlanExpectedLine(PlanExpectedLine.Kind.Month, it) }) +
        dated.map { PlanExpectedLine(PlanExpectedLine.Kind.Dated, it) }
}

// ---------- A month day by day ----------

/** Money on a day: what came in or went out, or what's expected then. */
@Immutable data class PlanDayItem(val name: String, val amount: Long)
/** A day of the month: [balance] at its end, from today on; [moneyIn] and [moneyOut], through today; [items], what's expected. */
@Immutable data class PlanDay(val date: String, val balance: Long?, val moneyIn: Long, val moneyOut: Long, val items: List<PlanDayItem>)
@Immutable data class PlanDayFigure(val label: Int, val amount: Long, val note: Note? = null, val date: String? = null, val tone: Boolean = false) { enum class Note { Entered, Spread, On, Today } }

/**
 * A month day by day, in the Forecast's words: what came in and went out through today, and from today
 * what it expects, with the budget accounts' balance each day. Its figures add up: the balance at the
 * start, known money in less known money out, what the plan adds, make the balance at the end.
 *
 * [noIncome]: nothing is expected to come in by the month's end: no expected income, none in the last
 * months and nothing scheduled. A later month's balance could only fall, whatever the budget earns, so
 * its days have none; this month's still starts from what's in the accounts.
 */
@Immutable
class PlanDays(val days: List<PlanDay>, val figures: List<PlanDayFigure>, val lowest: String?, val below: Int, val ahead: Boolean, val noIncome: Boolean) {
    companion object {
        /** The Forecast read for [month] (commands.rs `forecast`): every budget account's, from its first day when it has begun. */
        fun params(month: String, today: String): JSONObject = JSONObject().put("today", today).put("through", YearMonth.parse(month).atEndOfMonth().toString()).put("accountIds", JSONArray())
            .apply { if (month <= today.take(7)) put("from", "$month-01") }

        fun of(month: String, today: String, forecast: ForecastData, categoryName: (String) -> String?): PlanDays {
            val current = today.take(7)
            val ahead = month >= current
            val start = LocalDate.parse(today)
            val at = YearMonth.parse(month)
            val dates = List(at.lengthOfMonth()) { at.atDay(it + 1) }
            // The balance at the end of each day from today (`line`).
            fun index(date: LocalDate) = ChronoUnit.DAYS.between(start, date).toInt()
            val income = forecast.ahead
            val noIncome = ahead && income.incomeSource != "expected" && income.incomeMonthly == 0L && income.income == 0L && forecast.comingUp.none { it.amount > 0 }
            val balanced = !noIncome || month == current
            fun balance(date: LocalDate): Long? = if (ahead) forecast.line.getOrNull(index(date)) else null
            val known = dates.filter { balance(it) != null }
            val low = if (balanced) known.minByOrNull { balance(it)!! }?.takeIf { it != dates.last() } else null
            val rows = if (ahead) forecast.comingUp.filter { it.date.startsWith(month) } else emptyList()
            val past = forecast.pastDays.filter { it.date.startsWith(month) }.associateBy { it.date }
            val days = dates.map { d ->
                val date = d.toString()
                PlanDay(date, if (balanced) balance(d) else null, past[date]?.moneyIn ?: 0, past[date]?.moneyOut ?: 0, rows.filter { it.date == date }.map { r ->
                    PlanDayItem(r.event?.payee?.ifEmpty { null } ?: when (r.planned?.kind) {
                        "income" -> Words[R.string.reports_payday]
                        "loan" -> Words[R.string.loan_payment_2]
                        else -> r.planned?.categoryId?.let(categoryName) ?: Words[R.string.bill]
                    }, r.amount)
                })
            }
            val figures = buildList {
                if (month <= current) {
                    add(PlanDayFigure(if (month == current) R.string.in_so_far else R.string.report_money_in, past.values.sumOf { it.moneyIn }))
                    add(PlanDayFigure(if (month == current) R.string.out_so_far else R.string.report_money_out, past.values.sumOf { it.moneyOut }))
                }
                if (ahead) {
                    val startAt = known.firstOrNull()?.let(::index) ?: -1
                    val opening = if (startAt > 0) forecast.line[startAt - 1] else forecast.opening
                    val dated = rows.filter { it.planned != null }.sumOf { it.amount }
                    // What the Forecast spreads over the days rather than dating: the plan's change over the month, less its dated bills and paydays.
                    fun change(i: Int) = if (i < 0) 0L else forecast.ahead.change.getOrElse(i) { 0L }
                    val spread = if (startAt < 0) 0L else change(index(known.last())) - change(startAt - 1) - dated
                    if (balanced) add(PlanDayFigure(if (month == current) R.string.report_today else R.string.balance_at_the_start, opening, tone = true))
                    add(PlanDayFigure(R.string.report_known_money_in, rows.filter { it.event != null && it.amount > 0 }.sumOf { it.amount }, PlanDayFigure.Note.Entered))
                    add(PlanDayFigure(R.string.report_known_money_out, -rows.filter { it.event != null && it.amount < 0 }.sumOf { it.amount }, PlanDayFigure.Note.Entered))
                    if (dated != 0L) add(PlanDayFigure(R.string.bills_and_income_from_your_plan, dated))
                    if (spread != 0L) add(PlanDayFigure(if (income.payday == null && income.income > 0) R.string.expected_income_less_everyday_spending else R.string.reports_everyday, spread, PlanDayFigure.Note.Spread))
                    if (low != null) add(PlanDayFigure(R.string.report_lowest_point, balance(low)!!, if (low == start) PlanDayFigure.Note.Today else PlanDayFigure.Note.On, low.toString(), tone = true))
                    if (balanced) add(PlanDayFigure(R.string.balance_at_the_end, balance(dates.last()) ?: 0, tone = true))
                }
            }
            return PlanDays(days, figures, low?.toString(), if (balanced) known.count { balance(it)!! < 0 } else 0, ahead, noIncome)
        }
    }
}
